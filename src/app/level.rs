//! Auto leveling: which clips the audio engine measures, and what happens with the results.
//! Pending and leveled clips get their gain stored in the config; legacy clips (volume set by hand
//! before auto leveling) are measured for display only, until "Use auto level" resets them.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::audio::Trim;
use crate::config::{LevelState, SoundConfig, round_gain};

use super::sound_editor::SoundEditor;
use super::{AppState, ClipId};

/// A measurement: a clip with the trim it was measured with.
type LevelKey = (ClipId, Option<Trim>);

/// What the app knows about the clips' measurements.
#[derive(Debug, Default)]
pub struct Levels {
    /// Measurements asked for and not answered yet.
    requested: HashMap<LevelKey, Request>,
    /// The last answered measurement of each clip; it isn't measured again while that still
    /// covers it ([`Done::covers`]), until its file changes.
    done: HashMap<ClipId, Done>,
    /// The measured levels of legacy clips, which are never stored.
    display: HashMap<ClipId, f32>,
    /// Clips whose level is to be stored whatever their volume (whatever their trim, too): they
    /// were pending when it was requested, or "Use auto level" was chosen for them. They count
    /// as pending until a level is stored or the measurement of their current trim fails.
    awaiting: HashSet<ClipId>,
}

#[derive(Debug, Clone, Copy)]
struct Request {
    purpose: Purpose,
    /// How many requests of this measurement the engine hasn't answered yet.
    outstanding: u32,
    /// The file changed since the outstanding requests were made: their answers are stale and it
    /// has to be requested again.
    stale: bool,
    /// The file had a config entry when it was requested; if it has none when the answer
    /// arrives, it was forgotten (e.g. deleted) and the answer must not create one.
    had_config: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Purpose {
    /// Write the gain into the clip's config.
    Store,
    /// Only show it (legacy clips).
    Display,
}

/// An answered measurement of a clip.
#[derive(Debug, Clone, Copy)]
struct Done {
    trim: Option<Trim>,
    outcome: Outcome,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Stored,
    Displayed,
    /// The sound couldn't be measured (e.g. not decodable); trying again won't help until it
    /// changes.
    Failed,
}

impl Done {
    /// Whether the clip, now with `trim` and in `state`, needs no new measurement: a stored gain
    /// covers only a leveled clip, a displayed one only a legacy clip (so a clip that became
    /// pending, e.g. its volume went back to 100 % or another device cleared its gain, is measured
    /// again).
    fn covers(&self, trim: Option<Trim>, state: LevelState) -> bool {
        self.trim == trim
            && match self.outcome {
                Outcome::Stored => matches!(state, LevelState::Leveled(_)),
                Outcome::Displayed => state == LevelState::Legacy,
                Outcome::Failed => true,
            }
    }
}

/// `+4.1 dB`: the sign is always shown.
fn format_gain(gain_db: f32) -> String {
    let gain_db = if gain_db.abs() < 0.05 { 0.0 } else { gain_db };
    format!("{gain_db:+.1} dB")
}

/// The label of a clip that is being measured, or would be with an audio engine.
fn measuring_label(audio_available: bool) -> String {
    if audio_available {
        "Auto level: measuring…".to_owned()
    } else {
        "Auto level: no audio engine".to_owned()
    }
}

impl Levels {
    /// `state`, but `Pending` instead of `Legacy` while the clip awaits a level to store.
    fn awaited(&self, clip: &ClipId, state: LevelState) -> LevelState {
        match state {
            LevelState::Legacy if self.awaiting.contains(clip) => LevelState::Pending,
            state => state,
        }
    }
}

/// The purpose of measuring a clip in `state`.
fn purpose_for(state: LevelState) -> Purpose {
    match state {
        LevelState::Legacy => Purpose::Display,
        LevelState::Pending | LevelState::Leveled(_) => Purpose::Store,
    }
}

/// The "Use auto level" window for a whole tab: asks before resetting its legacy clips.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LevelAllDialog {
    pub tab: usize,
}

/// Something the user did in the "Use auto level" window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LevelAllAction {
    Confirm,
    Close,
}

