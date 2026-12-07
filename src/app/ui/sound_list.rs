//! Clips as a list: one full-width row each, colored like its tile, with the name on the left and
//! the length, the play count (while shown) and the triggers in columns on the right.

use std::time::Instant;

use eframe::egui::{self, FontId, Pos2, Rect, StrokeKind, Vec2};

use super::clip_widget::{self, Axis, Content, Look, Placement, ROUNDING, Shape};
use crate::app::{Action, AppState, ClipId};

const ROW_HEIGHT: f32 = 30.0;
const ROW_SPACING: f32 = 3.0;
const PADDING: f32 = 10.0;
const NAME_SIZE: f32 = 14.0;
const DETAIL_SIZE: f32 = 12.0;
const LENGTH_WIDTH: f32 = 70.0;
const PLAYS_WIDTH: f32 = 56.0;
const TRIGGERS_WIDTH: f32 = 170.0;
const COLUMN_GAP: f32 = 16.0;

/// The clips as rows, as wide as there is room.
pub fn rows(
    ui: &mut egui::Ui,
    state: &AppState,
    clips: &[ClipId],
    placement: Placement,
    actions: &mut Vec<Action>,
) {
    let now = Instant::now();
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = ROW_SPACING;
        let shape = Shape {
            size: Vec2::new(ui.available_width(), ROW_HEIGHT),
            axis: Axis::Vertical,
            paint,
        };
        for clip in clips {
            clip_widget::show(ui, state, clip, shape, placement, now, actions);
        }
    });
}

fn paint(ui: &egui::Ui, painter: &egui::Painter, rect: Rect, content: &Content, look: &Look) {
    painter.rect(rect, ROUNDING, look.fill, look.stroke, StrokeKind::Inside);
    let inner = rect.shrink2(Vec2::new(PADDING, 0.0));
    let triggers_left = inner.right() - TRIGGERS_WIDTH;
    let plays_right = triggers_left - COLUMN_GAP;
    let length_right = match content.plays {
        Some(_) => plays_right - PLAYS_WIDTH - COLUMN_GAP,
        None => plays_right,
    };
    let name_width = length_right - LENGTH_WIDTH - COLUMN_GAP - inner.left();

    let name_font = FontId::proportional(NAME_SIZE);
    let name = clip_widget::one_line(ui, &content.name, name_font, look.text, name_width);
    painter.galley(
        left_centered(inner.left(), rect, name.size()),
        name,
        look.text,
    );

    let detail = FontId::proportional(DETAIL_SIZE);
    let length = ui
        .painter()
        .layout_no_wrap(content.length.clone(), detail.clone(), look.footer);
    let length_left = length_right - length.size().x;
    painter.galley(
        left_centered(length_left, rect, length.size()),
        length,
        look.footer,
    );

    if let Some(plays) = &content.plays {
        let plays = clip_widget::one_line(ui, plays, detail.clone(), look.footer, PLAYS_WIDTH);
        let plays_left = plays_right - plays.size().x;
        painter.galley(
            left_centered(plays_left, rect, plays.size()),
            plays,
            look.footer,
        );
    }

    let triggers =
        clip_widget::one_line(ui, &content.triggers, detail, look.footer, TRIGGERS_WIDTH);
    painter.galley(
        left_centered(triggers_left, rect, triggers.size()),
        triggers,
        look.footer,
    );

    if let Some(progress) = content.progress {
        clip_widget::progress_bar(painter, rect, progress, look.bar);
    }
}

/// Where text of `size` starts at `left`, vertically centered in `row`.
fn left_centered(left: f32, row: Rect, size: Vec2) -> Pos2 {
    Pos2::new(left, row.center().y - size.y / 2.0)
}
