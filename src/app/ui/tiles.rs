//! Clips as tiles: all the same size, in as many columns as fit, painted by hand (the name
//! centered and as large as fits, a small footer with the length and triggers).

use std::sync::Arc;
use std::time::Instant;

use eframe::egui::{
    self, Align, Color32, FontId, Galley, Pos2, Rect, StrokeKind, Vec2, text::LayoutJob,
};

use super::clip_widget::{self, Axis, Content, Look, Placement, ROUNDING, Shape};
use crate::app::{Action, AppState, ClipId};

const TILE: Vec2 = Vec2::new(180.0, 90.0);
const SPACING: f32 = 8.0;
const PADDING: f32 = 8.0;
/// The name's font sizes, largest first; the first one the name fits in is used.
const NAME_SIZES: [f32; 4] = [20.0, 17.0, 14.0, 12.0];
const MAX_NAME_ROWS: usize = 3;
const FOOTER_SIZE: f32 = 11.0;
const FOOTER_HEIGHT: f32 = 14.0;
/// Room for the progress bar below the footer.
const BAR_ROOM: f32 = 3.0;

const SHAPE: Shape = Shape {
    size: TILE,
    axis: Axis::Horizontal,
    paint,
};

/// The clips as rows of tiles.
pub fn grid(
    ui: &mut egui::Ui,
    state: &AppState,
    clips: &[ClipId],
    placement: Placement,
    actions: &mut Vec<Action>,
) {
    let now = Instant::now();
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(SPACING);
        for row in clips.chunks(columns(ui.available_width())) {
            ui.horizontal(|ui| {
                for clip in row {
                    clip_widget::show(ui, state, clip, SHAPE, placement, now, actions);
                }
            });
        }
    });
}

/// How many tiles fit next to each other; at least one.
fn columns(width: f32) -> usize {
    ((width + SPACING) / (TILE.x + SPACING)).floor().max(1.0) as usize
}

fn paint(ui: &egui::Ui, painter: &egui::Painter, rect: Rect, content: &Content, look: &Look) {
    painter.rect(rect, ROUNDING, look.fill, look.stroke, StrokeKind::Inside);
    let inner = rect.shrink2(Vec2::new(PADDING, 6.0));
    let footer_top = inner.bottom() - BAR_ROOM - FOOTER_HEIGHT;
    let name_area = Rect::from_min_max(inner.min, Pos2::new(inner.right(), footer_top - 2.0));
    let name = name_galley(ui, &content.name, name_area, look.text);
    painter.galley(centered(name_area, &name), name, look.text);
    let footer = Rect::from_x_y_ranges(inner.x_range(), footer_top..=footer_top + FOOTER_HEIGHT);
    paint_footer(ui, painter, footer, content, look.footer);
    if let Some(progress) = content.progress {
        clip_widget::progress_bar(painter, rect, progress, look.bar);
    }
}

/// The name in the largest size it fits in without breaking words, up to [`MAX_NAME_ROWS`] rows;
/// cut off with "…" at the smallest size.
fn name_galley(ui: &egui::Ui, name: &str, area: Rect, color: Color32) -> Arc<Galley> {
    let layout = |size: f32| {
        let font = FontId::proportional(size);
        let mut job = LayoutJob::simple(name.to_owned(), font, color, area.width());
        job.wrap.max_rows = MAX_NAME_ROWS;
        job.wrap.overflow_character = Some('…');
        job.halign = Align::Center;
        ui.painter().layout_job(job)
    };
    let fits = |size: f32| {
        let galley = layout(size);
        let words_fit = (name.split_whitespace()).all(|word| {
            ui.painter()
                .layout_no_wrap(word.to_owned(), FontId::proportional(size), color)
                .size()
                .x
                <= area.width()
        });
        !galley.elided && galley.size().y <= area.height() && words_fit
    };
    let smallest = NAME_SIZES[NAME_SIZES.len() - 1];
    let size = NAME_SIZES
        .into_iter()
        .find(|&size| fits(size))
        .unwrap_or(smallest);
    layout(size)
}

/// Where to paint `galley` so it's centered in `area`.
fn centered(area: Rect, galley: &Galley) -> Pos2 {
    area.center() - galley.rect.center().to_vec2()
}

/// The length on the left, the play count and triggers on the right, cut off with "…" so they
/// never overlap.
fn paint_footer(
    ui: &egui::Ui,
    painter: &egui::Painter,
    area: Rect,
    content: &Content,
    color: Color32,
) {
    let font = FontId::proportional(FOOTER_SIZE);
    let length = ui
        .painter()
        .layout_no_wrap(content.length.clone(), font.clone(), color);
    let length_width = length.size().x;
    painter.galley(Pos2::new(area.left(), area.top()), length, color);
    let plays = content.plays.as_deref().unwrap_or_default();
    let parts: Vec<&str> = [plays, content.triggers.as_str()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect();
    if parts.is_empty() {
        return;
    }
    let width = area.width() - length_width - 8.0;
    let triggers = clip_widget::one_line(ui, &parts.join(" · "), font, color, width);
    let pos = Pos2::new(area.right() - triggers.size().x, area.top());
    painter.galley(pos, triggers, color);
}
