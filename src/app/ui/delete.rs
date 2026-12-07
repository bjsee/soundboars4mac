//! The "Delete sound" window: says what deleting the clip does (only the clip, or its file to the
//! trash) and asks. Esc or closing the window cancels.

use eframe::egui;

use super::View;
use super::dialog::{Dialog, close_requested};
use crate::app::{Action, AppState, DeleteAction};

pub fn dialog(state: &AppState) -> Option<Dialog> {
    state.delete.as_ref().map(|_| Dialog {
        view: View::Delete,
        title: "Delete sound".to_owned(),
        size: [420.0, 150.0],
        resizable: false,
    })
}

pub fn body(ui: &mut egui::Ui, state: &AppState, actions: &mut Vec<Action>) {
    let Some(dialog) = &state.delete else {
        return;
    };
    let name = state.display_name(&dialog.clip);
    let file = (dialog.clip.path.file_name())
        .map_or_else(String::new, |file| file.to_string_lossy().into_owned());
    if state.deletes_file(&dialog.clip) {
        ui.label(format!("Delete “{name}”?"));
        ui.weak(format!("Its file “{file}” is moved to the trash."));
    } else {
        ui.label(format!("Remove “{name}” from the board?"));
        ui.weak(format!("The file “{file}” and its other clips stay."));
    }
    ui.separator();
    ui.horizontal(|ui| {
        if ui.button("🗑 Delete").clicked() {
            actions.push(Action::Delete(DeleteAction::Confirm));
        }
        if ui.button("Cancel").clicked() {
            actions.push(Action::Delete(DeleteAction::Close));
        }
    });
    let escape = ui.input(|input| input.key_pressed(egui::Key::Escape));
    if escape || close_requested(ui) {
        actions.push(Action::Delete(DeleteAction::Close));
    }
}
