//! Categories: named groups of a tab's clips ([`TabConfig::categories`], one per clip in
//! [`SoundConfig::category`](crate::config::SoundConfig::category)). The board shows them as
//! collapsible sections or in a pane on the left; clips without one (or with a name the tab has no
//! category of) are "Uncategorized".

use crate::config::{CategoryConfig, SoundConfig, TabConfig};

use super::AppState;
use super::clips::ClipId;

pub const UNCATEGORIZED: &str = "Uncategorized";

/// The clips of a tab with the same category.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Group {
    Category(String),
    Uncategorized,
}

impl Group {
    /// The category name to save for clips of this group.
    pub fn category(&self) -> Option<String> {
        match self {
            Self::Category(name) => Some(name.clone()),
            Self::Uncategorized => None,
        }
    }

    pub fn title(&self) -> &str {
        match self {
            Self::Category(name) => name,
            Self::Uncategorized => UNCATEGORIZED,
        }
    }
}

/// What the two-pane layout shows on the right.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Pane {
    #[default]
    All,
    Group(Group),
}

/// A part of the board: a header (unless the tab has no categories) and its clips.
#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    pub header: Option<SectionHeader>,
    pub clips: Vec<ClipId>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SectionHeader {
    pub title: String,
    /// The group of the selected tab the section shows: it collapses and takes dropped clips.
    /// `None` for search results.
    pub group: Option<Group>,
    pub collapsed: bool,
}

/// An entry of the category pane.
#[derive(Debug, Clone, PartialEq)]
pub struct PaneEntry {
    pub pane: Pane,
    pub title: String,
    pub count: usize,
}

/// Why a category name can't be used in a tab, if it can't.
pub fn name_problem(
    categories: &[CategoryConfig],
    name: &str,
    renaming: Option<&str>,
) -> Option<&'static str> {
    let name = name.trim();
    if name.is_empty() {
        return Some("Enter a name.");
    }
    if name.eq_ignore_ascii_case(UNCATEGORIZED) {
        return Some("“Uncategorized” is reserved.");
    }
    let taken = (categories.iter())
        .any(|category| category.name == name && Some(category.name.as_str()) != renaming);
    taken.then_some("The tab already has a category with this name.")
}

/// Gives every clip of the tab in category `from` the category `to`: the files' own clips and
/// their more clips.
fn recategorize(tab: &mut TabConfig, from: &str, to: Option<&str>) {
    let retag = |config: &mut SoundConfig| {
        if config.category.as_deref() == Some(from) {
            config.category = to.map(str::to_owned);
        }
    };
    for sound in tab.sounds.values_mut() {
        retag(sound);
        sound
            .clips
            .iter_mut()
            .for_each(|clip| retag(&mut clip.config));
    }
}

impl AppState {
    /// The categories of the selected tab.
    pub fn categories(&self) -> &[CategoryConfig] {
        self.tab_categories(self.tab)
    }

    /// The categories of the clip's tab.
    pub fn clip_categories(&self, clip: &ClipId) -> &[CategoryConfig] {
        match self.library.find(&clip.path) {
            Some((tab, _)) => self.tab_categories(tab),
            None => &[],
        }
    }

    /// The tab of the clip, or the selected one for no clip.
    pub fn tab_of(&self, clip: Option<&ClipId>) -> usize {
        let tab = clip.and_then(|clip| self.library.find(&clip.path));
        tab.map_or(self.tab, |(tab, _)| tab)
    }

    fn tab_categories(&self, tab: usize) -> &[CategoryConfig] {
        (self.config.tabs.get(tab)).map_or(&[], |tab| tab.categories.as_slice())
    }

    /// The groups of a tab in display order: its categories, then "Uncategorized".
    fn groups(&self, tab: usize) -> Vec<Group> {
        let categories = self.tab_categories(tab).iter();
        let categories = categories.map(|category| Group::Category(category.name.clone()));
        categories.chain([Group::Uncategorized]).collect()
    }

