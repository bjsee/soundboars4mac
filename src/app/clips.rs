//! Clips: a sound file can be on the board several times, e.g. with different parts of it. Every
//! clip has its own name, trim, volume and triggers; clip 0 is the file's own, more clips live in
//! its [`SoundConfig::clips`]. The file itself is never copied.

use std::path::{Path, PathBuf};

use crate::config::{ClipConfig, SoundConfig};
use crate::plays::device::random_u32;

use super::AppState;

/// A clip on the board: a sound file and which of its clips.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ClipId {
    pub path: PathBuf,
    /// 0 is the file's own clip, more clips have the id of their [`ClipConfig`].
    pub clip: u32,
}

impl ClipId {
    pub fn new(path: impl Into<PathBuf>, clip: u32) -> Self {
        Self {
            path: path.into(),
            clip,
        }
    }

    /// The file's own clip.
    pub fn file(path: impl Into<PathBuf>) -> Self {
        Self::new(path, 0)
    }
}

/// The name a clip shows without a name of its own: the file name without extension, numbered by
/// the clip's position among the file's clips, e.g. `Airhorn (2)` for the second.
pub fn default_name(file_stem: &str, position: usize) -> String {
    match position {
        0 => file_stem.to_owned(),
        position => format!("{file_stem} ({})", position + 1),
    }
}

/// The name to save for a clip whose name was edited to `name`: `None` (show `default`) when it's
/// blank or just `default`.
pub fn saved_name(name: &str, default: &str) -> Option<String> {
    let name = name.trim();
    (!name.is_empty() && name != default).then(|| name.to_owned())
}

