//! What the config files hold, and how they make up a [`Config`]:
//!
//! - `config.toml` ([`ConfigFile`]): this device's settings, the target app, and the tabs (their
//!   folders, which sections are collapsed).
//! - `<tab folder>/.soundboars.toml` ([`FolderFile`]): the folder's sounds, their order and the
//!   categories. It lives with the sounds, so syncing the folder between devices syncs them too.
//!
//! A tab's folder data is kept in `config.toml` as well while its folder file can't be written
//! ([`TabFile::unsynced`]), and older versions kept it only there; on loading, the folder file
//! wins and those entries only fill in sounds and categories it doesn't have.

use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::{
    CategoryConfig, ClipKey, Config, DeviceConfig, Injection, SavedTarget, Settings, SoundConfig,
    TabConfig, deserialize_categories, is_false,
};

/// The name of a tab's folder file.
pub const FOLDER_FILE: &str = ".soundboars.toml";

/// `config.toml`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ConfigFile {
    pub injection: Injection,
    pub settings: Settings,
    pub target: Option<SavedTarget>,
    pub tabs: Vec<TabFile>,
    pub device: Option<DeviceConfig>,
}

/// A tab in `config.toml`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TabFile {
    pub path: PathBuf,
    /// The collapsed categories (by name).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub collapsed: Vec<String>,
    #[serde(skip_serializing_if = "is_false")]
    pub uncategorized_collapsed: bool,
    /// The folder data that isn't in the folder file (yet).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub sounds: BTreeMap<String, SoundConfig>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub order: Vec<ClipKey>,
    /// Older versions also saved `collapsed` here.
    #[serde(
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "deserialize_categories"
    )]
    pub categories: Vec<CategoryConfig>,
}

/// `<tab folder>/.soundboars.toml`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FolderFile {
    /// In display order.
    #[serde(
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "deserialize_category_names"
    )]
    pub categories: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub order: Vec<ClipKey>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub sounds: BTreeMap<String, SoundConfig>,
}

impl FolderFile {
    /// The text it's saved as; equal data gives equal text.
    pub fn to_text(&self) -> Result<String, toml::ser::Error> {
        toml::to_string_pretty(self)
    }

    /// The folder data of `tab`.
    pub fn of(tab: &TabConfig) -> Self {
        Self {
            categories: (tab.categories.iter())
                .map(|category| category.name.clone())
                .collect(),
            order: tab.order.clone(),
            sounds: tab.sounds.clone(),
        }
    }

    /// Puts this folder data into `tab`, keeping which of its categories are collapsed.
    pub fn apply_to(self, tab: &mut TabConfig) {
        let collapsed: HashSet<String> = (tab.categories.iter())
            .filter(|category| category.collapsed)
            .map(|category| category.name.clone())
            .collect();
        *tab = self.into_tab(tab.path.clone(), &collapsed, tab.uncategorized_collapsed);
    }

    fn into_tab(
        self,
        path: PathBuf,
        collapsed: &HashSet<String>,
        uncategorized_collapsed: bool,
    ) -> TabConfig {
        let categories = (self.categories.into_iter())
            .map(|name| CategoryConfig {
                collapsed: collapsed.contains(&name),
                name,
            })
            .collect();
        TabConfig {
            path,
            sounds: self.sounds,
            order: self.order,
            categories,
            uncategorized_collapsed,
        }
    }

    /// Adds what `unsynced` has and this doesn't: sounds, categories, and the order if this has
    /// none.
    fn fill_in(&mut self, unsynced: FolderFile) {
        for (key, sound) in unsynced.sounds {
            self.sounds.entry(key).or_insert(sound);
        }
        for name in unsynced.categories {
            if !self.categories.contains(&name) {
                self.categories.push(name);
            }
        }
        if self.order.is_empty() {
            self.order = unsynced.order;
        }
    }
}

impl TabFile {
    /// What `config.toml` keeps of `tab`; its folder data only if it's `unsynced`.
    pub fn of(tab: &TabConfig, unsynced: bool) -> Self {
        let collapsed = (tab.categories.iter())
            .filter(|category| category.collapsed)
            .map(|category| category.name.clone())
            .collect();
        let mut file = Self {
            path: tab.path.clone(),
            collapsed,
            uncategorized_collapsed: tab.uncategorized_collapsed,
            ..Self::default()
        };
        if unsynced {
            file.sounds = tab.sounds.clone();
            file.order = tab.order.clone();
            file.categories = (tab.categories.iter())
                .map(|category| CategoryConfig::new(&category.name))
                .collect();
        }
        file
    }

    /// The tab, with the data of its folder file (if it could be read).
    pub fn into_tab(self, folder: Option<FolderFile>) -> TabConfig {
        let mut collapsed: HashSet<String> = self.collapsed.into_iter().collect();
        collapsed.extend(
            (self.categories.iter())
                .filter(|category| category.collapsed)
                .map(|category| category.name.clone()),
        );
        let unsynced = FolderFile {
            categories: self.categories.into_iter().map(|c| c.name).collect(),
            order: self.order,
            sounds: self.sounds,
        };
        let data = match folder {
            Some(mut folder) => {
                folder.fill_in(unsynced);
                folder
            }
            None => unsynced,
        };
        data.into_tab(self.path, &collapsed, self.uncategorized_collapsed)
    }
}

