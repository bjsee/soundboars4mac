//! Recording sounds: a [`Recorder`] captures a microphone, any other input device or what's playing
//! on the default output into a WAV file in a tab's folder. [`pipewire::PipeWireRecorder`] does it
//! with a PipeWire capture stream.

pub mod pipewire;

use std::path::{Path, PathBuf};
use std::time::Duration;

/// Recordings stop by themselves after this long.
pub const MAX_LENGTH: Duration = Duration::from_secs(10 * 60);

/// What to record.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum RecordSource {
    /// The default input device (follows the session's default).
    #[default]
    DefaultMicrophone,
    /// What's playing on the default output device (its monitor).
    WhatsPlaying,
    /// An input device by its PipeWire `node.name`.
    Device { name: String, description: String },
}

impl RecordSource {
    /// What to show the user.
    pub fn label(&self) -> &str {
        match self {
            Self::DefaultMicrophone => "Default microphone",
            Self::WhatsPlaying => "What's playing (desktop audio)",
            Self::Device { description, .. } => description,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum RecordEvent {
    /// The loudest sample (0–1) since the last progress, and how much is recorded so far.
    Progress { level: f32, length: Duration },
    /// The recording is in its file now.
    Done(PathBuf),
    /// Why the recording failed, for the user; nothing was kept.
    Failed(String),
}

/// Records one sound at a time. The app polls it once per frame.
pub trait Recorder: Send {
    /// Starts recording `source` into the new WAV file `path`, cancelling a running recording.
    /// Until it's done, the audio goes into a hidden file next to it, so it never shows up as a
    /// sound half-written.
    fn start(&mut self, source: &RecordSource, path: &Path);
    /// Finishes the running recording; [`RecordEvent::Done`] follows once the file is in place.
    fn stop(&mut self);
    /// Stops the running recording, if any, and removes what it recorded.
    fn cancel(&mut self);
    /// The events since the last call.
    fn poll(&mut self) -> Vec<RecordEvent>;
}

/// The file `name` would be saved as in `folder`: `<name>.wav`, made safe as a file name, numbered
/// (`<name> (2).wav`, …) if that's taken.
pub fn new_file(folder: &Path, name: &str) -> PathBuf {
    let stem = file_stem(name);
    (1..)
        .map(|n| match n {
            1 => folder.join(format!("{stem}.wav")),
            n => folder.join(format!("{stem} ({n}).wav")),
        })
        .find(|path| !path.exists())
        .unwrap_or_else(|| folder.join(format!("{stem}.wav")))
}

/// `name` without path separators and control characters, not hidden, and not empty.
fn file_stem(name: &str) -> String {
    let cleaned: String = name
        .trim()
        .chars()
        .map(|c| if c == '/' || c.is_control() { '_' } else { c })
        .collect();
    let cleaned = cleaned.trim_start_matches('.').trim();
    if cleaned.is_empty() {
        "Recording".to_owned()
    } else {
        cleaned.to_owned()
    }
}

/// Where a recording into `path` goes until it's done: a hidden file in the same folder, so the
/// rename at the end is atomic and the folder watcher ignores it meanwhile.
pub fn staging_file(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    path.with_file_name(format!(".soundboars-recording-{name}"))
}

/// `m:ss`, for the dialog.
pub fn format_length(length: Duration) -> String {
    let secs = length.as_secs();
    format!("{}:{:02}", secs / 60, secs % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_files_are_safe_and_never_overwrite() {
        let dir = tempfile::tempdir().expect("temp dir");
        let folder = dir.path();
        assert_eq!(
            new_file(folder, " Boss music "),
            folder.join("Boss music.wav")
        );
        assert_eq!(new_file(folder, "a/b"), folder.join("a_b.wav"));
        assert_eq!(new_file(folder, "..hidden"), folder.join("hidden.wav"));
        assert_eq!(new_file(folder, "  "), folder.join("Recording.wav"));

        std::fs::write(folder.join("Take.wav"), b"").expect("write");
        std::fs::write(folder.join("Take (2).wav"), b"").expect("write");
        assert_eq!(new_file(folder, "Take"), folder.join("Take (3).wav"));
    }

    #[test]
    fn staging_files_are_hidden_next_to_the_file() {
        assert_eq!(
            staging_file(Path::new("/sounds/Take.wav")),
            Path::new("/sounds/.soundboars-recording-Take.wav")
        );
    }

    #[test]
    fn lengths_show_minutes_and_seconds() {
        assert_eq!(format_length(Duration::from_millis(5_900)), "0:05");
        assert_eq!(format_length(Duration::from_secs(61)), "1:01");
    }
}
