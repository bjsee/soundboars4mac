//! The "Use auto level" window: asks before resetting the volume of every hand-adjusted sound of
//! a tab. Esc or closing the window cancels.

use eframe::egui;

use super::View;
use super::dialog::{Dialog, close_requested};
use crate::app::{Action, AppState, LevelAllAction};

pub fn dialog(state: &AppState) -> Option<Dialog> {
    state.level_all.as_ref().map(|_| Dialog {
        view: View::LevelAll,
        title: "Use auto level".to_owned(),
        size: [420.0, 150.0],
        resizable: false,
    })
}

pub fn body(ui: &mut egui::Ui, state: &AppState, actions: &mut Vec<Action>) {
    let Some(dialog) = &state.level_all else {
        return;
    };
    let count = state.legacy_clips(dialog.tab).len();
    let sounds = if count == 1 {
        "1 sound".to_owned()
    } else {
        format!("{count} sounds")
    };
    let tab =
        (state.config.tabs.get(dialog.tab)).map_or_else(String::new, |tab| tab.display_name());
    ui.label(format!("Use auto level for {sounds} in “{tab}”?"));
    ui.weak("Their volume is reset to 100 % and they are leveled automatically.");
    ui.separator();
    ui.horizontal(|ui| {
        if ui.button("Use auto level").clicked() {
            actions.push(Action::LevelAll(LevelAllAction::Confirm));
        }
        if ui.button("Cancel").clicked() {
            actions.push(Action::LevelAll(LevelAllAction::Close));
        }
    });
    let escape = ui.input(|input| input.key_pressed(egui::Key::Escape));
    if escape || close_requested(ui) {
        actions.push(Action::LevelAll(LevelAllAction::Close));
    }
}
