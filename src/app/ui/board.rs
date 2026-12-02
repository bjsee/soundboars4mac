//! The board: the selected tab's sounds as tiles or a list ([`BoardDisplay`]), grouped by category
//! in collapsible sections, or only the category selected in the pane on the left
//! ([`BoardLayout`]). While searching, the results of all tabs, grouped by tab and category.

use eframe::egui;

use super::clip_widget::Placement;
use super::{sections, sound_list, tiles};
use crate::app::categories::Section;
use crate::app::{Action, AppState, ClipId, Pane};
use crate::config::{BoardDisplay, BoardLayout};

pub fn show(ui: &mut egui::Ui, state: &AppState, actions: &mut Vec<Action>) {
    if state.is_searching() {
        return search_results(ui, state, actions);
    }
    match state.config.settings.board_layout {
        BoardLayout::Sections => sectioned(ui, state, actions),
        BoardLayout::TwoPanes => pane_selection(ui, state, actions),
    }
}

fn search_results(ui: &mut egui::Ui, state: &AppState, actions: &mut Vec<Action>) {
    let sections = state.search_sections();
    if sections.is_empty() {
        return centered_message(ui, "No sounds match the search.");
    }
    // They span tabs, so they can't be reordered.
    let placement = Placement {
        reorderable: false,
        joins_groups: false,
    };
    scrolled(ui, |ui| {
        for section in &sections {
            section_view(ui, state, section, placement, actions);
        }
    });
}

/// The sections of the selected tab, and "➕ Category" below them.
fn sectioned(ui: &mut egui::Ui, state: &AppState, actions: &mut Vec<Action>) {
    let sections = state.sections();
    let empty = sections.iter().all(|section| section.clips.is_empty());
    if empty && state.categories().is_empty() {
        return centered_message(ui, &empty_tab_message(state));
    }
    let placement = Placement {
        reorderable: true,
        joins_groups: true,
    };
    scrolled(ui, |ui| {
        for section in &sections {
            section_view(ui, state, section, placement, actions);
        }
        ui.add_space(4.0);
        if ui
            .button("➕ Category")
            .on_hover_text("Add a category to this tab")
            .clicked()
        {
            actions.push(Action::NewCategory(None));
        }
    });
}

/// What the pane on the left selects.
fn pane_selection(ui: &mut egui::Ui, state: &AppState, actions: &mut Vec<Action>) {
    let clips = state.pane_clips();
    if clips.is_empty() {
        let message = match state.pane() {
            Pane::All => empty_tab_message(state),
            Pane::Group(_) => "No sounds in this category. Drag sounds onto it on the left or \
                               use a sound's “Category” menu."
                .to_owned(),
        };
        return centered_message(ui, &message);
    }
    let placement = Placement {
        reorderable: true,
        joins_groups: false,
    };
    scrolled(ui, |ui| clip_views(ui, state, &clips, placement, actions));
}

fn section_view(
    ui: &mut egui::Ui,
    state: &AppState,
    section: &Section,
    placement: Placement,
    actions: &mut Vec<Action>,
) {
    if let Some(header) = &section.header {
        sections::header(ui, state, header, section.clips.len(), actions);
        if header.collapsed {
            return;
        }
    }
    if section.clips.is_empty() {
        ui.weak("No sounds yet: drag sounds onto the header or use a sound's “Category” menu.");
    } else {
        clip_views(ui, state, &section.clips, placement, actions);
    }
    ui.add_space(6.0);
}

fn clip_views(
    ui: &mut egui::Ui,
    state: &AppState,
    clips: &[ClipId],
    placement: Placement,
    actions: &mut Vec<Action>,
) {
    match state.config.settings.board_display {
        BoardDisplay::Tiles => tiles::grid(ui, state, clips, placement, actions),
        BoardDisplay::List => sound_list::rows(ui, state, clips, placement, actions),
    }
}

fn scrolled(ui: &mut egui::Ui, contents: impl FnOnce(&mut egui::Ui)) {
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, contents);
}

fn centered_message(ui: &mut egui::Ui, message: &str) {
    ui.centered_and_justified(|ui| ui.weak(message));
}

fn empty_tab_message(state: &AppState) -> String {
    match state.library.folders().get(state.tab) {
        None => {
            "Add a folder with “➕ Folder”; its audio files become the sounds of a tab.".to_owned()
        }
        Some(folder) => folder.error.clone().unwrap_or_else(|| {
            "No sounds. Drop audio files into this folder or use “Add from URL”.".to_owned()
        }),
    }
}
