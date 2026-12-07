//! Deleting a clip from the board, after asking in the "Delete sound" window: a clip of a file
//! with more clips only leaves the config ([`AppState::delete_clip`]); the last clip of a file
//! takes the file along to the trash, and its metadata goes too.

use std::path::Path;

use super::{AppState, ClipId};

/// The "Delete sound" window: asks before deleting `clip`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeleteDialog {
    pub clip: ClipId,
}

/// Something the user did in the "Delete sound" window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeleteAction {
    Confirm,
    Close,
}

impl AppState {
    /// Whether deleting `clip` deletes its file: it's the file's last clip.
    pub fn deletes_file(&self, clip: &ClipId) -> bool {
        self.clips_of(&clip.path).len() < 2
    }

    /// Forgets the metadata of all clips of the file at `path` and their places in the order;
    /// returns whether it knew the file.
    pub(super) fn forget_file(&mut self, path: &Path) -> bool {
        let Some((tab, sound)) = self.library.find(path) else {
            return false;
        };
        let key = sound.key.clone();
        let Some(config) = self.config.tabs.get_mut(tab) else {
            return false;
        };
        config.sounds.remove(&key);
        config.order.retain(|entry| entry.file != key);
        self.forget_awaited_levels(|clip| clip.path == path);
        true
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::config::{ClipKey, Config, SoundConfig, TabConfig};

    #[test]
    fn forgetting_a_file_drops_its_clips_and_order_entries() {
        let dir = tempfile::tempdir().expect("temp dir");
        for name in ["Airhorn.wav", "Bruh.wav"] {
            fs::write(dir.path().join(name), b"").expect("write");
        }
        let mut tab = TabConfig::for_folder(dir.path().to_owned());
        tab.sounds
            .insert("Airhorn.wav".to_owned(), SoundConfig::default());
        tab.sounds
            .insert("Bruh.wav".to_owned(), SoundConfig::default());
        tab.order = ["Bruh.wav", "Airhorn.wav#1", "Airhorn.wav"]
            .map(ClipKey::from)
            .to_vec();
        let mut state = AppState::new(Config {
            tabs: vec![tab],
            ..Config::default()
        });
        let airhorn = dir.path().join("Airhorn.wav");
        assert!(state.deletes_file(&ClipId::file(&airhorn)));
        state.duplicate_clip(&ClipId::file(&airhorn));
        assert!(!state.deletes_file(&ClipId::file(&airhorn)));

        assert!(state.forget_file(&airhorn));

        let tab = &state.config.tabs[0];
        assert_eq!(tab.sounds.keys().collect::<Vec<_>>(), ["Bruh.wav"]);
        assert_eq!(tab.order, [ClipKey::from("Bruh.wav")]);
        assert!(!state.forget_file(&dir.path().join("Gone.wav")));
    }
}