    /// The clip's category, if its tab has it.
    pub fn group_of(&self, clip: &ClipId) -> Group {
        let Some((tab, _)) = self.library.find(&clip.path) else {
            return Group::Uncategorized;
        };
        let category = self.sound_config(clip).and_then(|config| config.category);
        let categories = self.tab_categories(tab);
        match category {
            Some(name) if categories.iter().any(|category| category.name == name) => {
                Group::Category(name)
            }
            _ => Group::Uncategorized,
        }
    }

    fn is_collapsed(&self, group: &Group) -> bool {
        let Some(tab) = self.config.tabs.get(self.tab) else {
            return false;
        };
        match group {
            Group::Category(name) => {
                (tab.categories.iter()).any(|category| category.name == *name && category.collapsed)
            }
            Group::Uncategorized => tab.uncategorized_collapsed,
        }
    }

    /// The selected tab's clips by category: one section per category (also empty ones, so clips
    /// can be dropped there), then the uncategorized clips if there are any. A tab without
    /// categories is one section without a header.
    pub fn sections(&self) -> Vec<Section> {
        let clips = self.tab_clips();
        if self.categories().is_empty() {
            return vec![Section {
                header: None,
                clips,
            }];
        }
        let mut groups = self.split_by_group(self.tab, clips);
        groups.retain(|(group, clips)| *group != Group::Uncategorized || !clips.is_empty());
        (groups.into_iter())
            .map(|(group, clips)| Section {
                header: Some(SectionHeader {
                    title: group.title().to_owned(),
                    collapsed: self.is_collapsed(&group),
                    group: Some(group),
                }),
                clips,
            })
            .collect()
    }

    /// `clips` of `tab` by group, in the tab's group order (empty groups included).
    fn split_by_group(&self, tab: usize, clips: Vec<ClipId>) -> Vec<(Group, Vec<ClipId>)> {
        let mut groups: Vec<(Group, Vec<ClipId>)> = (self.groups(tab).into_iter())
            .map(|group| (group, Vec::new()))
            .collect();
        for clip in clips {
            let group = self.group_of(&clip);
            if let Some((_, members)) = groups.iter_mut().find(|(other, _)| *other == group) {
                members.push(clip);
            }
        }
        groups
    }

    /// The search results by tab and category, each a section titled `Tab · Category` (just the
    /// tab's name if it has no categories).
    pub fn search_sections(&self) -> Vec<Section> {
        let results = self.search_results();
        let mut sections = Vec::new();
        for (tab, config) in self.config.tabs.iter().enumerate() {
            let in_tab: Vec<ClipId> = (results.iter())
                .filter(|clip| self.library.find(&clip.path).is_some_and(|(t, _)| t == tab))
                .cloned()
                .collect();
            if in_tab.is_empty() {
                continue;
            }
            let tab_name = config.display_name();
            if config.categories.is_empty() {
                sections.push(search_section(tab_name, in_tab));
                continue;
            }
            for (group, clips) in self.split_by_group(tab, in_tab) {
                if !clips.is_empty() {
                    sections.push(search_section(
                        format!("{tab_name} · {}", group.title()),
                        clips,
                    ));
                }
            }
        }
        sections
    }

    /// What the two-pane layout shows on the right for the selected tab: what was selected last,
    /// unless that category is gone.
    pub fn pane(&self) -> Pane {
        let Some(tab) = self.config.tabs.get(self.tab) else {
            return Pane::All;
        };
        let selected = self.panes.get(&tab.path).cloned().unwrap_or_default();
        let exists = match &selected {
            Pane::All => true,
            Pane::Group(Group::Uncategorized) => !tab.categories.is_empty(),
            Pane::Group(Group::Category(name)) => {
                tab.categories.iter().any(|category| category.name == *name)
            }
        };
        if exists { selected } else { Pane::All }
    }

    pub fn select_pane(&mut self, pane: Pane) {
        if let Some(tab) = self.config.tabs.get(self.tab) {
            self.panes.insert(tab.path.clone(), pane);
        }
    }

    /// The category pane: "All", the categories, and "Uncategorized" if there are categories.
    pub fn pane_entries(&self) -> Vec<PaneEntry> {
        let clips = self.tab_clips();
        let all = PaneEntry {
            pane: Pane::All,
            title: "All".to_owned(),
            count: clips.len(),
        };
        if self.categories().is_empty() {
            return vec![all];
        }
        let groups = self.split_by_group(self.tab, clips);
        let groups = groups.into_iter().map(|(group, clips)| PaneEntry {
            title: group.title().to_owned(),
            count: clips.len(),
            pane: Pane::Group(group),
        });
        std::iter::once(all).chain(groups).collect()
    }