impl AppState {
    /// The legacy (hand-adjusted) clips of the tab.
    pub fn legacy_clips(&self, tab: usize) -> Vec<ClipId> {
        let Some(folder) = self.library.folders().get(tab) else {
            return Vec::new();
        };
        let clips = (folder.sounds.iter()).flat_map(|sound| self.clips_of(&sound.path));
        clips
            .filter(|clip| self.level_state(clip) == LevelState::Legacy)
            .collect()
    }

    /// "Use auto level" on every legacy clip of the tab; returns whether any changed.
    pub(super) fn use_auto_level_for_tab(&mut self, tab: usize) -> bool {
        let mut changed = false;
        for clip in self.legacy_clips(tab) {
            changed |= self.use_auto_level(&clip);
        }
        changed
    }

    /// The clip's level state from its config, but `Pending` instead of `Legacy` while it awaits
    /// a level to store (e.g. the volume was changed before the measurement arrived).
    pub fn level_state(&self, clip: &ClipId) -> LevelState {
        let state = self.sound_config(clip).unwrap_or_default().level_state();
        self.levels.awaited(clip, state)
    }

    /// The clip's measured gain in dB: the stored one if it's leveled, the one measured for
    /// display if it's legacy; `None` while it's measured.
    pub fn measured_level(&self, clip: &ClipId) -> Option<f32> {
        match self.level_state(clip) {
            LevelState::Leveled(gain_db) => Some(gain_db),
            LevelState::Legacy => self.levels.display.get(clip).copied(),
            LevelState::Pending => None,
        }
    }

    /// Whether the clip's current measurement failed (the sound couldn't be decoded).
    pub fn level_failed(&self, clip: &ClipId) -> bool {
        let trim = self.sound_config(clip).and_then(|config| config.trim());
        (self.levels.done.get(clip))
            .is_some_and(|done| done.trim == trim && done.outcome == Outcome::Failed)
    }

    /// What the editor and the hover text say about the clip's level, e.g. `Auto level: +4.1 dB`.
    pub fn level_label(&self, clip: &ClipId) -> String {
        match self.level_state(clip) {
            LevelState::Leveled(gain_db) => format!("Auto level: {}", format_gain(gain_db)),
            LevelState::Pending if self.level_failed(clip) => {
                "Auto level: couldn't measure the sound".to_owned()
            }
            LevelState::Pending => measuring_label(self.audio_available),
            LevelState::Legacy => match self.measured_level(clip) {
                Some(gain_db) => format!("Not leveled (would be {})", format_gain(gain_db)),
                None => "Not leveled".to_owned(),
            },
        }
    }

    /// What the editor says about its clip's level: after "Use auto level" (not saved yet) the
    /// level the clip will get, else the same as [`Self::level_label`].
    pub fn editor_level_label(&self, editor: &SoundEditor) -> String {
        if !editor.use_auto_level || editor.saved_gain_db.is_some() {
            return self.level_label(&editor.clip);
        }
        match self.measured_level(&editor.clip) {
            Some(gain_db) => format!("Auto level: {} once saved", format_gain(gain_db)),
            None => measuring_label(self.audio_available),
        }
    }

    /// The extra line of a tile's hover text; none while the level is pending.
    pub fn level_hover(&self, clip: &ClipId) -> Option<String> {
        match self.level_state(clip) {
            LevelState::Leveled(gain_db) => {
                let volume = self.sound_config(clip).unwrap_or_default().volume;
                let percent = (volume * 100.0).round();
                Some(format!(
                    "Auto level: {} · Volume: {percent} %",
                    format_gain(gain_db)
                ))
            }
            LevelState::Legacy => {
                Some("Not leveled: volume set by hand before auto leveling".to_owned())
            }
            LevelState::Pending => None,
        }
    }