impl ConfigFile {
    /// What `config.toml` keeps of `config`; `unsynced` says whose folder data isn't in its
    /// folder file.
    pub fn of(config: &Config, unsynced: impl Fn(&TabConfig) -> bool) -> Self {
        Self {
            injection: config.injection,
            settings: config.settings.clone(),
            target: config.target.clone(),
            tabs: (config.tabs.iter())
                .map(|tab| TabFile::of(tab, unsynced(tab)))
                .collect(),
            device: config.device.clone(),
        }
    }
}

/// Category names without blank and repeated ones (with a warning, instead of rejecting the file).
fn deserialize_category_names<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<String>, D::Error> {
    let mut seen = HashSet::new();
    let names = Vec::<String>::deserialize(deserializer)?;
    Ok(names
        .into_iter()
        .filter(|name| {
            let valid = !name.trim().is_empty() && seen.insert(name.clone());
            if !valid {
                tracing::warn!("ignoring the category {name:?}: its name is blank or repeated");
            }
            valid
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sound(volume: f32) -> SoundConfig {
        SoundConfig {
            volume,
            ..SoundConfig::default()
        }
    }

    fn tab() -> TabConfig {
        TabConfig {
            path: "/sounds".into(),
            sounds: BTreeMap::from([(
                "a.wav".to_owned(),
                SoundConfig {
                    auto_gain_db: Some(-4.2),
                    ..sound(0.5)
                },
            )]),
            order: vec![ClipKey::new("a.wav", 0)],
            categories: vec![
                CategoryConfig::new("Music"),
                CategoryConfig {
                    name: "Reactions".to_owned(),
                    collapsed: true,
                },
            ],
            uncategorized_collapsed: true,
        }
    }

    #[test]
    fn a_tab_splits_into_its_folder_file_and_what_stays_on_the_device() {
        let folder = FolderFile::of(&tab());
        let local = TabFile::of(&tab(), false);

        assert_eq!(folder.categories, ["Music", "Reactions"]);
        assert_eq!(folder.sounds, tab().sounds);
        assert_eq!(local.collapsed, ["Reactions"]);
        assert!(local.uncategorized_collapsed);
        assert!(local.sounds.is_empty() && local.order.is_empty() && local.categories.is_empty());
        assert_eq!(local.into_tab(Some(folder)), tab());
    }

    #[test]
    fn unsynced_folder_data_stays_on_the_device() {
        let local = TabFile::of(&tab(), true);

        assert_eq!(local.sounds, tab().sounds);
        assert_eq!(local.into_tab(None), tab());
    }

    #[test]
    fn the_folder_file_wins_and_unsynced_data_fills_in() {
        let mut local = TabFile::of(&tab(), true);
        local.sounds.insert("b.wav".to_owned(), sound(0.75));
        let folder = FolderFile {
            categories: vec!["Memes".to_owned(), "Music".to_owned()],
            order: Vec::new(),
            sounds: BTreeMap::from([("a.wav".to_owned(), sound(0.25))]),
        };

        let tab = local.into_tab(Some(folder));

        assert_eq!(tab.sounds["a.wav"].volume, 0.25, "the folder file wins");
        assert_eq!(tab.sounds["b.wav"].volume, 0.75, "filled in");
        let names: Vec<_> = tab.categories.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["Memes", "Music", "Reactions"]);
        assert_eq!(tab.order, [ClipKey::new("a.wav", 0)], "it had none");
        assert!(tab.categories[2].collapsed);
    }

    #[test]
    fn collapsed_categories_of_older_versions_are_kept() {
        let text = r#"
            path = "/sounds"
            categories = [{ name = "A", collapsed = true }, { name = "B" }]
        "#;
        let local: TabFile = toml::from_str(text).expect("valid");

        let tab = local.into_tab(None);

        assert!(tab.categories[0].collapsed);
        assert!(!tab.categories[1].collapsed);
    }

    #[test]
    fn reloaded_folder_data_keeps_the_collapsed_sections() {
        let mut tab = tab();
        let folder = FolderFile {
            categories: vec!["Reactions".to_owned(), "New".to_owned()],
            ..FolderFile::default()
        };

        folder.apply_to(&mut tab);

        assert!(tab.categories[0].collapsed);
        assert!(!tab.categories[1].collapsed);
        assert!(tab.uncategorized_collapsed);
        assert!(tab.sounds.is_empty());
    }

    #[test]
    fn blank_and_repeated_category_names_are_ignored() {
        let text = r#"categories = ["A", " ", "A", "B"]"#;
        let folder: FolderFile = toml::from_str(text).expect("valid");
        assert_eq!(folder.categories, ["A", "B"]);
    }
}
