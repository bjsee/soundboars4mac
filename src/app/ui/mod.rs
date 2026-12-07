//! Drawing: every function here reads [`AppState`] and reports what the user did as [`Action`]s.

mod board;
mod bottom_bar;
mod category_dialog;
mod category_pane;
mod clip_menu;
mod clip_widget;
mod delete;
mod dialog;
mod hotkey_section;
mod level_all;
mod midi_section;
mod record;
mod rename;
mod sections;
mod settings;
mod sound_editor;
mod sound_list;
pub mod style;
mod tile_color;
mod tiles;
mod top_bar;
mod url_import;

use eframe::egui;

pub use dialog::Dialog;

use super::{Action, AppState};
use crate::config::BoardLayout;

/// The app's windows: the main one and the dialogs, each an OS window of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum View {
    Main,
    Settings,
    SoundEditor,
    UrlImport,
    Rename,
    Category,
    Record,
    Delete,
    LevelAll,
}

/// Draws the window `view` (a closed dialog draws nothing).
pub fn draw(ui: &mut egui::Ui, state: &AppState, view: View) -> Vec<Action> {
    let mut actions = Vec::new();
    match view {
        View::Main => main_window(ui, state, &mut actions),
        View::Settings => settings::body(ui, state, &mut actions),
        View::SoundEditor => sound_editor::body(ui, state, &mut actions),
        View::UrlImport => url_import::body(ui, state, &mut actions),
        View::Rename => rename::body(ui, state, &mut actions),
        View::Category => category_dialog::body(ui, state, &mut actions),
        View::Record => record::body(ui, state, &mut actions),
        View::Delete => delete::body(ui, state, &mut actions),
        View::LevelAll => level_all::body(ui, state, &mut actions),
    }
    actions
}

/// The dialogs that are open.
pub fn dialogs(state: &AppState) -> Vec<Dialog> {
    [
        settings::dialog(state),
        sound_editor::dialog(state),
        url_import::dialog(state),
        rename::dialog(state),
        category_dialog::dialog(state),
        record::dialog(state),
        delete::dialog(state),
        level_all::dialog(state),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn main_window(ui: &mut egui::Ui, state: &AppState, actions: &mut Vec<Action>) {
    top_bar::show(ui, state, actions);
    error_bar(ui, state, actions);
    bottom_bar::show(ui, state, actions);
    let two_panes = state.config.settings.board_layout == BoardLayout::TwoPanes;
    if two_panes && !state.is_searching() && state.tab < state.config.tabs.len() {
        egui::Panel::left("categories")
            .resizable(false)
            .exact_size(category_pane::WIDTH)
            .frame(style::pane_frame(ui.style()))
            .show(ui, |ui| category_pane::show(ui, state, actions));
    }
    egui::CentralPanel::default()
        .frame(style::content_frame(ui.style()))
        .show(ui, |ui| board::show(ui, state, actions));
}

fn error_bar(ui: &mut egui::Ui, state: &AppState, actions: &mut Vec<Action>) {
    if state.errors.is_empty() {
        return;
    }
    egui::Panel::top("errors").show(ui, |ui| {
        for (index, error) in state.errors.iter().enumerate() {
            ui.horizontal(|ui| {
                if ui.button("✖").on_hover_text("Dismiss").clicked() {
                    actions.push(Action::DismissError(index));
                }
                ui.colored_label(ui.visuals().error_fg_color, error);
            });
        }
    });
}