/// The file name without extension.
pub fn file_stem(path: &Path) -> String {
    path.file_stem()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

/// `<name> (2)`, or the next number that none of `taken` has.
fn numbered_name(name: &str, taken: &[String]) -> String {
    (2_u64..)
        .map(|n| format!("{name} ({n})"))
        .find(|candidate| !taken.contains(candidate))
        .unwrap_or_else(|| name.to_owned())
}

impl AppState {
    /// The clips of the sound file at `path` in id order, starting with its own.
    pub fn clips_of(&self, path: &Path) -> Vec<ClipId> {
        let Some((tab, sound)) = self.library.find(path) else {
            return Vec::new();
        };
        let Some(file) = self
            .config
            .tabs
            .get(tab)
            .and_then(|tab| tab.sounds.get(&sound.key))
        else {
            return vec![ClipId::file(path)];
        };
        let ids = file.with_clips().map(|(clip, _)| clip);
        ids.map(|clip| ClipId::new(path, clip)).collect()
    }

    /// Adds a clip of the same file as `source` with its name (numbered), volume, trim, color and
    /// category, but without its triggers: two tiles never share one. It's shown right after
    /// `source`. Returns the new clip.
    pub fn duplicate_clip(&mut self, source: &ClipId) -> Option<ClipId> {
        let copied = self.sound_config(source)?;
        let taken: Vec<String> = (self.clips_of(&source.path).iter())
            .map(|clip| self.display_name(clip))
            .collect();
        let name = numbered_name(&self.display_name(source), &taken);
        let file = self.sound_config_mut(&ClipId::file(&source.path))?;
        let id = file.next_clip_id(random_u32);
        file.clips.push(ClipConfig {
            id,
            config: SoundConfig {
                name: Some(name),
                volume: copied.volume,
                auto_gain_db: copied.auto_gain_db,
                start_ms: copied.start_ms,
                end_ms: copied.end_ms,
                color: copied.color,
                category: copied.category,
                ..SoundConfig::default()
            },
        });
        let copy = ClipId::new(&source.path, id);
        self.order_after(source, &copy);
        Some(copy)
    }

    /// Removes `clip` from a file that has more clips (also from its tab's order). The file's own
    /// clip is only marked deleted: the file stays for its other clips, which keep their ids.
    /// Returns the clip if it's gone; empty if nothing changed (e.g. for the last clip of a file,
    /// which goes only with the file).
    pub fn delete_clip(&mut self, clip: &ClipId) -> Vec<ClipId> {
        if self.clips_of(&clip.path).len() < 2 || self.sound_config(clip).is_none() {
            return Vec::new();
        }
        let Some(file) = self.sound_config_mut(&ClipId::file(&clip.path)) else {
            return Vec::new();
        };
        if clip.clip == 0 {
            *file = SoundConfig {
                clips: std::mem::take(&mut file.clips),
                own_clip_deleted: true,
                ..SoundConfig::default()
            };
        } else {
            file.clips.retain(|extra| extra.id != clip.clip);
        }
        self.forget_order(clip);
        self.forget_awaited_levels(|id| id == clip);
        vec![clip.clone()]
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::app::triggers::{Resolution, Trigger};
    use crate::config::{ClipKey, Config, TabConfig};
    use crate::midi::{MidiBinding, MidiControl, MidiTrigger};

    struct Fixture {
        dir: tempfile::TempDir,
        state: AppState,
    }

    impl Fixture {
        fn clip(&self, clip: u32) -> ClipId {
            ClipId::new(self.dir.path().join("Airhorn.wav"), clip)
        }
    }

    /// One tab with Airhorn: trimmed, half volume, with a hotkey and a MIDI binding.
    fn fixture() -> Fixture {
        let dir = tempfile::tempdir().expect("temp dir");
        fs::write(dir.path().join("Airhorn.wav"), b"").expect("write");
        let mut tab = TabConfig::for_folder(dir.path().to_owned());
        tab.sounds.insert(
            "Airhorn.wav".to_owned(),
            SoundConfig {
                volume: 0.5,
                start_ms: 100,
                end_ms: Some(900),
                hotkey: "Ctrl+F13".parse().ok(),
                shortcut_id: Some("play-airhorn".to_owned()),
                midi: Some(MidiBinding {
                    port: None,
                    channel: 1,
                    control: MidiControl::Note(36),
                }),
                ..SoundConfig::default()
            },
        );
        let config = Config {
            tabs: vec![tab],
            ..Config::default()
        };
        Fixture {
            state: AppState::new(config),
            dir,
        }
    }

    #[test]
    fn default_names_number_the_clips_by_position() {
        assert_eq!(default_name("Airhorn", 0), "Airhorn");
        assert_eq!(default_name("Airhorn", 1), "Airhorn (2)");
        assert_eq!(default_name("Airhorn", 2), "Airhorn (3)");
    }

    #[test]
    fn unnamed_clips_are_numbered_by_position_not_id() {
        let mut f = fixture();
        let copy = f.state.duplicate_clip(&f.clip(0)).expect("duplicated");
        (f.state.sound_config_mut(&copy).expect("copy")).name = None;
        assert_ne!(copy.clip, 1, "ids are random");
        assert_eq!(f.state.display_name(&copy), "Airhorn (2)");
    }

    #[test]
    fn clips_keep_the_order_they_were_added_in_whatever_their_ids() {
        let mut f = fixture();
        let file = f.state.sound_config_mut(&f.clip(0)).expect("exists");
        for id in [900, 7] {
            file.clips.push(ClipConfig {
                id,
                config: SoundConfig::default(),
            });
        }
        assert_eq!(
            f.state.clips_of(&f.clip(0).path),
            [f.clip(0), f.clip(900), f.clip(7)]
        );
        assert_eq!(f.state.display_name(&f.clip(900)), "Airhorn (2)");
        assert_eq!(f.state.display_name(&f.clip(7)), "Airhorn (3)");
    }

    #[test]
    fn names_are_saved_only_when_they_differ_from_the_default() {
        assert_eq!(saved_name(" Horn ", "Airhorn").as_deref(), Some("Horn"));
        assert_eq!(saved_name(" Airhorn ", "Airhorn"), None);
        assert_eq!(saved_name("  ", "Airhorn"), None);
    }

    #[test]
    fn numbered_names_skip_taken_numbers() {
        let taken = ["Airhorn (2)".to_owned(), "Airhorn (3)".to_owned()];
        assert_eq!(numbered_name("Airhorn", &[]), "Airhorn (2)");
        assert_eq!(numbered_name("Airhorn", &taken), "Airhorn (4)");
    }

    #[test]
    fn duplicates_copy_name_volume_trim_and_color_but_not_triggers() {
        let mut f = fixture();
        let source = f.state.sound_config_mut(&f.clip(0)).expect("exists");
        source.color = "teal".parse().ok();
        source.auto_gain_db = Some(-4.2);
        let copy = f.state.duplicate_clip(&f.clip(0)).expect("duplicated");
        assert_eq!(copy.path, f.clip(0).path);
        assert_ne!(copy.clip, 0);
        assert_eq!(
            f.state.sound_config(&copy),
            Some(SoundConfig {
                name: Some("Airhorn (2)".to_owned()),
                volume: 0.5,
                auto_gain_db: Some(-4.2),
                start_ms: 100,
                end_ms: Some(900),
                color: "teal".parse().ok(),
                ..SoundConfig::default()
            })
        );
        let original = f.state.sound_config(&f.clip(0)).expect("still there");
        assert_eq!(original.shortcut_id.as_deref(), Some("play-airhorn"));
        assert!(original.midi.is_some());
        assert_eq!(f.state.clips_of(&f.clip(0).path), [f.clip(0), copy]);
    }

    #[test]
    fn duplicates_get_the_next_free_number_and_a_new_id() {
        let mut f = fixture();
        let first = f.state.duplicate_clip(&f.clip(0)).expect("duplicated");
        let second = f.state.duplicate_clip(&f.clip(0)).expect("duplicated");
        assert_ne!(first, second);
        assert_eq!(f.state.display_name(&second), "Airhorn (3)");
        let of_copy = f.state.duplicate_clip(&first).expect("duplicated");
        assert_eq!(f.state.display_name(&of_copy), "Airhorn (2) (2)");

        assert_eq!(f.state.delete_clip(&first), std::slice::from_ref(&first));
        let after_delete = f.state.duplicate_clip(&f.clip(0)).expect("duplicated");
        assert_ne!(after_delete, first);
        assert_eq!(f.state.display_name(&after_delete), "Airhorn (2)");
    }

    #[test]
    fn duplicates_follow_their_source_in_a_saved_order_and_leave_it_when_deleted() {
        let mut f = fixture();
        fs::write(f.dir.path().join("Bruh.wav"), b"").expect("write");
        f.state.library.changed(&f.dir.path().join("Bruh.wav"));
        let order = ["Bruh.wav", "Airhorn.wav", "Airhorn.wav#5"].map(ClipKey::from);
        f.state.config.tabs[0].order = order.to_vec();
        let copy = f.state.duplicate_clip(&f.clip(0)).expect("duplicated");
        let shown: Vec<String> = (f.state.visible_clips().iter())
            .map(|clip| f.state.display_name(clip))
            .collect();
        assert_eq!(shown, ["Bruh", "Airhorn", "Airhorn (2)"]);
        let copy_key = ClipKey::new("Airhorn.wav", copy.clip);
        assert_eq!(
            f.state.config.tabs[0].order,
            [
                ClipKey::from("Bruh.wav"),
                ClipKey::from("Airhorn.wav"),
                copy_key,
                ClipKey::from("Airhorn.wav#5")
            ]
        );
        assert_eq!(f.state.delete_clip(&copy), [copy]);
        assert_eq!(f.state.config.tabs[0].order, order, "stale #5 stays");
    }

    #[test]
    fn the_last_clip_of_a_file_is_not_deleted_alone() {
        let mut f = fixture();
        let copy = f.state.duplicate_clip(&f.clip(0)).expect("duplicated");
        assert_eq!(
            f.state.delete_clip(&f.clip(copy.clip ^ 1)),
            [],
            "no such clip"
        );
        assert_eq!(f.state.delete_clip(&copy), std::slice::from_ref(&copy));
        assert_eq!(f.state.sound_config(&copy), None);
        assert_eq!(f.state.clips_of(&f.clip(0).path), [f.clip(0)]);
        assert_eq!(f.state.delete_clip(&f.clip(0)), [], "goes with the file");
        assert!(f.state.sound_config(&f.clip(0)).is_some());
        let gone = ClipId::new("/gone.wav", 1);
        assert!(f.state.duplicate_clip(&gone).is_none());
        assert_eq!(f.state.delete_clip(&gone), []);
    }

    #[test]
    fn deleting_the_files_own_clip_hides_it_and_keeps_the_others_as_they_are() {
        let mut f = fixture();
        fs::write(f.dir.path().join("Bruh.wav"), b"").expect("write");
        f.state.library.changed(&f.dir.path().join("Bruh.wav"));
        let copy = f.state.duplicate_clip(&f.clip(0)).expect("duplicated");
        (f.state.sound_config_mut(&copy).expect("copy")).color = "red".parse().ok();
        let copy_key = ClipKey::new("Airhorn.wav", copy.clip);
        f.state.config.tabs[0].order = vec![
            ClipKey::from("Airhorn.wav"),
            ClipKey::from("Bruh.wav"),
            copy_key.clone(),
        ];
        let before = f.state.sound_config(&copy);

        assert_eq!(f.state.delete_clip(&f.clip(0)), [f.clip(0)]);

        assert_eq!(f.state.sound_config(&f.clip(0)), None);
        assert_eq!(
            f.state.clips_of(&f.clip(0).path),
            std::slice::from_ref(&copy)
        );
        assert_eq!(f.state.sound_config(&copy), before, "unchanged, same id");
        assert_eq!(
            f.state.config.tabs[0].order,
            [ClipKey::from("Bruh.wav"), copy_key]
        );
        let file = &f.state.config.tabs[0].sounds["Airhorn.wav"];
        assert!(file.own_clip_deleted);
        assert_eq!(
            (file.volume, file.start_ms),
            (1.0, 0),
            "its settings are gone"
        );
        assert_eq!(file.shortcut_id, None);
        assert!(f.state.play_request(&f.clip(0)).is_none());
        let table = f.state.trigger_table();
        let hotkey = Trigger::Hotkey("play-airhorn".to_owned());
        let midi = Trigger::Midi(MidiTrigger {
            port: "Pad".to_owned(),
            channel: 1,
            control: MidiControl::Note(36),
        });
        for trigger in [hotkey, midi] {
            assert_eq!(table.resolve(&trigger), Resolution::Run(Vec::new()));
        }
        f.state.search = "Airhorn".to_owned();
        assert_eq!(f.state.visible_clips(), std::slice::from_ref(&copy));
        assert!(f.state.deletes_file(&copy), "the last clip left");
    }
}
