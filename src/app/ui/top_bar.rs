//! One row with the title, the tabs, the board's view switches, "Add from URL", "Record" and
//! Settings; below it the search, with the board order at its right.

use eframe::egui::{self, FontId, Margin};

use crate::app::{Action, AppState, Setting};
use crate::config::{BoardDisplay, BoardLayout, BoardOrder};

const SEARCH_SIZE: f32 = 16.0;
/// The room the order picker next to the search needs.
const ORDER_PICKER_WIDTH: f32 = 190.0;
const ORDER_COMBO_WIDTH: f32 = 110.0;

pub fn show(ui: &mut egui::Ui, state: &AppState, actions: &mut Vec<Action>) {
    egui::Panel::top("top")
        .frame(super::style::bar_frame(ui.style()))
        .show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.heading("SoundBoars");
                ui.separator();
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("⚙ Settings").clicked() {
                        actions.push(Action::ShowSettings(true));
                    }
                    if ui
                        .button("🎤 Record")
                        .on_hover_text("Record a sound from a microphone or what's playing")
                        .clicked()
                    {
                        actions.push(Action::OpenRecorder);
                    }
                    url_import_button(ui, state, actions);
                    ui.separator();
                    view_switches(ui, state, actions);
                    ui.separator();
                    // The tabs get the room that's left, and scroll sideways when there are many.
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        egui::ScrollArea::horizontal()
                            .scroll_bar_visibility(
                                egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                            )
                            .show(ui, |ui| ui.horizontal(|ui| tabs(ui, state, actions)));
                    });
                });
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                search(ui, state, actions);
                order_picker(ui, state, actions);
            });
            ui.add_space(2.0);
        });
}

/// Disabled, with the reason as tooltip, when yt-dlp or ffmpeg are missing.
fn url_import_button(ui: &mut egui::Ui, state: &AppState, actions: &mut Vec<Action>) {
    let unavailable = state.url_import_unavailable.as_deref();
    let button = ui
        .add_enabled(unavailable.is_none(), egui::Button::new("🔗 Add from URL"))
        .on_hover_text("Download a sound from YouTube or another site")
        .on_disabled_hover_text(unavailable.unwrap_or_default());
    if button.clicked() {
        actions.push(Action::OpenUrlImport);
    }
}

fn tabs(ui: &mut egui::Ui, state: &AppState, actions: &mut Vec<Action>) {
    for (index, tab) in state.config.tabs.iter().enumerate() {
        let selected = index == state.tab && !state.is_searching();
        let response = ui
            .selectable_label(selected, tab.display_name())
            .on_hover_text(tab.path.display().to_string());
        if response.clicked() {
            actions.push(Action::SelectTab(index));
        }
        response.context_menu(|ui| {
            if ui
                .button("Remove tab")
                .on_hover_text("The folder and its files stay")
                .clicked()
            {
                actions.push(Action::RemoveTab(index));
                ui.close();
            }
            let marked = !state.legacy_clips(index).is_empty();
            if ui
                .add_enabled(
                    marked,
                    egui::Button::new("Use auto level for all marked sounds…"),
                )
                .on_hover_text(
                    "Reset the volume of hand-adjusted sounds and level them automatically",
                )
                .clicked()
            {
                actions.push(Action::AskLevelAll(index));
                ui.close();
            }
        });
    }
    if ui
        .button("➕ Folder")
        .on_hover_text("Add a folder as a tab")
        .clicked()
    {
        actions.push(Action::AddFolder);
    }
}

const ORDERS: [(BoardOrder, &str); 3] = [
    (BoardOrder::Manual, "Manual"),
    (BoardOrder::Name, "By name"),
    (BoardOrder::Plays, "Most played"),
];

fn order_picker(ui: &mut egui::Ui, state: &AppState, actions: &mut Vec<Action>) {
    let current = state.config.settings.board_order;
    let label =
        |order| (ORDERS.iter()).find_map(|&(option, label)| (option == order).then_some(label));
    ui.horizontal(|ui| {
        let caption = ui.label("Order:");
        egui::ComboBox::from_id_salt("board order")
            .width(ORDER_COMBO_WIDTH)
            .selected_text(label(current).unwrap_or_default())
            .show_ui(ui, |ui| {
                for (order, text) in ORDERS {
                    if ui.selectable_label(order == current, text).clicked() && order != current {
                        actions.push(Action::ChangeSetting(Setting::BoardOrder(order)));
                    }
                }
            })
            .response
            .labelled_by(caption.id)
            .on_hover_text(
                "The order of the sounds in each category; dragging sorts only in Manual",
            );
    });
}

/// "Sections | Two panes" and "Tiles | List", right to left.
fn view_switches(ui: &mut egui::Ui, state: &AppState, actions: &mut Vec<Action>) {
    let settings = &state.config.settings;
    let mut choice = |ui: &mut egui::Ui, selected: bool, text: &str, hint: &str, setting| {
        if ui
            .selectable_label(selected, text)
            .on_hover_text(hint)
            .clicked()
            && !selected
        {
            actions.push(Action::ChangeSetting(setting));
        }
    };
    let display = settings.board_display;
    let list = BoardDisplay::List;
    let tiles = BoardDisplay::Tiles;
    choice(
        ui,
        display == list,
        "List",
        "One row per sound",
        Setting::BoardDisplay(list),
    );
    choice(
        ui,
        display == tiles,
        "Tiles",
        "Sounds as tiles",
        Setting::BoardDisplay(tiles),
    );
    ui.separator();
    let layout = settings.board_layout;
    let panes = BoardLayout::TwoPanes;
    let sections = BoardLayout::Sections;
    let panes_hint = "Categories on the left, the selected one's sounds on the right";
    choice(
        ui,
        layout == panes,
        "Two panes",
        panes_hint,
        Setting::BoardLayout(panes),
    );
    let sections_hint = "Every category as a collapsible section";
    choice(
        ui,
        layout == sections,
        "Sections",
        sections_hint,
        Setting::BoardLayout(sections),
    );
}

/// As wide as the window, in larger text: finding a sound is the main way in.
fn search(ui: &mut egui::Ui, state: &AppState, actions: &mut Vec<Action>) {
    let mut query = state.search.clone();
    let response = ui.add(
        egui::TextEdit::singleline(&mut query)
            .hint_text("🔍 Search all sounds…")
            .font(FontId::proportional(SEARCH_SIZE))
            .margin(Margin::symmetric(10, 6))
            .desired_width(ui.available_width() - ORDER_PICKER_WIDTH),
    );
    if response.changed() {
        actions.push(Action::Search(query));
    }
}