    /// The measurements to request: every clip of every tab that is neither being measured nor
    /// covered by its last measurement. Records them as requested.
    pub(super) fn level_requests(&mut self) -> Vec<LevelKey> {
        let mut requests = Vec::new();
        for (key, state, has_config) in self.listed_levels() {
            let state = self.levels.awaited(&key.0, state);
            if let Some(request) = self.levels.requested.get_mut(&key) {
                if request.stale {
                    request.stale = false;
                    request.outstanding += 1;
                    request.had_config |= has_config;
                    // Only upgrade: a clip saved early (pending, then a volume) keeps `Store`.
                    if purpose_for(state) == Purpose::Store {
                        request.purpose = Purpose::Store;
                    }
                    if request.purpose == Purpose::Store {
                        self.levels.awaiting.insert(key.0.clone());
                    }
                    requests.push(key);
                }
                continue;
            }
            let done = self.levels.done.get(&key.0);
            if done.is_some_and(|done| done.covers(key.1, state)) {
                continue;
            }
            let request = Request {
                purpose: purpose_for(state),
                outstanding: 1,
                stale: false,
                had_config: has_config,
            };
            if request.purpose == Purpose::Store {
                self.levels.awaiting.insert(key.0.clone());
            }
            self.levels.requested.insert(key.clone(), request);
            requests.push(key);
        }
        requests
    }

    /// Takes in a measurement: stores it (rounded) or keeps it for display, unless the clip is
    /// gone, its trim changed or its file changed since. Returns whether the config changed.
    pub(super) fn level_measured(
        &mut self,
        clip: &ClipId,
        trim: Option<Trim>,
        gain_db: f32,
    ) -> bool {
        let Some(request) = self.answered(clip, trim) else {
            return false;
        };
        let outcome = match request.purpose {
            Purpose::Display => {
                self.levels.display.insert(clip.clone(), gain_db);
                Some(false)
            }
            Purpose::Store => self.store_level(clip, request.had_config, round_gain(gain_db)),
        };
        let Some(changed) = outcome else {
            self.levels.awaiting.remove(clip);
            return false; // The clip's config is gone.
        };
        if request.purpose == Purpose::Store {
            self.levels.awaiting.remove(clip);
            self.refresh_editor_level(clip, round_gain(gain_db));
        }
        let outcome = match request.purpose {
            Purpose::Store => Outcome::Stored,
            Purpose::Display => Outcome::Displayed,
        };
        self.levels
            .done
            .insert(clip.clone(), Done { trim, outcome });
        changed
    }

    /// Takes in that a measurement failed (the sound couldn't be decoded): the clip isn't
    /// measured again until its trim or its file changes.
    pub(super) fn level_measure_failed(&mut self, clip: &ClipId, trim: Option<Trim>) {
        if self.answered(clip, trim).is_some() {
            self.levels.awaiting.remove(clip);
            let outcome = Outcome::Failed;
            self.levels
                .done
                .insert(clip.clone(), Done { trim, outcome });
        }
    }

    /// Forgets the measurements of the file at `path` (it changed on disk): its clips are
    /// measured again, and answers to requests made before are ignored.
    pub(super) fn forget_levels(&mut self, path: &Path) {
        self.levels.done.retain(|clip, _| clip.path != path);
        self.levels.display.retain(|clip, _| clip.path != path);
        for ((clip, _), request) in &mut self.levels.requested {
            if clip.path == path {
                request.stale = true;
            }
        }
    }

    /// "Use auto level" on a legacy clip: resets its volume to 100 %, so it's measured and stored
    /// like a pending clip. Returns whether it changed (only legacy clips do).
    pub(super) fn use_auto_level(&mut self, clip: &ClipId) -> bool {
        let Some(config) = self.existing_config_mut(clip) else {
            return false;
        };
        if config.level_state() != LevelState::Legacy {
            return false;
        }
        config.volume = 1.0;
        self.await_level(clip);
        true
    }

    /// Stores the clip's next level whatever its volume (it was saved from the editor after "Use
    /// auto level"): it's measured again, and measurements on their way are stored.
    pub(super) fn await_level(&mut self, clip: &ClipId) {
        self.levels.done.remove(clip);
        self.levels.display.remove(clip);
        for ((id, _), request) in &mut self.levels.requested {
            if id == clip {
                request.purpose = Purpose::Store;
            }
        }
        self.levels.awaiting.insert(clip.clone());
    }

    /// The clips no longer exist: they await no level.
    pub(super) fn forget_awaited_levels(&mut self, gone: impl Fn(&ClipId) -> bool) {
        self.levels.awaiting.retain(|clip| !gone(clip));
    }

