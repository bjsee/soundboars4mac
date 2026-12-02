//! The "Record sound" dialog's state: what to record into which tab under which name, and how it
//! goes. Closing the dialog cancels a running recording and drops what it recorded.

use std::path::PathBuf;
use std::time::Duration;

use crate::audio::Source;
use crate::config::TabConfig;
use crate::record::{RecordSource, new_file};

#[derive(Debug, Clone, PartialEq)]
pub struct RecordDialog {
    /// The tab to save into (an index into `config.tabs`).
    pub tab: usize,
    pub source: RecordSource,
    /// The file name without extension; blank means "Recording".
    pub name: String,
    pub status: RecordStatus,
}

#[derive(Debug, Clone, PartialEq)]
pub enum RecordStatus {
    /// Waiting for the user to start recording.
    Idle,
    /// The loudest recent sample (0–1) and how much is recorded so far.
    Recording { level: f32, length: Duration },
    /// Stopped; waiting for the file to be in place.
    Saving,
    /// Why the last attempt failed; the user may try again.
    Failed(String),
}

/// Something the user did in the dialog.
#[derive(Debug, Clone, PartialEq)]
pub enum RecordAction {
    Source(RecordSource),
    Name(String),
    Tab(usize),
    /// Start recording, or try again after a failure.
    Start,
    /// Stop recording and keep it.
    Stop,
    /// Close the dialog, dropping a running recording.
    Close,
}

impl RecordDialog {
    /// The dialog for saving into `tab`.
    pub fn open(tab: usize) -> Self {
        Self {
            tab,
            source: RecordSource::default(),
            name: String::new(),
            status: RecordStatus::Idle,
        }
    }

    /// Recording or saving: the settings can't change any more.
    pub fn is_busy(&self) -> bool {
        matches!(
            self.status,
            RecordStatus::Recording { .. } | RecordStatus::Saving
        )
    }

    pub fn is_recording(&self) -> bool {
        matches!(self.status, RecordStatus::Recording { .. })
    }

    /// Changes the source, name or tab; ignored while busy.
    pub fn edit(&mut self, action: RecordAction) {
        if self.is_busy() {
            return;
        }
        match action {
            RecordAction::Source(source) => self.source = source,
            RecordAction::Name(name) => self.name = name,
            RecordAction::Tab(tab) => self.tab = tab,
            RecordAction::Start | RecordAction::Stop | RecordAction::Close => {}
        }
    }

    pub fn can_start(&self, tabs: &[TabConfig]) -> bool {
        !self.is_busy() && self.tab < tabs.len()
    }

    /// Marks the recording as started and returns the new file to record into, if it can start.
    pub fn start(&mut self, tabs: &[TabConfig]) -> Option<PathBuf> {
        if !self.can_start(tabs) {
            return None;
        }
        self.status = RecordStatus::Recording {
            level: 0.0,
            length: Duration::ZERO,
        };
        Some(new_file(&tabs[self.tab].path, &self.name))
    }

    /// Marks the recording as stopping; returns whether one was running.
    pub fn stop(&mut self) -> bool {
        let recording = self.is_recording();
        if recording {
            self.status = RecordStatus::Saving;
        }
        recording
    }

    pub fn progress(&mut self, level: f32, length: Duration) {
        if self.is_recording() {
            self.status = RecordStatus::Recording { level, length };
        }
    }
}

/// What the source picker offers: the default microphone, what's playing, and every input device.
pub fn record_sources(devices: &[Source]) -> Vec<RecordSource> {
    let devices = devices.iter().map(|device| RecordSource::Device {
        name: device.name.clone(),
        description: device.description.clone(),
    });
    [RecordSource::DefaultMicrophone, RecordSource::WhatsPlaying]
        .into_iter()
        .chain(devices)
        .collect()
}

/// The quietest level the meter shows, in dBFS.
const METER_FLOOR_DB: f32 = -60.0;

/// How full the level meter is for a peak `level` (0–1): on a dB scale from −60 dBFS (empty) to
/// 0 dBFS (full), so speech moves it visibly.
pub fn meter_fraction(level: f32) -> f32 {
    if level <= 0.0 {
        return 0.0;
    }
    let db = 20.0 * level.log10();
    ((db - METER_FLOOR_DB) / -METER_FLOOR_DB).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tabs(dir: &std::path::Path) -> Vec<TabConfig> {
        vec![TabConfig {
            path: dir.to_owned(),
            ..TabConfig::default()
        }]
    }

    #[test]
    fn starting_names_a_new_file_in_the_tab_folder() {
        let dir = tempfile::tempdir().expect("temp dir");
        let tabs = tabs(dir.path());
        let mut dialog = RecordDialog::open(0);
        dialog.edit(RecordAction::Name("Laugh".to_owned()));
        assert_eq!(dialog.start(&tabs), Some(dir.path().join("Laugh.wav")));
        assert!(dialog.is_recording());
        assert_eq!(dialog.start(&tabs), None, "already recording");
    }

    #[test]
    fn settings_are_fixed_while_recording_and_saving() {
        let dir = tempfile::tempdir().expect("temp dir");
        let tabs = tabs(dir.path());
        let mut dialog = RecordDialog::open(0);
        dialog.start(&tabs);
        dialog.edit(RecordAction::Source(RecordSource::WhatsPlaying));
        dialog.progress(0.5, Duration::from_secs(2));
        assert_eq!(
            dialog.status,
            RecordStatus::Recording {
                level: 0.5,
                length: Duration::from_secs(2)
            }
        );
        assert!(dialog.stop());
        assert_eq!(dialog.status, RecordStatus::Saving);
        dialog.edit(RecordAction::Name("x".to_owned()));
        dialog.progress(1.0, Duration::from_secs(3));
        assert_eq!(dialog.source, RecordSource::DefaultMicrophone);
        assert_eq!(dialog.name, "");
        assert_eq!(dialog.status, RecordStatus::Saving);
        assert!(!dialog.stop());
    }

    #[test]
    fn nothing_starts_without_the_tab() {
        let mut dialog = RecordDialog::open(1);
        assert!(!dialog.can_start(&[]));
        assert_eq!(dialog.start(&[]), None);
        assert_eq!(dialog.status, RecordStatus::Idle);
    }

    #[test]
    fn the_meter_shows_decibels() {
        assert_eq!(meter_fraction(0.0), 0.0);
        assert_eq!(meter_fraction(0.0001), 0.0);
        assert!((meter_fraction(0.1) - 2.0 / 3.0).abs() < 1e-4);
        assert_eq!(meter_fraction(1.0), 1.0);
        assert_eq!(meter_fraction(2.0), 1.0);
    }

    #[test]
    fn the_picker_offers_the_defaults_then_the_devices() {
        let usb = Source {
            node_id: 7,
            name: "alsa_input.usb".to_owned(),
            description: "USB Mic".to_owned(),
            priority: 0,
        };
        let sources = record_sources(&[usb]);
        let labels: Vec<_> = sources.iter().map(RecordSource::label).collect();
        assert_eq!(
            labels,
            [
                "Default microphone",
                "What's playing (desktop audio)",
                "USB Mic"
            ]
        );
    }
}