    /// The clips of the selected pane entry, in the tab's order.
    pub fn pane_clips(&self) -> Vec<ClipId> {
        let clips = self.tab_clips();
        match self.pane() {
            Pane::All => clips,
            Pane::Group(group) => (clips.into_iter())
                .filter(|clip| self.group_of(clip) == group)
                .collect(),
        }
    }

    /// Puts the clip into a category of its tab (`None`: none); returns whether that changed it.
    pub fn set_category(&mut self, clip: &ClipId, category: Option<&str>) -> bool {
        let Some((tab, _)) = self.library.find(&clip.path) else {
            return false;
        };
        let known = category.is_none_or(|name| {
            (self.tab_categories(tab).iter()).any(|category| category.name == name)
        });
        if !known || self.group_of(clip).category().as_deref() == category {
            return false;
        }
        let Some(config) = self.sound_config_mut(clip) else {
            return false;
        };
        config.category = category.map(str::to_owned);
        true
    }

    /// Adds a category at the end of the tab's; returns whether the name could be used.
    pub fn add_category(&mut self, tab: usize, name: &str) -> bool {
        if name_problem(self.tab_categories(tab), name, None).is_some() {
            return false;
        }
        let Some(config) = self.config.tabs.get_mut(tab) else {
            return false;
        };
        config.categories.push(CategoryConfig::new(name.trim()));
        true
    }

    /// Renames a category of the tab, and its clips' category with it; returns whether it did.
    pub fn rename_category(&mut self, tab: usize, old: &str, new: &str) -> bool {
        let new = new.trim();
        if new == old || name_problem(self.tab_categories(tab), new, Some(old)).is_some() {
            return false;
        }
        let Some(config) = self.config.tabs.get_mut(tab) else {
            return false;
        };
        let Some(category) = config.categories.iter_mut().find(|c| c.name == old) else {
            return false;
        };
        category.name = new.to_owned();
        recategorize(config, old, Some(new));
        true
    }

    /// Removes a category of the selected tab; its clips become uncategorized. Returns whether it
    /// existed.
    pub fn delete_category(&mut self, name: &str) -> bool {
        let Some(config) = self.config.tabs.get_mut(self.tab) else {
            return false;
        };
        let before = config.categories.len();
        config.categories.retain(|category| category.name != name);
        if config.categories.len() == before {
            return false;
        }
        recategorize(config, name, None);
        true
    }

    /// Moves a category of the selected tab one place up (or down); returns whether it moved.
    pub fn move_category(&mut self, name: &str, up: bool) -> bool {
        let Some(config) = self.config.tabs.get_mut(self.tab) else {
            return false;
        };
        let categories = &mut config.categories;
        let Some(index) = categories.iter().position(|category| category.name == name) else {
            return false;
        };
        let other = if up {
            index.checked_sub(1)
        } else {
            Some(index + 1).filter(|&other| other < categories.len())
        };
        let Some(other) = other else {
            return false;
        };
        categories.swap(index, other);
        true
    }

    /// Collapses or expands a section of the selected tab; returns whether it exists.
    pub fn toggle_section(&mut self, group: &Group) -> bool {
        let Some(config) = self.config.tabs.get_mut(self.tab) else {
            return false;
        };
        let collapsed = match group {
            Group::Category(name) => {
                let category = config.categories.iter_mut().find(|c| c.name == *name);
                let Some(category) = category else {
                    return false;
                };
                &mut category.collapsed
            }
            Group::Uncategorized => &mut config.uncategorized_collapsed,
        };
        *collapsed = !*collapsed;
        true
    }
}

