//! The `plays` thread: hashes sound files and reads and appends the play logs, so neither the UI
//! nor the thread that plays hotkeys and MIDI triggers waits for the disk.

use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::time::SystemTime;

use jiff::Timestamp;

use super::format::{
    FileHash, PlayRecord, format_line, hash_file, is_log_file, log_file_name, parse_log,
    whole_seconds,
};

/// What the `plays` thread did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlayEvent {
    /// The content of the sound at `path` has this hash.
    Hashed { path: PathBuf, hash: FileHash },
    /// A play was appended to this device's log at `log`, or should have been: it counts for
    /// this session even if writing failed.
    Logged { log: PathBuf, record: PlayRecord },
    /// The plays in the log at `log`, replacing what was known of it (none if it's gone).
    Loaded {
        log: PathBuf,
        records: Vec<PlayRecord>,
    },
    /// A log couldn't be written; reported once until writing works again.
    Failed(String),
}

enum Job {
    Played {
        path: PathBuf,
        clip: u32,
        at: Timestamp,
    },
    Hash(Vec<PathBuf>),
    Load(PathBuf),
    Reload(PathBuf),
}

/// The app's handle on the `plays` thread, which runs until it and every [`PlayLogger`] are gone.
pub struct PlayLog {
    jobs: mpsc::Sender<Job>,
    events: mpsc::Receiver<PlayEvent>,
}

/// Logs plays from any thread.
#[derive(Clone)]
pub struct PlayLogger {
    jobs: mpsc::Sender<Job>,
}

impl PlayLogger {
    /// Logs a play of clip `clip` of the sound at `path`, starting now.
    pub fn played(&self, path: &Path, clip: u32) {
        let job = Job::Played {
            path: path.to_owned(),
            clip,
            at: whole_seconds(Timestamp::now()),
        };
        // Fails only if the thread panicked; then plays just aren't counted.
        let _ = self.jobs.send(job);
    }
}

impl PlayLog {
    /// Starts the thread; it writes this device's log, `.soundboars-plays-<device_id>.log`, and
    /// calls `wake` after every event, so the UI shows it.
    pub fn start(device_id: String, wake: impl Fn() + Send + 'static) -> io::Result<Self> {
        let (jobs, job_rx) = mpsc::channel();
        let (event_tx, events) = mpsc::channel();
        let mut worker = Worker {
            log_name: log_file_name(&device_id),
            hashes: HashMap::new(),
            reported: HashMap::new(),
            failure: None,
            events: event_tx,
            wake: Box::new(wake),
        };
        thread::Builder::new()
            .name("plays".to_owned())
            .spawn(move || {
                for job in job_rx {
                    if worker.run(job).is_err() {
                        return;
                    }
                }
            })?;
        Ok(Self { jobs, events })
    }

    pub fn logger(&self) -> PlayLogger {
        PlayLogger {
            jobs: self.jobs.clone(),
        }
    }

    /// Hashes the sounds at `paths` (again only if they changed since).
    pub fn hash_sounds(&self, paths: Vec<PathBuf>) {
        self.send(Job::Hash(paths));
    }

    /// Reads every device's log in `folder`.
    pub fn load(&self, folder: &Path) {
        self.send(Job::Load(folder.to_owned()));
    }

    /// Reads the log at `log` again.
    pub fn reload(&self, log: &Path) {
        self.send(Job::Reload(log.to_owned()));
    }

    /// The events since the last call.
    pub fn poll(&self) -> Vec<PlayEvent> {
        self.events.try_iter().collect()
    }

    fn send(&self, job: Job) {
        // Fails only if the thread panicked; then plays just aren't counted.
        let _ = self.jobs.send(job);
    }
}

/// The app is gone.
struct Gone;

struct Worker {
    log_name: String,
    /// By path, with the length and modification time they were hashed at.
    hashes: HashMap<PathBuf, (u64, SystemTime, FileHash)>,
    /// The hashes reported with [`PlayEvent::Hashed`], so an unchanged one isn't reported again.
    reported: HashMap<PathBuf, FileHash>,
    /// The last write error reported.
    failure: Option<String>,
    events: mpsc::Sender<PlayEvent>,
    wake: Box<dyn Fn() + Send>,
}

impl Worker {
    fn run(&mut self, job: Job) -> Result<(), Gone> {
        match job {
            Job::Played { path, clip, at } => self.played(&path, clip, at),
            Job::Hash(paths) => paths.iter().try_for_each(|path| self.report_hash(path)),
            Job::Load(folder) => self.load(&folder),
            Job::Reload(log) => self.reload(log),
        }
    }

    fn emit(&self, event: PlayEvent) -> Result<(), Gone> {
        self.events.send(event).map_err(|_| Gone)?;
        (self.wake)();
        Ok(())
    }

