//! A clip's right-click menu, on tiles and list rows alike.

use eframe::egui::{self, Color32, color_picker};

use super::tile_color;
use crate::app::{Action, AppState, ClipId, Group};
use crate::color::TileColor;
use crate::config::LevelState;

pub fn show(ui: &mut egui::Ui, state: &AppState, clip: &ClipId, actions: &mut Vec<Action>) {
    let mut item = |label: &str, action: fn(ClipId) -> Action| {
        if ui.button(label).clicked() {
            actions.push(action(clip.clone()));
            ui.close();
        }
    };
    item("✏ Edit…", Action::EditSound);
    item("Rename…", Action::RenameSound);
    item("Duplicate", Action::DuplicateClip);
    if state.level_state(clip) == LevelState::Legacy {
        item("Use auto level", Action::UseAutoLevel);
    }
    item("🗑 Delete…", Action::DeleteClip);
    ui.separator();
    category_menu(ui, state, clip, actions);
    ui.separator();
    color_menu(ui, state, clip, actions);
    if !state.is_searching() {
        ui.separator();
        let sorted = (state.config.tabs.get(state.tab)).is_none_or(|tab| tab.order.is_empty());
        if ui
            .add_enabled(!sorted, egui::Button::new("Sort by name"))
            .clicked()
        {
            actions.push(Action::SortByName);
            ui.close();
        }
    }
}

/// "Category": the categories of the clip's tab, none, or a new one.
fn category_menu(ui: &mut egui::Ui, state: &AppState, clip: &ClipId, actions: &mut Vec<Action>) {
    ui.menu_button("Category", |ui| {
        let current = state.group_of(clip);
        let groups = (state.clip_categories(clip).iter())
            .map(|category| Group::Category(category.name.clone()))
            .chain([Group::Uncategorized]);
        for group in groups {
            if ui
                .selectable_label(current == group, group.title())
                .clicked()
            {
                actions.push(Action::SetCategory(clip.clone(), group.category()));
                ui.close();
            }
        }
        ui.separator();
        if ui.button("➕ New category…").clicked() {
            actions.push(Action::NewCategory(Some(clip.clone())));
            ui.close();
        }
    });
}

/// The swatches and a custom color picker; applied right away.
fn color_menu(ui: &mut egui::Ui, state: &AppState, clip: &ClipId, actions: &mut Vec<Action>) {
    ui.label("Color");
    let current = state.tile_color(clip);
    if let Some(color) = tile_color::swatches(ui, current) {
        actions.push(Action::SetColor(clip.clone(), color));
        ui.close();
    }
    ui.menu_button("Custom color…", |ui| {
        let [r, g, b] = tile_color::custom_start(current, ui.visuals());
        let mut color = Color32::from_rgb(r, g, b);
        if color_picker::color_picker_color32(ui, &mut color, color_picker::Alpha::Opaque) {
            let custom = TileColor::Custom([color.r(), color.g(), color.b()]);
            actions.push(Action::SetColor(clip.clone(), Some(custom)));
        }
    });
}
