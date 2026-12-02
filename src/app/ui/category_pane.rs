//! The two-pane layout's left pane: "All", the selected tab's categories and "Uncategorized", each
//! with its number of sounds. Clicking one shows its sounds on the right; clips dropped onto a
//! category go into it; right-clicking a category opens the category menu.

use eframe::egui::{self, FontId, Pos2, Rect, Sense, Vec2, WidgetInfo, accesskit::Role};

use super::sections;
use crate::app::categories::PaneEntry;
use crate::app::{Action, AppState, Group, Pane};

const ROW_HEIGHT: f32 = 28.0;
const PADDING: f32 = 8.0;
pub const WIDTH: f32 = 200.0;

pub fn show(ui: &mut egui::Ui, state: &AppState, actions: &mut Vec<Action>) {
    let selected = state.pane();
    ui.spacing_mut().item_spacing.y = 2.0;
    for entry in state.pane_entries() {
        row(ui, state, &entry, entry.pane == selected, actions);
    }
    ui.add_space(8.0);
    if ui
        .button("➕ Category")
        .on_hover_text("Add a category to this tab")
        .clicked()
    {
        actions.push(Action::NewCategory(None));
    }
}

fn row(
    ui: &mut egui::Ui,
    state: &AppState,
    entry: &PaneEntry,
    selected: bool,
    actions: &mut Vec<Action>,
) {
    let size = Vec2::new(ui.available_width(), ROW_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, &entry.title));
    paint(ui, rect, entry, selected, &response);
    if response.clicked() {
        actions.push(Action::SelectPane(entry.pane.clone()));
    }
    if let Pane::Group(group) = &entry.pane {
        sections::drop_target(ui, &response, group, actions);
        if let Group::Category(name) = group {
            response.context_menu(|ui| sections::category_menu(ui, state, name, actions));
        }
    }
}

fn paint(ui: &egui::Ui, rect: Rect, entry: &PaneEntry, selected: bool, response: &egui::Response) {
    let visuals = ui.visuals();
    let painter = ui.painter();
    let (fill, text) = if selected {
        (
            Some(visuals.selection.bg_fill),
            visuals.selection.stroke.color,
        )
    } else {
        let widget = visuals.widgets.style(response);
        let fill = response.hovered().then_some(widget.weak_bg_fill);
        (fill, widget.text_color())
    };
    if let Some(fill) = fill {
        painter.rect_filled(rect, 3.0, fill);
    }
    let font = FontId::proportional(14.0);
    let title = painter.layout_no_wrap(entry.title.clone(), font, text);
    let y = rect.center().y - title.size().y / 2.0;
    painter.galley(Pos2::new(rect.left() + PADDING, y), title, text);
    let count_color = text.gamma_multiply(0.7);
    let count = painter.layout_no_wrap(
        entry.count.to_string(),
        FontId::proportional(12.0),
        count_color,
    );
    let pos = Pos2::new(
        rect.right() - PADDING - count.size().x,
        rect.center().y - count.size().y / 2.0,
    );
    painter.galley(pos, count, count_color);
}