    /// An editor open on the clip shows (and previews with) its new level.
    fn refresh_editor_level(&mut self, clip: &ClipId, gain_db: f32) {
        if let Some(editor) = self.editor.as_mut().filter(|editor| &editor.clip == clip) {
            editor.saved_gain_db = Some(gain_db);
        }
    }

    /// Counts an answer to the request `(clip, trim)`. Returns the request if the answer is to be
    /// used: one was outstanding, the file didn't change since and the clip still has this trim.
    fn answered(&mut self, clip: &ClipId, trim: Option<Trim>) -> Option<Request> {
        let key = (clip.clone(), trim);
        let request = self.levels.requested.get_mut(&key)?;
        request.outstanding = request.outstanding.saturating_sub(1);
        let answered = *request;
        if request.outstanding == 0 {
            self.levels.requested.remove(&key);
        }
        let current = self.sound_config(clip).map(|config| config.trim());
        (!answered.stale && current == Some(trim)).then_some(answered)
    }

    /// Every clip of every tab: its measurement key, its level state and whether its file has a
    /// config entry.
    fn listed_levels(&self) -> Vec<(LevelKey, LevelState, bool)> {
        let mut listed = Vec::new();
        for (folder, tab) in self.library.folders().iter().zip(&self.config.tabs) {
            for sound in &folder.sounds {
                let Some(file) = tab.sounds.get(&sound.key) else {
                    let key = (ClipId::file(&sound.path), None);
                    listed.push((key, LevelState::Pending, false));
                    continue;
                };
                listed.extend(file.with_clips().map(|(id, config)| {
                    let key = (ClipId::new(&sound.path, id), config.trim());
                    (key, config.level_state(), true)
                }));
            }
        }
        listed
    }

    /// Writes the gain into the clip's config; creates the config of a file's own clip only if
    /// the file had none when it was requested either. Returns whether it changed, `None` if the
    /// clip's config is gone.
    fn store_level(&mut self, clip: &ClipId, had_config: bool, gain_db: f32) -> Option<bool> {
        let config = if clip.clip == 0 && !had_config {
            self.sound_config_mut(clip)
        } else {
            self.existing_config_mut(clip)
        }?;
        let changed = config.auto_gain_db != Some(gain_db);
        config.auto_gain_db = Some(gain_db);
        Some(changed)
    }

