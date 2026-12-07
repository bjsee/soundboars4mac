//! How often clips were played: the plays of every device's log in each tab folder (see
//! [`crate::plays`]), matched to clips by their file's content hash and clip id.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::plays::format::{FileHash, PlayRecord};

use super::{AppState, ClipId};

/// What's known of the play logs and the sounds' hashes.
#[derive(Debug, Default)]
pub struct Plays {
    hashes: HashMap<PathBuf, FileHash>,
    /// By log file.
    logs: HashMap<PathBuf, Vec<PlayRecord>>,
    /// Plays per folder, file hash and clip id, from [`Self::logs`]; drawing asks for every tile.
    counts: HashMap<PathBuf, HashMap<(FileHash, u32), usize>>,
}

impl Plays {
    pub fn set_hash(&mut self, path: PathBuf, hash: FileHash) {
        self.hashes.insert(path, hash);
    }

    /// The plays in the log at `log`, replacing what was known of it.
    pub fn replace_log(&mut self, log: PathBuf, records: Vec<PlayRecord>) {
        let folder = folder_of(&log);
        self.logs.insert(log, records);
        self.recount(&folder);
    }

    /// One more play in the log at `log`.
    pub fn add(&mut self, log: PathBuf, record: PlayRecord) {
        let folder = folder_of(&log);
        let counts = self.counts.entry(folder).or_default();
        *counts.entry((record.hash, record.clip)).or_default() += 1;
        self.logs.entry(log).or_default().push(record);
    }

    fn recount(&mut self, folder: &Path) {
        let mut counts = HashMap::new();
        let in_folder = (self.logs.iter()).filter(|(log, _)| log.parent() == Some(folder));
        for record in in_folder.flat_map(|(_, records)| records) {
            *counts.entry((record.hash, record.clip)).or_default() += 1;
        }
        self.counts.insert(folder.to_owned(), counts);
    }

    fn count(&self, clip: &ClipId) -> usize {
        let Some(hash) = self.hashes.get(&clip.path) else {
            return 0;
        };
        (self.counts.get(&folder_of(&clip.path)))
            .and_then(|counts| counts.get(&(*hash, clip.clip)))
            .copied()
            .unwrap_or_default()
    }
}

fn folder_of(path: &Path) -> PathBuf {
    path.parent().map(Path::to_owned).unwrap_or_default()
}

impl AppState {
    /// How often the clip was played, on all devices.
    pub fn play_count(&self, clip: &ClipId) -> usize {
        self.plays.count(clip)
    }

    /// `▶ 12` for a played clip while play counts are shown.
    pub fn play_label(&self, clip: &ClipId) -> Option<String> {
        let count = self.play_count(clip);
        (self.config.settings.show_play_counts && count > 0).then(|| format!("▶ {count}"))
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use super::*;
    use crate::config::{Config, TabConfig};
    use crate::plays::format::{FileHash, PlayRecord};

    struct Fixture {
        dir: tempfile::TempDir,
        state: AppState,
    }

    impl Fixture {
        fn path(&self, name: &str) -> PathBuf {
            self.dir.path().join(name)
        }

        fn log(&self, device: &str) -> PathBuf {
            self.path(&format!(".soundboars-plays-{device}.log"))
        }
    }

    fn fixture() -> Fixture {
        let dir = tempfile::tempdir().expect("temp dir");
        for name in ["Airhorn.wav", "Bruh.wav"] {
            fs::write(dir.path().join(name), name).expect("write");
        }
        let config = Config {
            tabs: vec![TabConfig::for_folder(dir.path().to_owned())],
            ..Config::default()
        };
        let mut state = AppState::new(config);
        for name in ["Airhorn.wav", "Bruh.wav"] {
            state.plays.set_hash(dir.path().join(name), hash(name));
        }
        Fixture { dir, state }
    }

    fn hash(name: &str) -> FileHash {
        FileHash::of(name.as_bytes())
    }

    fn plays(name: &str, clip: u32, count: usize) -> Vec<PlayRecord> {
        let record = PlayRecord {
            at: "2026-12-07T14:03:12Z".parse().expect("timestamp"),
            hash: hash(name),
            clip,
        };
        vec![record; count]
    }

    fn clip(path: &Path, clip: u32) -> ClipId {
        ClipId::new(path, clip)
    }

    #[test]
    fn counts_the_plays_of_every_device() {
        let mut f = fixture();
        let (mine, theirs) = (f.log("3f9a1c7e"), f.log("00000001"));
        f.state
            .plays
            .replace_log(mine.clone(), plays("Airhorn.wav", 0, 2));
        f.state
            .plays
            .replace_log(theirs, plays("Airhorn.wav", 0, 3));
        f.state.plays.add(mine, plays("Airhorn.wav", 0, 1)[0]);
        assert_eq!(f.state.play_count(&clip(&f.path("Airhorn.wav"), 0)), 6);
    }

    #[test]
    fn plays_of_other_clips_files_and_folders_dont_count() {
        let mut f = fixture();
        let elsewhere = tempfile::tempdir().expect("temp dir");
        let mut records = plays("Airhorn.wav", 5, 1);
        records.extend(plays("Bruh.wav", 0, 2));
        f.state.plays.replace_log(f.log("00000001"), records);
        let foreign = elsewhere.path().join(".soundboars-plays-00000001.log");
        f.state
            .plays
            .replace_log(foreign, plays("Airhorn.wav", 0, 4));

        assert_eq!(f.state.play_count(&clip(&f.path("Airhorn.wav"), 0)), 0);
        assert_eq!(f.state.play_count(&clip(&f.path("Airhorn.wav"), 5)), 1);
        assert_eq!(f.state.play_count(&clip(&f.path("Bruh.wav"), 0)), 2);
    }

    #[test]
    fn new_content_starts_from_zero() {
        let mut f = fixture();
        f.state
            .plays
            .replace_log(f.log("00000001"), plays("Airhorn.wav", 0, 2));
        let airhorn = f.path("Airhorn.wav");
        f.state
            .plays
            .set_hash(airhorn.clone(), hash("something else"));
        assert_eq!(f.state.play_count(&clip(&airhorn, 0)), 0);
    }

    #[test]
    fn reloading_a_log_replaces_its_plays() {
        let mut f = fixture();
        let log = f.log("00000001");
        f.state
            .plays
            .replace_log(log.clone(), plays("Airhorn.wav", 0, 5));
        f.state.plays.replace_log(log, plays("Airhorn.wav", 0, 2));
        assert_eq!(f.state.play_count(&clip(&f.path("Airhorn.wav"), 0)), 2);
    }

    #[test]
    fn the_label_shows_only_when_enabled_and_played() {
        let mut f = fixture();
        f.state
            .plays
            .replace_log(f.log("00000001"), plays("Airhorn.wav", 0, 12));
        let airhorn = clip(&f.path("Airhorn.wav"), 0);
        let bruh = clip(&f.path("Bruh.wav"), 0);
        assert_eq!(f.state.play_label(&airhorn), None, "off by default");
        f.state.config.settings.show_play_counts = true;
        assert_eq!(f.state.play_label(&airhorn).as_deref(), Some("▶ 12"));
        assert_eq!(f.state.play_label(&bruh), None, "never played");
    }
}