    fn played(&mut self, path: &Path, clip: u32, at: Timestamp) -> Result<(), Gone> {
        let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else {
            return Ok(());
        };
        let hash = match self.hash(path) {
            Ok(hash) => hash,
            Err(error) => {
                tracing::debug!("not counting a play of {}: {error}", path.display());
                return Ok(());
            }
        };
        let record = PlayRecord { at, hash, clip };
        let log = folder.join(&self.log_name);
        let written = append(&log, &format_line(&record, &name.to_string_lossy()));
        self.emit(PlayEvent::Logged {
            log: log.clone(),
            record,
        })?;
        match written {
            Ok(()) => self.failure = None,
            Err(error) => {
                let message = format!("Could not count the play in {}: {error}", log.display());
                if self.failure.as_ref() != Some(&message) {
                    self.failure = Some(message.clone());
                    self.emit(PlayEvent::Failed(message))?;
                }
            }
        }
        Ok(())
    }

    fn report_hash(&mut self, path: &Path) -> Result<(), Gone> {
        match self.hash(path) {
            Ok(hash) if self.reported.get(path) == Some(&hash) => Ok(()),
            Ok(hash) => {
                self.reported.insert(path.to_owned(), hash);
                self.emit(PlayEvent::Hashed {
                    path: path.to_owned(),
                    hash,
                })
            }
            Err(error) => {
                tracing::debug!("could not hash {}: {error}", path.display());
                Ok(())
            }
        }
    }

    fn hash(&mut self, path: &Path) -> io::Result<FileHash> {
        let metadata = fs::metadata(path)?;
        let stamp = (metadata.len(), metadata.modified()?);
        if let Some(&(len, modified, hash)) = self.hashes.get(path)
            && (len, modified) == stamp
        {
            return Ok(hash);
        }
        let hash = hash_file(path)?;
        self.hashes
            .insert(path.to_owned(), (stamp.0, stamp.1, hash));
        Ok(hash)
    }

    fn load(&self, folder: &Path) -> Result<(), Gone> {
        let entries = match fs::read_dir(folder) {
            Ok(entries) => entries,
            Err(error) => {
                tracing::debug!("no play logs from {}: {error}", folder.display());
                return Ok(());
            }
        };
        let logs = (entries.flatten())
            .map(|entry| entry.path())
            .filter(|path| is_log_file(path));
        for log in logs {
            self.reload(log)?;
        }
        Ok(())
    }

    fn reload(&self, log: PathBuf) -> Result<(), Gone> {
        let records = match fs::read_to_string(&log) {
            Ok(text) => parse_log(&text),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(error) => {
                tracing::warn!("could not read {}: {error}", log.display());
                return Ok(());
            }
        };
        self.emit(PlayEvent::Loaded { log, records })
    }
}

