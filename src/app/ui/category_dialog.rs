//! The "New category" / "Rename category" window: a name field, Save and Cancel. Enter saves;
//! Esc or closing the window cancels. Save is disabled while the name can't be used, and why is
//! shown.

use eframe::egui;

use super::View;
use super::dialog::{Dialog, close_requested};
use crate::app::{Action, AppState, CategoryDialog, CategoryDialogAction};

pub fn dialog(state: &AppState) -> Option<Dialog> {
    state.category_dialog.as_ref().map(|dialog| Dialog {
        view: View::Category,
        title: dialog.title().to_owned(),
        size: [360.0, 150.0],
        resizable: false,
    })
}

pub fn body(ui: &mut egui::Ui, state: &AppState, actions: &mut Vec<Action>) {
    let Some(dialog) = &state.category_dialog else {
        return;
    };
    let categories = (state.config.tabs.get(dialog.tab)).map_or(&[][..], |tab| &tab.categories);
    let problem = dialog.problem(categories);
    name_field(ui, dialog, actions);
    // Not before anything was typed: a new category starts without a name.
    match problem.filter(|_| !dialog.name.trim().is_empty()) {
        Some(problem) => ui.colored_label(ui.visuals().warn_fg_color, problem),
        None => ui.weak("Drag sounds onto it to add them."),
    };
    ui.separator();
    buttons(ui, problem.is_none(), actions);
    let escape = ui.input(|input| input.key_pressed(egui::Key::Escape));
    if escape || close_requested(ui) {
        actions.push(Action::CategoryDialog(CategoryDialogAction::Close));
    }
}

fn name_field(ui: &mut egui::Ui, dialog: &CategoryDialog, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        let caption = ui.label("Name:");
        let mut name = dialog.name.clone();
        let field = egui::TextEdit::singleline(&mut name)
            .hint_text("e.g. Reactions")
            .desired_width(f32::INFINITY);
        let response = ui.add(field).labelled_by(caption.id);
        if response.changed() {
            actions.push(Action::CategoryDialog(CategoryDialogAction::Name(name)));
        }
        if dialog.focus {
            response.request_focus();
            actions.push(Action::CategoryDialog(CategoryDialogAction::Focused));
        }
        if response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
            actions.push(Action::CategoryDialog(CategoryDialogAction::Save));
        }
    });
}

fn buttons(ui: &mut egui::Ui, can_save: bool, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        if ui
            .add_enabled(can_save, egui::Button::new("Save"))
            .clicked()
        {
            actions.push(Action::CategoryDialog(CategoryDialogAction::Save));
        }
        if ui.button("Cancel").clicked() {
            actions.push(Action::CategoryDialog(CategoryDialogAction::Close));
        }
    });
}