fn search_section(title: String, clips: Vec<ClipId>) -> Section {
    Section {
        header: Some(SectionHeader {
            title,
            group: None,
            collapsed: false,
        }),
        clips,
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::config::{ClipConfig, Config};

    struct Fixture {
        _dirs: [tempfile::TempDir; 2],
        state: AppState,
    }

    /// `Memes` (Airhorn in "Reactions", Bruh, Cat in a category the tab doesn't have; categories
    /// "Reactions" and "Music") and `SFX` (Applause, Horn; no categories).
    fn fixture() -> Fixture {
        let memes = tempfile::tempdir().expect("temp dir");
        let sfx = tempfile::tempdir().expect("temp dir");
        for (dir, name) in [
            (&memes, "Airhorn.wav"),
            (&memes, "Bruh.wav"),
            (&memes, "Cat.wav"),
            (&sfx, "Applause.wav"),
            (&sfx, "Horn.wav"),
        ] {
            fs::write(dir.path().join(name), b"").expect("write");
        }
        let mut memes_tab = TabConfig::for_folder(memes.path().to_owned());
        memes_tab.categories = ["Reactions", "Music"].map(CategoryConfig::new).to_vec();
        for (file, category) in [("Airhorn.wav", "Reactions"), ("Cat.wav", "Gone")] {
            let config = SoundConfig {
                category: Some(category.to_owned()),
                ..SoundConfig::default()
            };
            memes_tab.sounds.insert(file.to_owned(), config);
        }
        let config = Config {
            tabs: vec![memes_tab, TabConfig::for_folder(sfx.path().to_owned())],
            ..Config::default()
        };
        Fixture {
            state: AppState::new(config),
            _dirs: [memes, sfx],
        }
    }

    impl Fixture {
        fn clip(&self, name: &str) -> ClipId {
            let clip = (self.state.library.sounds())
                .find(|sound| sound.path.file_stem().is_some_and(|stem| stem == name));
            ClipId::file(&clip.expect("listed").path)
        }

        /// The sections as `title: names`, `-` for collapsed ones.
        fn sections(&self, sections: Vec<Section>) -> Vec<String> {
            (sections.into_iter())
                .map(|section| {
                    let names: Vec<String> = (section.clips.iter())
                        .map(|clip| self.state.display_name(clip))
                        .collect();
                    let header = section.header.map_or_else(String::new, |header| {
                        let mark = if header.collapsed { "-" } else { "" };
                        format!("{mark}{}: ", header.title)
                    });
                    format!("{header}{}", names.join(" "))
                })
                .collect()
        }

        fn shown(&self) -> Vec<String> {
            self.sections(self.state.sections())
        }
    }

    #[test]
    fn sections_follow_the_categories_and_unknown_ones_are_uncategorized() {
        let mut f = fixture();
        assert_eq!(
            f.shown(),
            ["Reactions: Airhorn", "Music: ", "Uncategorized: Bruh Cat"]
        );
        f.state.select_tab(1);
        assert_eq!(f.shown(), ["Applause Horn"], "no categories, no headers");
    }

    #[test]
    fn uncategorized_shows_only_with_clips_in_it() {
        let mut f = fixture();
        for name in ["Bruh", "Cat"] {
            let clip = f.clip(name);
            assert!(f.state.set_category(&clip, Some("Music")));
        }
        assert_eq!(f.shown(), ["Reactions: Airhorn", "Music: Bruh Cat"]);
    }

    #[test]
    fn clips_only_go_into_categories_of_their_tab() {
        let mut f = fixture();
        let bruh = f.clip("Bruh");
        assert!(!f.state.set_category(&bruh, Some("Nope")));
        assert!(!f.state.set_category(&bruh, None), "already uncategorized");
        assert!(f.state.set_category(&bruh, Some("Reactions")));
        assert!(!f.state.set_category(&bruh, Some("Reactions")));
        let horn = f.clip("Horn");
        assert!(!f.state.set_category(&horn, Some("Reactions")), "other tab");
        assert_eq!(f.state.group_of(&horn), Group::Uncategorized);
        assert_eq!(f.state.tab_of(Some(&horn)), 1);
        assert_eq!(f.state.tab_of(None), 0);
    }

    #[test]
    fn search_results_are_grouped_by_tab_and_category() {
        let mut f = fixture();
        f.state.search = "r".to_owned();
        assert_eq!(
            f.sections(f.state.search_sections()),
            [
                format!(
                    "{} · Reactions: Airhorn",
                    f.state.config.tabs[0].display_name()
                ),
                format!(
                    "{} · Uncategorized: Bruh",
                    f.state.config.tabs[0].display_name()
                ),
                format!("{}: Horn", f.state.config.tabs[1].display_name()),
            ]
        );
        assert!((f.state.search_sections().iter()).all(|section| {
            section
                .header
                .as_ref()
                .is_some_and(|header| header.group.is_none())
        }));
    }

    #[test]
    fn categories_are_renamed_with_their_clips_and_deleted_into_uncategorized() {
        let mut f = fixture();
        let airhorn = f.clip("Airhorn");
        f.state
            .sound_config_mut(&airhorn)
            .expect("in a tab")
            .clips
            .push(ClipConfig {
                id: 1,
                config: SoundConfig {
                    name: Some("Intro".to_owned()),
                    category: Some("Reactions".to_owned()),
                    ..SoundConfig::default()
                },
            });
        assert!(!f.state.rename_category(0, "Reactions", "Music"), "taken");
        assert!(!f.state.rename_category(0, "Nope", "Other"));
        assert!(f.state.rename_category(0, "Reactions", " Memes "));
        assert_eq!(
            f.shown(),
            ["Memes: Airhorn Intro", "Music: ", "Uncategorized: Bruh Cat"]
        );

        assert!(f.state.delete_category("Memes"));
        assert!(!f.state.delete_category("Memes"));
        assert_eq!(
            f.shown(),
            ["Music: ", "Uncategorized: Airhorn Intro Bruh Cat"]
        );
        assert_eq!(
            f.state.sound_config(&airhorn).and_then(|c| c.category),
            None
        );
    }

    #[test]
    fn categories_are_added_moved_and_collapsed() {
        let mut f = fixture();
        assert!(!f.state.add_category(0, "Music"));
        assert!(!f.state.add_category(0, " "));
        assert!(f.state.add_category(0, " Intros "));
        assert!(f.state.move_category("Intros", true));
        assert!(!f.state.move_category("Reactions", true), "already first");
        assert!(!f.state.move_category("Music", false), "already last");
        assert!(
            f.state
                .toggle_section(&Group::Category("Reactions".to_owned()))
        );
        assert!(f.state.toggle_section(&Group::Uncategorized));
        assert!(!f.state.toggle_section(&Group::Category("Nope".to_owned())));
        assert_eq!(
            f.shown(),
            [
                "-Reactions: Airhorn",
                "Intros: ",
                "Music: ",
                "-Uncategorized: Bruh Cat"
            ]
        );
    }

    #[test]
    fn the_pane_lists_the_groups_and_remembers_the_selection_per_tab() {
        let mut f = fixture();
        let entries: Vec<(String, usize)> = (f.state.pane_entries().into_iter())
            .map(|entry| (entry.title, entry.count))
            .collect();
        assert_eq!(
            entries,
            [
                ("All".to_owned(), 3),
                ("Reactions".to_owned(), 1),
                ("Music".to_owned(), 0),
                ("Uncategorized".to_owned(), 2),
            ]
        );
        let reactions = Pane::Group(Group::Category("Reactions".to_owned()));
        f.state.select_pane(reactions.clone());
        assert_eq!(f.state.pane_clips(), [f.clip("Airhorn")]);

        f.state.select_tab(1);
        assert_eq!(f.state.pane(), Pane::All);
        assert_eq!(f.state.pane_entries().len(), 1, "only All");
        assert_eq!(f.state.pane_clips().len(), 2);
        f.state.select_tab(0);
        assert_eq!(f.state.pane(), reactions);

        f.state.delete_category("Reactions");
        assert_eq!(f.state.pane(), Pane::All, "gone");
        assert_eq!(f.state.pane_clips().len(), 3);
    }

    #[test]
    fn duplicates_stay_in_the_category() {
        let mut f = fixture();
        let airhorn = f.clip("Airhorn");
        let copy = f.state.duplicate_clip(&airhorn).expect("duplicated");
        assert_eq!(
            f.state.group_of(&copy),
            Group::Category("Reactions".to_owned())
        );
    }
}