fn append(log: &Path, line: &str) -> io::Result<()> {
    let mut file = OpenOptions::new().append(true).create(true).open(log)?;
    file.write_all(line.as_bytes())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;
    use std::time::{Duration, Instant};

    use super::*;
    use crate::plays::format::{FileHash, parse_log};

    const DEVICE: &str = "3f9a1c7e";

    fn log_path(dir: &Path) -> PathBuf {
        dir.join(".soundboars-plays-3f9a1c7e.log")
    }

    fn wait_for(log: &PlayLog, count: usize) -> Vec<PlayEvent> {
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut events = Vec::new();
        while events.len() < count {
            assert!(Instant::now() < deadline, "only {events:?}");
            events.extend(log.poll());
            std::thread::sleep(Duration::from_millis(5));
        }
        std::thread::sleep(Duration::from_millis(50));
        events.extend(log.poll());
        events
    }

    fn sound(dir: &Path, name: &str, content: &[u8]) -> PathBuf {
        let path = dir.join(name);
        fs::write(&path, content).expect("write");
        path
    }

    #[test]
    fn logs_a_play_with_the_files_hash_and_the_clip() {
        let dir = tempfile::tempdir().expect("temp dir");
        let airhorn = sound(dir.path(), "Airhorn.wav", b"one");
        let log = PlayLog::start(DEVICE.to_owned(), || {}).expect("starts");

        log.logger().played(&airhorn, 7);

        let events = wait_for(&log, 1);
        let [PlayEvent::Logged { log: file, record }] = &events[..] else {
            panic!("{events:?}");
        };
        assert_eq!(file, &log_path(dir.path()));
        assert_eq!((record.hash, record.clip), (FileHash::of(b"one"), 7));
        let text = fs::read_to_string(log_path(dir.path())).expect("written");
        assert_eq!(parse_log(&text), [*record]);
        assert!(text.ends_with("\t7\tAirhorn.wav\n"), "{text}");
    }

    #[test]
    fn wakes_the_app_after_each_event() {
        let dir = tempfile::tempdir().expect("temp dir");
        let airhorn = sound(dir.path(), "Airhorn.wav", b"one");
        let wakes = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let woken = std::sync::Arc::clone(&wakes);
        let log = PlayLog::start(DEVICE.to_owned(), move || {
            woken.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        })
        .expect("starts");

        log.logger().played(&airhorn, 0);
        log.hash_sounds(vec![airhorn]);

        wait_for(&log, 2);
        assert_eq!(wakes.load(std::sync::atomic::Ordering::SeqCst), 2);
    }

    #[test]
    fn appends_to_what_is_there() {
        let dir = tempfile::tempdir().expect("temp dir");
        let airhorn = sound(dir.path(), "Airhorn.wav", b"one");
        fs::write(log_path(dir.path()), "kept\n").expect("write");
        let log = PlayLog::start(DEVICE.to_owned(), || {}).expect("starts");

        log.logger().played(&airhorn, 0);
        log.logger().played(&airhorn, 0);
        wait_for(&log, 2);

        let text = fs::read_to_string(log_path(dir.path())).expect("written");
        assert!(text.starts_with("kept\n"), "{text}");
        assert_eq!(parse_log(&text).len(), 2);
    }

    #[test]
    fn loads_every_devices_log_but_no_conflict_copies() {
        let dir = tempfile::tempdir().expect("temp dir");
        let airhorn = sound(dir.path(), "Airhorn.wav", b"one");
        let writer = PlayLog::start("00000001".to_owned(), || {}).expect("starts");
        writer.logger().played(&airhorn, 0);
        wait_for(&writer, 1);
        let other = dir.path().join(".soundboars-plays-00000001.log");
        fs::copy(&other, log_path(dir.path())).expect("copy");
        let conflict = dir
            .path()
            .join(".soundboars-plays-00000001.sync-conflict-1.log");
        fs::copy(&other, conflict).expect("copy");
        let log = PlayLog::start(DEVICE.to_owned(), || {}).expect("starts");

        log.load(dir.path());

        let mut loaded: Vec<(PathBuf, usize)> = (wait_for(&log, 2).into_iter())
            .map(|event| match event {
                PlayEvent::Loaded { log, records } => (log, records.len()),
                event => panic!("{event:?}"),
            })
            .collect();
        loaded.sort();
        assert_eq!(loaded, [(other, 1), (log_path(dir.path()), 1)]);
    }

    #[test]
    fn reloading_a_removed_log_forgets_its_plays() {
        let dir = tempfile::tempdir().expect("temp dir");
        let log = PlayLog::start(DEVICE.to_owned(), || {}).expect("starts");
        let gone = dir.path().join(".soundboars-plays-00000001.log");

        log.reload(&gone);

        let events = wait_for(&log, 1);
        assert_eq!(
            events,
            [PlayEvent::Loaded {
                log: gone,
                records: Vec::new()
            }]
        );
    }

    #[test]
    fn hashes_on_request_and_again_when_the_file_changed() {
        let dir = tempfile::tempdir().expect("temp dir");
        let airhorn = sound(dir.path(), "Airhorn.wav", b"one");
        let log = PlayLog::start(DEVICE.to_owned(), || {}).expect("starts");

        log.hash_sounds(vec![airhorn.clone(), dir.path().join("missing.wav")]);
        let first = wait_for(&log, 1);
        sound(dir.path(), "Airhorn.wav", b"two, longer");
        log.hash_sounds(vec![airhorn.clone()]);
        let second = wait_for(&log, 1);

        let hashed = |hash| PlayEvent::Hashed {
            path: airhorn.clone(),
            hash,
        };
        assert_eq!(first, [hashed(FileHash::of(b"one"))]);
        assert_eq!(second, [hashed(FileHash::of(b"two, longer"))]);
    }

    #[test]
    fn an_unchanged_hash_is_reported_once() {
        let dir = tempfile::tempdir().expect("temp dir");
        let airhorn = sound(dir.path(), "Airhorn.wav", b"one");
        let log = PlayLog::start(DEVICE.to_owned(), || {}).expect("starts");

        log.hash_sounds(vec![airhorn.clone()]);
        assert_eq!(wait_for(&log, 1).len(), 1);
        log.hash_sounds(vec![airhorn]);
        assert_eq!(wait_for(&log, 0), []);
    }

    #[test]
    fn a_log_that_cant_be_written_is_reported_once_and_plays_still_count() {
        let dir = tempfile::tempdir().expect("temp dir");
        let airhorn = sound(dir.path(), "Airhorn.wav", b"one");
        fs::create_dir(log_path(dir.path())).expect("a folder in the log's way");
        let log = PlayLog::start(DEVICE.to_owned(), || {}).expect("starts");

        log.logger().played(&airhorn, 0);
        log.logger().played(&airhorn, 0);

        let events = wait_for(&log, 3);
        let failed = (events.iter())
            .filter(|event| matches!(event, PlayEvent::Failed(_)))
            .count();
        let logged = (events.iter())
            .filter(|event| matches!(event, PlayEvent::Logged { .. }))
            .count();
        assert_eq!((failed, logged), (1, 2), "{events:?}");
    }

    #[test]
    fn plays_of_files_that_cant_be_read_are_dropped() {
        let dir = tempfile::tempdir().expect("temp dir");
        let log = PlayLog::start(DEVICE.to_owned(), || {}).expect("starts");
        log.logger().played(&dir.path().join("missing.wav"), 0);
        log.load(dir.path());
        assert_eq!(wait_for(&log, 0), []);
        assert!(!log_path(dir.path()).exists());
    }
}
