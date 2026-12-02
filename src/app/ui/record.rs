//! The "Record sound" window: source, file name and tab, then Record/Stop with the time and a level
//! meter. Closing it (Cancel or the window's close button) drops a running recording.

use eframe::egui;

use super::View;
use super::dialog::{Dialog, close_requested};
use crate::app::recording::meter_fraction;
use crate::app::{Action, AppState, RecordAction, RecordDialog, RecordStatus, record_sources};
use crate::record::{MAX_LENGTH, format_length};

pub fn dialog(state: &AppState) -> Option<Dialog> {
    state.record.as_ref().map(|_| Dialog {
        view: View::Record,
        title: "Record sound".to_owned(),
        size: [460.0, 205.0],
        resizable: false,
    })
}

pub fn body(ui: &mut egui::Ui, state: &AppState, actions: &mut Vec<Action>) {
    let Some(dialog) = &state.record else {
        return;
    };
    contents(ui, state, dialog, actions);
    if close_requested(ui) {
        actions.push(Action::Record(RecordAction::Close));
    }
}

fn contents(ui: &mut egui::Ui, state: &AppState, dialog: &RecordDialog, actions: &mut Vec<Action>) {
    if state.config.tabs.is_empty() {
        no_tab(ui, actions);
        return;
    }
    ui.add_enabled_ui(!dialog.is_busy(), |ui| {
        egui::Grid::new("record settings")
            .num_columns(2)
            .spacing([10.0, 8.0])
            .show(ui, |ui| {
                source_picker(ui, state, dialog, actions);
                ui.end_row();
                name_field(ui, dialog, actions);
                ui.end_row();
                tab_picker(ui, state, dialog, actions);
                ui.end_row();
            });
    });
    ui.add_space(6.0);
    status(ui, dialog);
    ui.separator();
    buttons(ui, state, dialog, actions);
}

/// Recordings go into a tab's folder, so there must be one.
fn no_tab(ui: &mut egui::Ui, actions: &mut Vec<Action>) {
    ui.label("Sounds are saved into a tab's folder. Add a folder as a tab first.");
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui.button("➕ Add folder").clicked() {
            actions.push(Action::AddFolder);
        }
        if ui.button("Cancel").clicked() {
            actions.push(Action::Record(RecordAction::Close));
        }
    });
}

fn source_picker(
    ui: &mut egui::Ui,
    state: &AppState,
    dialog: &RecordDialog,
    actions: &mut Vec<Action>,
) {
    let caption = ui.label("Record:");
    egui::ComboBox::from_id_salt("record source")
        .selected_text(dialog.source.label())
        .width(300.0)
        .show_ui(ui, |ui| {
            for source in record_sources(&state.input_devices) {
                let selected = source == dialog.source;
                if ui.selectable_label(selected, source.label()).clicked() {
                    actions.push(Action::Record(RecordAction::Source(source)));
                }
            }
        })
        .response
        .labelled_by(caption.id);
}

fn name_field(ui: &mut egui::Ui, dialog: &RecordDialog, actions: &mut Vec<Action>) {
    let caption = ui.label("Name:");
    let mut name = dialog.name.clone();
    let field = egui::TextEdit::singleline(&mut name)
        .hint_text("Recording")
        .desired_width(300.0);
    let response = ui.add(field).labelled_by(caption.id);
    if response.changed() {
        actions.push(Action::Record(RecordAction::Name(name)));
    }
}

fn tab_picker(
    ui: &mut egui::Ui,
    state: &AppState,
    dialog: &RecordDialog,
    actions: &mut Vec<Action>,
) {
    let tabs = &state.config.tabs;
    let selected = (tabs.get(dialog.tab))
        .map(|tab| tab.display_name())
        .unwrap_or_default();
    let caption = ui.label("Save to tab:");
    egui::ComboBox::from_id_salt("record tab")
        .selected_text(selected)
        .width(300.0)
        .show_ui(ui, |ui| {
            for (index, tab) in tabs.iter().enumerate() {
                if ui
                    .selectable_label(index == dialog.tab, tab.display_name())
                    .clicked()
                {
                    actions.push(Action::Record(RecordAction::Tab(index)));
                }
            }
        })
        .response
        .labelled_by(caption.id);
}

/// The time and level while recording, the error, or a hint.
fn status(ui: &mut egui::Ui, dialog: &RecordDialog) {
    match &dialog.status {
        RecordStatus::Idle => {
            let limit = MAX_LENGTH.as_secs() / 60;
            ui.weak(format!(
                "Recordings stop by themselves after {limit} minutes."
            ));
        }
        RecordStatus::Recording { level, length } => {
            ui.horizontal(|ui| {
                let red = ui.visuals().error_fg_color;
                ui.colored_label(red, format!("⏺ {}", format_length(*length)));
                let meter = egui::ProgressBar::new(meter_fraction(*level))
                    .desired_height(10.0)
                    .desired_width(ui.available_width());
                ui.add(meter).on_hover_text("Input level");
            });
        }
        RecordStatus::Saving => {
            ui.weak("Saving…");
        }
        RecordStatus::Failed(error) => {
            ui.colored_label(ui.visuals().error_fg_color, format!("Failed: {error}"));
        }
    }
}

fn buttons(ui: &mut egui::Ui, state: &AppState, dialog: &RecordDialog, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        if dialog.is_busy() {
            let stop = egui::Button::new("⏹ Stop");
            if ui.add_enabled(dialog.is_recording(), stop).clicked() {
                actions.push(Action::Record(RecordAction::Stop));
            }
        } else {
            let label = match dialog.status {
                RecordStatus::Failed(_) => "⟳ Try again",
                _ => "⏺ Record",
            };
            let record = egui::Button::new(label);
            if ui
                .add_enabled(dialog.can_start(&state.config.tabs), record)
                .clicked()
            {
                actions.push(Action::Record(RecordAction::Start));
            }
        }
        if ui.button("Cancel").clicked() {
            actions.push(Action::Record(RecordAction::Close));
        }
    });
}