    /// The clip's config to change, without creating one.
    fn existing_config_mut(&mut self, clip: &ClipId) -> Option<&mut SoundConfig> {
        let (tab, sound) = self.library.find(&clip.path)?;
        let key = sound.key.clone();
        let file = self.config.tabs.get_mut(tab)?.sounds.get_mut(&key)?;
        file.clip_mut(clip.clip)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use super::*;
    use crate::app::sound_editor::EditorAction;
    use crate::config::{ClipConfig, Config, TabConfig};

    const TRIM_A: Trim = Trim {
        start_ms: 100,
        end_ms: Some(900),
    };
    const TRIM_B: Trim = Trim {
        start_ms: 200,
        end_ms: None,
    };

    struct Fixture {
        _dir: tempfile::TempDir,
        state: AppState,
        /// Airhorn.wav: pending, with an extra clip 1 (legacy, volume 0.5).
        airhorn: PathBuf,
        /// Bruh.wav: no config entry at all.
        bruh: PathBuf,
    }

    fn fixture() -> Fixture {
        let dir = tempfile::tempdir().expect("temp dir");
        for name in ["Airhorn.wav", "Bruh.wav"] {
            fs::write(dir.path().join(name), b"").expect("write");
        }
        let mut tab = TabConfig::for_folder(dir.path().to_owned());
        let legacy = SoundConfig {
            volume: 0.5,
            ..SoundConfig::default()
        };
        tab.sounds.insert(
            "Airhorn.wav".to_owned(),
            SoundConfig {
                clips: vec![ClipConfig {
                    id: 1,
                    config: legacy,
                }],
                ..SoundConfig::default()
            },
        );
        let state = AppState::new(Config {
            tabs: vec![tab],
            ..Config::default()
        });
        Fixture {
            airhorn: dir.path().join("Airhorn.wav"),
            bruh: dir.path().join("Bruh.wav"),
            _dir: dir,
            state,
        }
    }

    impl Fixture {
        fn airhorn(&self) -> ClipId {
            ClipId::file(&self.airhorn)
        }

        fn legacy(&self) -> ClipId {
            ClipId::new(&self.airhorn, 1)
        }

        fn bruh(&self) -> ClipId {
            ClipId::file(&self.bruh)
        }

        fn config(&self, clip: &ClipId) -> SoundConfig {
            self.state.sound_config(clip).expect("exists")
        }

        fn config_mut(&mut self, clip: &ClipId) -> &mut SoundConfig {
            self.state.sound_config_mut(clip).expect("exists")
        }

        fn requested(&mut self) -> Vec<LevelKey> {
            self.state.level_requests()
        }
    }

    #[test]
    fn pending_and_leveled_clips_are_measured_once() {
        let mut f = fixture();
        f.config_mut(&f.airhorn()).auto_gain_db = Some(-3.0);
        assert_eq!(
            f.requested(),
            [(f.airhorn(), None), (f.legacy(), None), (f.bruh(), None)]
        );
        assert_eq!(f.requested(), []);
    }

    #[test]
    fn measurements_of_pending_clips_are_stored_rounded() {
        let mut f = fixture();
        f.requested();
        assert!(f.state.level_measured(&f.airhorn(), None, -4.249));
        assert_eq!(f.config(&f.airhorn()).auto_gain_db, Some(-4.2));
        assert_eq!(f.state.level_state(&f.airhorn()), LevelState::Leveled(-4.2));

        f.state.forget_levels(&f.airhorn.clone());
        assert_eq!(f.requested(), [(f.airhorn(), None), (f.legacy(), None)]);
        assert!(!f.state.level_measured(&f.airhorn(), None, -4.2));
    }

    #[test]
    fn untouched_files_get_a_config_entry_once_leveled() {
        let mut f = fixture();
        f.requested();
        assert!(f.state.level_measured(&f.bruh(), None, 2.0));
        assert_eq!(
            f.state.config.tabs[0].sounds["Bruh.wav"].auto_gain_db,
            Some(2.0)
        );
    }

    #[test]
    fn legacy_clips_are_measured_for_display_only() {
        let mut f = fixture();
        f.requested();
        assert!(!f.state.level_measured(&f.legacy(), None, -2.5));
        assert_eq!(f.config(&f.legacy()).auto_gain_db, None);
        assert_eq!(f.state.measured_level(&f.legacy()), Some(-2.5));
        assert_eq!(f.state.level_state(&f.legacy()), LevelState::Legacy);
        assert_eq!(f.requested(), [], "measured once");
    }

    #[test]
    fn stale_levels_are_dropped() {
        let mut f = fixture();
        let airhorn = f.airhorn();
        f.config_mut(&airhorn).start_ms = TRIM_A.start_ms;
        f.config_mut(&airhorn).end_ms = TRIM_A.end_ms;
        f.requested();
        f.config_mut(&airhorn).start_ms = TRIM_B.start_ms;
        f.config_mut(&airhorn).end_ms = TRIM_B.end_ms;

        assert!(!f.state.level_measured(&airhorn, Some(TRIM_A), -4.0));
        assert_eq!(f.config(&airhorn).auto_gain_db, None);
        assert_eq!(f.requested(), [(airhorn, Some(TRIM_B))]);
    }

    #[test]
    fn a_trim_changed_back_is_measured_again() {
        let mut f = fixture();
        let airhorn = f.airhorn();
        f.requested();
        assert!(f.state.level_measured(&airhorn, None, -4.0));
        f.config_mut(&airhorn).start_ms = TRIM_B.start_ms;
        assert_eq!(f.requested(), [(airhorn.clone(), Some(TRIM_B))]);
        assert!(f.state.level_measured(&airhorn, Some(TRIM_B), -1.0));

        f.config_mut(&airhorn).start_ms = 0;
        assert_eq!(f.requested(), [(airhorn, None)], "the level is TRIM_B's");
    }

    #[test]
    fn changed_files_are_measured_again() {
        let mut f = fixture();
        f.requested();
        assert!(f.state.level_measured(&f.airhorn(), None, -4.0));
        assert_eq!(f.requested(), []);

        f.state.forget_levels(&f.airhorn.clone());
        assert_eq!(f.requested(), [(f.airhorn(), None), (f.legacy(), None)]);
    }

    #[test]
    fn answers_requested_before_a_file_changed_are_ignored() {
        let mut f = fixture();
        f.requested();
        f.state.forget_levels(&f.airhorn.clone());
        assert!(!f.state.level_measured(&f.airhorn(), None, -1.0));
        assert_eq!(f.config(&f.airhorn()).auto_gain_db, None);
        assert_eq!(f.requested(), [(f.airhorn(), None), (f.legacy(), None)]);
    }

    #[test]
    fn a_changed_file_measured_twice_keeps_the_last_result() {
        let mut f = fixture();
        f.requested();
        f.state.forget_levels(&f.airhorn.clone());
        assert_eq!(f.requested(), [(f.airhorn(), None), (f.legacy(), None)]);

        assert!(f.state.level_measured(&f.airhorn(), None, -1.0));
        assert!(f.state.level_measured(&f.airhorn(), None, -5.0));
        assert_eq!(f.config(&f.airhorn()).auto_gain_db, Some(-5.0));
        assert!(
            !f.state.level_measured(&f.airhorn(), None, -9.0),
            "no request"
        );
        assert_eq!(f.requested(), [], "done");
    }

    #[test]
    fn levels_of_gone_clips_are_ignored() {
        let mut f = fixture();
        let extra = ClipId::new(&f.airhorn, 2);
        f.config_mut(&f.airhorn()).clips.push(ClipConfig {
            id: 2,
            config: SoundConfig::default(),
        });
        f.requested();
        f.config_mut(&f.airhorn()).clips.retain(|clip| clip.id != 2);
        assert!(!f.state.level_measured(&extra, None, -4.0));
        assert!(f.state.sound_config(&extra).is_none(), "not recreated");

        assert!(f.state.forget_file(&f.airhorn.clone()));
        assert!(!f.state.level_measured(&f.airhorn(), None, -4.0));
        assert!(!f.state.config.tabs[0].sounds.contains_key("Airhorn.wav"));
    }

    #[test]
    fn pending_clips_saved_early_still_get_leveled() {
        let mut f = fixture();
        f.requested();
        f.config_mut(&f.airhorn()).volume = 0.7;
        assert_eq!(f.state.level_state(&f.airhorn()), LevelState::Pending);
        assert_eq!(f.state.measured_level(&f.airhorn()), None);

        assert!(f.state.level_measured(&f.airhorn(), None, -3.0));
        assert_eq!(f.state.level_state(&f.airhorn()), LevelState::Leveled(-3.0));
        assert_eq!(f.config(&f.airhorn()).volume, 0.7);
    }

    #[test]
    fn pending_clips_saved_early_with_a_new_trim_get_the_new_trims_level() {
        let mut f = fixture();
        let airhorn = f.airhorn();
        f.requested();
        let config = f.config_mut(&airhorn);
        config.start_ms = TRIM_B.start_ms;
        config.volume = 0.8;
        assert_eq!(f.state.level_state(&airhorn), LevelState::Pending);
        assert_eq!(f.requested(), [(airhorn.clone(), Some(TRIM_B))]);

        assert!(!f.state.level_measured(&airhorn, None, -4.0), "old trim");
        assert_eq!(f.config(&airhorn).auto_gain_db, None);
        assert_eq!(f.state.level_state(&airhorn), LevelState::Pending);

        assert!(f.state.level_measured(&airhorn, Some(TRIM_B), -3.0));
        assert_eq!(f.state.level_state(&airhorn), LevelState::Leveled(-3.0));
        assert_eq!(f.config(&airhorn).volume, 0.8);
    }

    #[test]
    fn legacy_clips_awaiting_a_level_store_it_at_any_volume() {
        let mut f = fixture();
        f.requested();
        f.state.level_measured(&f.legacy(), None, -2.5);
        f.state.await_level(&f.legacy());
        assert_eq!(f.state.level_state(&f.legacy()), LevelState::Pending);
        assert_eq!(f.requested(), [(f.legacy(), None)]);

        assert!(f.state.level_measured(&f.legacy(), None, -2.0));
        assert_eq!(f.state.level_state(&f.legacy()), LevelState::Leveled(-2.0));
        assert_eq!(f.config(&f.legacy()).volume, 0.5);
    }

    #[test]
    fn deleted_clips_no_longer_await_a_level() {
        let mut f = fixture();
        f.requested();
        f.state.await_level(&f.legacy());
        assert_eq!(f.state.delete_clip(&f.legacy()), [f.legacy()]);
        f.config_mut(&f.airhorn()).clips.push(ClipConfig {
            id: 1,
            config: SoundConfig {
                volume: 0.5,
                ..SoundConfig::default()
            },
        });
        assert_eq!(f.state.level_state(&f.legacy()), LevelState::Legacy);

        f.config_mut(&f.airhorn()).volume = 0.5;
        assert_eq!(f.state.level_state(&f.airhorn()), LevelState::Pending);
        assert!(f.state.forget_file(&f.airhorn.clone()));
        f.config_mut(&f.airhorn()).volume = 0.5;
        assert_eq!(f.state.level_state(&f.airhorn()), LevelState::Legacy);
    }

    #[test]
    fn pending_clips_without_an_audio_engine_say_so() {
        let mut f = fixture();
        f.state.audio_available = false;
        assert_eq!(
            f.state.level_label(&f.airhorn()),
            "Auto level: no audio engine"
        );
    }

    #[test]
    fn the_editor_shows_the_coming_level_after_use_auto_level() {
        let mut f = fixture();
        f.requested();
        let config = f.config(&f.legacy());
        let mut editor = SoundEditor::open(&f.legacy(), &config, f.state.default_name(&f.legacy()));
        assert_eq!(f.state.editor_level_label(&editor), "Not leveled");
        editor.apply(EditorAction::UseAutoLevel);
        assert_eq!(
            f.state.editor_level_label(&editor),
            "Auto level: measuring…"
        );
        f.state.level_measured(&f.legacy(), None, 4.12);
        assert_eq!(
            f.state.editor_level_label(&editor),
            "Auto level: +4.1 dB once saved"
        );
        f.state.audio_available = false;
        f.state.levels.display.clear();
        assert_eq!(
            f.state.editor_level_label(&editor),
            "Auto level: no audio engine"
        );
    }

    #[test]
    fn legacy_clips_set_back_to_full_volume_are_measured_again() {
        let mut f = fixture();
        f.requested();
        f.state.level_measured(&f.legacy(), None, -2.5);
        assert_eq!(f.requested(), []);

        f.config_mut(&f.legacy()).volume = 1.0;
        assert_eq!(f.requested(), [(f.legacy(), None)]);
        assert!(f.state.level_measured(&f.legacy(), None, -2.5));
        assert_eq!(f.state.level_state(&f.legacy()), LevelState::Leveled(-2.5));
    }

    #[test]
    fn leveled_clips_whose_gain_was_cleared_are_measured_again() {
        let mut f = fixture();
        f.requested();
        assert!(f.state.level_measured(&f.airhorn(), None, -4.0));
        assert_eq!(f.requested(), []);

        // E.g. another device's folder file without the gain.
        f.config_mut(&f.airhorn()).auto_gain_db = None;
        assert_eq!(f.requested(), [(f.airhorn(), None)]);
    }

    #[test]
    fn failed_measurements_are_retried_only_once_the_file_changes() {
        let mut f = fixture();
        f.requested();
        f.config_mut(&f.airhorn()).volume = 0.5;
        assert_eq!(f.state.level_state(&f.airhorn()), LevelState::Pending);

        f.state.level_measure_failed(&f.airhorn(), None);
        assert_eq!(f.state.level_state(&f.airhorn()), LevelState::Legacy);
        assert_eq!(f.requested(), [], "not retried");
        f.config_mut(&f.airhorn()).volume = 1.0;
        assert_eq!(f.requested(), [], "not even when pending");

        f.state.forget_levels(&f.airhorn.clone());
        assert_eq!(f.requested(), [(f.airhorn(), None), (f.legacy(), None)]);
    }

    #[test]
    fn failures_requested_before_a_file_changed_are_ignored() {
        let mut f = fixture();
        f.requested();
        f.state.forget_levels(&f.airhorn.clone());
        f.state.level_measure_failed(&f.airhorn(), None);
        assert_eq!(f.requested(), [(f.airhorn(), None), (f.legacy(), None)]);
    }

    #[test]
    fn clips_requested_again_after_a_change_are_measured_for_their_state() {
        let mut f = fixture();
        f.requested();
        f.state.forget_levels(&f.airhorn.clone());
        f.config_mut(&f.legacy()).volume = 1.0;
        assert_eq!(f.requested(), [(f.airhorn(), None), (f.legacy(), None)]);
        assert!(f.state.level_measured(&f.legacy(), None, -1.0), "stored");
        assert!(f.state.level_measured(&f.legacy(), None, -2.0));
        assert_eq!(f.config(&f.legacy()).auto_gain_db, Some(-2.0));
    }

    #[test]
    fn level_labels() {
        let mut f = fixture();
        f.requested();
        assert_eq!(f.state.level_label(&f.airhorn()), "Auto level: measuring…");
        assert_eq!(f.state.level_hover(&f.airhorn()), None);
        assert_eq!(f.state.level_label(&f.legacy()), "Not leveled");
        f.state.level_measured(&f.legacy(), None, 4.12);
        assert_eq!(
            f.state.level_label(&f.legacy()),
            "Not leveled (would be +4.1 dB)"
        );
        assert_eq!(
            f.state.level_hover(&f.legacy()).as_deref(),
            Some("Not leveled: volume set by hand before auto leveling")
        );
        f.state.level_measured(&f.airhorn(), None, 4.12);
        assert_eq!(f.state.level_label(&f.airhorn()), "Auto level: +4.1 dB");
        assert_eq!(
            f.state.level_hover(&f.airhorn()).as_deref(),
            Some("Auto level: +4.1 dB · Volume: 100 %")
        );
        f.state.level_measured(&f.bruh(), None, -3.0);
        assert_eq!(f.state.level_label(&f.bruh()), "Auto level: -3.0 dB");

        let mut f = fixture();
        f.requested();
        f.state.level_measure_failed(&f.airhorn(), None);
        assert!(f.state.level_failed(&f.airhorn()));
        assert!(!f.state.level_failed(&f.legacy()));
        assert_eq!(
            f.state.level_label(&f.airhorn()),
            "Auto level: couldn't measure the sound"
        );
    }

    #[test]
    fn an_open_editor_shows_a_new_level() {
        let mut f = fixture();
        f.requested();
        let config = f.config(&f.airhorn());
        f.state.editor = Some(crate::app::sound_editor::SoundEditor::open(
            &f.airhorn(),
            &config,
            "Airhorn".to_owned(),
        ));
        assert!(f.state.level_measured(&f.airhorn(), None, -4.249));
        let editor = f.state.editor.as_ref().expect("open");
        assert_eq!(editor.saved_gain_db, Some(-4.2));
    }

    #[test]
    fn legacy_clips_lists_only_legacy_clips_of_the_tab() {
        let f = fixture();
        assert_eq!(f.state.legacy_clips(0), [f.legacy()]);
        assert_eq!(f.state.legacy_clips(1), []);
    }

    #[test]
    fn use_auto_level_resets_the_volume() {
        let mut f = fixture();
        f.requested();
        f.state.level_measured(&f.legacy(), None, -2.5);
        assert!(f.state.use_auto_level(&f.legacy()));
        assert_eq!(f.config(&f.legacy()).volume, 1.0);
        assert_eq!(f.state.measured_level(&f.legacy()), None);
        assert_eq!(f.requested(), [(f.legacy(), None)]);
        assert!(f.state.level_measured(&f.legacy(), None, -2.5));
        assert_eq!(f.state.level_state(&f.legacy()), LevelState::Leveled(-2.5));

        assert!(!f.state.use_auto_level(&f.legacy()), "leveled");
        assert_eq!(f.config(&f.legacy()).volume, 1.0);
    }

    #[test]
    fn use_auto_level_while_measuring_stores_the_answer() {
        let mut f = fixture();
        f.requested();
        assert!(f.state.use_auto_level(&f.legacy()));
        assert_eq!(f.requested(), [], "already being measured");
        assert!(f.state.level_measured(&f.legacy(), None, -2.5));
        assert_eq!(f.config(&f.legacy()).auto_gain_db, Some(-2.5));
    }
}
