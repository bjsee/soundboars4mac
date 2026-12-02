//! Section headers: a category's (or a group of search results') title and count. A category's
//! header collapses its section on click, takes clips dropped onto it, and has the category menu
//! (on right-click and its "…" button).

use eframe::egui::{
    self, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke, Vec2, WidgetInfo, accesskit::Role,
};

use crate::app::categories::SectionHeader;
use crate::app::{Action, AppState, ClipId, Group};

const HEIGHT: f32 = 28.0;
const TITLE_SIZE: f32 = 14.5;
const COUNT_SIZE: f32 = 12.0;
const ICON_WIDTH: f32 = 20.0;
/// The "…" button's room at the header's right end; a bit less high than the header so the
/// separator below stays visible.
const MENU_BUTTON: Vec2 = Vec2::new(34.0, 24.0);

pub fn header(
    ui: &mut egui::Ui,
    state: &AppState,
    header: &SectionHeader,
    count: usize,
    actions: &mut Vec<Action>,
) {
    let category = match &header.group {
        Some(Group::Category(name)) => Some(name.as_str()),
        _ => None,
    };
    let size = Vec2::new(ui.available_width(), HEIGHT);
    let sense = if header.group.is_some() {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    let role = if header.group.is_some() {
        Role::Button
    } else {
        Role::Label
    };
    response.widget_info(|| WidgetInfo::labeled(role, true, &header.title));
    paint(ui, rect, header, count, &response);
    if let Some(group) = &header.group {
        drop_target(ui, &response, group, actions);
        if response.clicked() {
            actions.push(Action::ToggleSection(group.clone()));
        }
    }
    let Some(name) = category else {
        return;
    };
    response
        .on_hover_text("Click to collapse or expand")
        .context_menu(|ui| category_menu(ui, state, name, actions));
    // Inside the header's right end, on top of it (added later, so it gets the clicks there).
    let menu = Rect::from_min_max(
        Pos2::new(rect.right() - MENU_BUTTON.x, rect.top()),
        Pos2::new(rect.right(), rect.top() + MENU_BUTTON.y),
    );
    ui.scope_builder(egui::UiBuilder::new().max_rect(menu), |ui| {
        ui.spacing_mut().button_padding.y = 1.0;
        ui.menu_button("…", |ui| category_menu(ui, state, name, actions))
            .response
            .on_hover_text(format!("Category “{name}”"));
    });
}

fn paint(
    ui: &egui::Ui,
    rect: Rect,
    header: &SectionHeader,
    count: usize,
    response: &egui::Response,
) {
    let visuals = ui.visuals();
    let painter = ui.painter();
    if response.hovered() && header.group.is_some() {
        painter.rect_filled(
            rect,
            3.0,
            visuals.widgets.hovered.weak_bg_fill.gamma_multiply(0.5),
        );
    }
    let separator = visuals.widgets.noninteractive.bg_stroke;
    painter.hline(rect.x_range(), rect.bottom(), separator);
    let mut left = rect.left() + 4.0;
    if header.group.is_some() {
        let icon = Rect::from_center_size(
            Pos2::new(left + ICON_WIDTH / 2.0 - 2.0, rect.center().y),
            Vec2::splat(9.0),
        );
        triangle(painter, icon, !header.collapsed, visuals.text_color());
        left += ICON_WIDTH;
    }
    let title_color = visuals.strong_text_color();
    let title = painter.layout_no_wrap(
        header.title.clone(),
        FontId::proportional(TITLE_SIZE),
        title_color,
    );
    let title_pos = Pos2::new(left, rect.center().y - title.size().y / 2.0);
    let title_right = title_pos.x + title.size().x;
    painter.galley(title_pos, title, title_color);
    let weak = visuals.weak_text_color();
    let count = painter.layout_no_wrap(count.to_string(), FontId::proportional(COUNT_SIZE), weak);
    let count_pos = Pos2::new(title_right + 8.0, rect.center().y - count.size().y / 2.0);
    painter.galley(count_pos, count, weak);
}

/// Pointing down when `open`, else right.
fn triangle(painter: &egui::Painter, rect: Rect, open: bool, color: Color32) {
    let points = if open {
        vec![rect.left_top(), rect.right_top(), rect.center_bottom()]
    } else {
        vec![rect.left_top(), rect.right_center(), rect.left_bottom()]
    };
    painter.add(Shape::convex_polygon(points, color, Stroke::NONE));
}

/// A clip dropped onto the header (or a category in the pane) goes into its group.
pub fn drop_target(
    ui: &egui::Ui,
    response: &egui::Response,
    group: &Group,
    actions: &mut Vec<Action>,
) {
    if response.dnd_hover_payload::<ClipId>().is_some() {
        let stroke = Stroke::new(2.0, ui.visuals().selection.stroke.color);
        (ui.painter()).rect_stroke(response.rect, 3.0, stroke, egui::StrokeKind::Inside);
    }
    if let Some(clip) = response.dnd_release_payload::<ClipId>() {
        actions.push(Action::SetCategory((*clip).clone(), group.category()));
    }
}

/// Rename, move or delete a category of the selected tab.
pub fn category_menu(ui: &mut egui::Ui, state: &AppState, name: &str, actions: &mut Vec<Action>) {
    let categories = state.categories();
    let index = categories.iter().position(|category| category.name == name);
    let first = index == Some(0);
    let last = index.is_some_and(|index| index + 1 == categories.len());
    let mut item = |ui: &mut egui::Ui, label: &str, enabled: bool, action: Action| {
        if ui.add_enabled(enabled, egui::Button::new(label)).clicked() {
            actions.push(action);
            ui.close();
        }
    };
    item(ui, "Rename…", true, Action::RenameCategory(name.to_owned()));
    let moved = |up| Action::MoveCategory {
        name: name.to_owned(),
        up,
    };
    item(ui, "Move up", !first, moved(true));
    item(ui, "Move down", !last, moved(false));
    ui.separator();
    item(
        ui,
        "Delete category",
        true,
        Action::DeleteCategory(name.to_owned()),
    )
}
