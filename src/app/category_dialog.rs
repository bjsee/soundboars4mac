//! The "New category" / "Rename category" dialog's state: the edited name of a category of one
//! tab. A new category can take a clip along (the tile menu's "New category…").

use crate::config::CategoryConfig;

use super::categories::name_problem;
use super::clips::ClipId;

#[derive(Debug, Clone, PartialEq)]
pub struct CategoryDialog {
    /// The tab the category is (or will be) in.
    pub tab: usize,
    /// The category's name before renaming; `None` for a new category.
    pub renaming: Option<String>,
    pub name: String,
    /// The name field should take the keyboard focus (it just opened).
    pub focus: bool,
    /// Goes into the new category once it's added.
    pub assign: Option<ClipId>,
}

/// Something the user did in the dialog.
#[derive(Debug, Clone, PartialEq)]
pub enum CategoryDialogAction {
    Name(String),
    /// The name field got the keyboard focus.
    Focused,
    Save,
    /// Cancel: close without saving.
    Close,
}

impl CategoryDialog {
    /// A new category in `tab`, which `assign` goes into.
    pub fn create(tab: usize, assign: Option<ClipId>) -> Self {
        Self {
            tab,
            renaming: None,
            name: String::new(),
            focus: true,
            assign,
        }
    }

    /// Renames the category `name` of `tab`.
    pub fn rename(tab: usize, name: String) -> Self {
        Self {
            tab,
            name: name.clone(),
            renaming: Some(name),
            focus: true,
            assign: None,
        }
    }

    pub fn title(&self) -> &'static str {
        match self.renaming {
            Some(_) => "Rename category",
            None => "New category",
        }
    }

    /// Edits the name; saving and closing are the app's business and ignored here.
    pub fn edit(&mut self, action: CategoryDialogAction) {
        match action {
            CategoryDialogAction::Name(name) => self.name = name,
            CategoryDialogAction::Focused => self.focus = false,
            CategoryDialogAction::Save | CategoryDialogAction::Close => {}
        }
    }

    /// Why the name can't be saved among the tab's `categories`, if it can't.
    pub fn problem(&self, categories: &[CategoryConfig]) -> Option<&'static str> {
        name_problem(categories, &self.name, self.renaming.as_deref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn categories() -> Vec<CategoryConfig> {
        ["Reactions", "Music"].map(CategoryConfig::new).to_vec()
    }

    #[test]
    fn new_names_must_be_set_and_unused() {
        let mut dialog = CategoryDialog::create(0, None);
        assert_eq!(dialog.title(), "New category");
        assert!(dialog.focus);
        assert_eq!(dialog.problem(&categories()), Some("Enter a name."));
        dialog.edit(CategoryDialogAction::Name("Music".to_owned()));
        assert!(dialog.problem(&categories()).is_some(), "taken");
        dialog.edit(CategoryDialogAction::Name(" uncategorized ".to_owned()));
        assert!(dialog.problem(&categories()).is_some(), "reserved");
        dialog.edit(CategoryDialogAction::Name(" Intros ".to_owned()));
        assert_eq!(dialog.problem(&categories()), None);
        dialog.edit(CategoryDialogAction::Focused);
        assert!(!dialog.focus);
    }

    #[test]
    fn renaming_may_keep_the_name() {
        let mut dialog = CategoryDialog::rename(0, "Music".to_owned());
        assert_eq!(dialog.title(), "Rename category");
        assert_eq!(dialog.name, "Music");
        assert_eq!(dialog.problem(&categories()), None);
        dialog.edit(CategoryDialogAction::Name("Reactions".to_owned()));
        assert!(dialog.problem(&categories()).is_some());
    }
}
