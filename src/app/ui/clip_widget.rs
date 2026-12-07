//! What tiles and list rows share: the clip's look (its color, hovered, playing), clicking to play,
//! the right-click menu, and dragging onto other clips to reorder them. Tiles and rows only differ
//! in their size and how they paint.

use std::sync::Arc;
use std::time::Instant;

use eframe::egui::{
    self, Color32, CursorIcon, FontId, Galley, Id, LayerId, Order, Pos2, Rect, Sense, Stroke, Vec2,
    WidgetInfo, accesskit::Role, text::LayoutJob,
};

use super::{clip_menu, tile_color};
use crate::app::{Action, AppState, ClipId};
use crate::color::TileColor;
use crate::config::{BoardOrder, LevelState};

pub const ROUNDING: f32 = 6.0;
/// The progress bar's height and its distance from the clip's edges.
const BAR_HEIGHT: f32 = 3.0;
const BAR_INSET: f32 = 3.0;

/// What a tile or row shows.
pub struct Content {
    pub name: String,
    pub length: String,
    /// The play count while play counts are shown (empty if never played), else `None`.
    pub plays: Option<String>,
    pub triggers: String,
    pub progress: Option<f32>,
}

/// Paints a clip's content into a rect.
pub type Paint = fn(&egui::Ui, &egui::Painter, Rect, &Content, &Look);

/// How the clips are lined up, which decides where a dropped clip goes: before or after the one
/// it's dropped on, by the half of it the pointer is over.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    Horizontal,
    Vertical,
}

/// What kind of clip widget it is: its size, how it's lined up and how it paints.
#[derive(Clone, Copy)]
pub struct Shape {
    pub size: Vec2,
    pub axis: Axis,
    pub paint: Paint,
}

/// Where clips are shown.
#[derive(Clone, Copy)]
pub struct Placement {
    /// Clips can be dragged onto each other (not search results, which span tabs).
    pub reorderable: bool,
    /// A clip dropped onto a clip of another category joins it (the sections layout).
    pub joins_groups: bool,
}

/// A clip: plays on click, has the clip menu, and (if `placement` allows) can be dragged onto
/// other clips. Its accessible label is `"<name>\n<subtitle>"`.
pub fn show(
    ui: &mut egui::Ui,
    state: &AppState,
    clip: &ClipId,
    shape: Shape,
    placement: Placement,
    now: Instant,
    actions: &mut Vec<Action>,
) {
    let sense = if placement.reorderable {
        Sense::click_and_drag()
    } else {
        Sense::click()
    };
    ui.add_enabled_ui(state.audio_available, |ui| {
        let (rect, response) = ui.allocate_exact_size(shape.size, sense);
        let name = state.display_name(clip);
        let label = format!("{name}\n{}", state.subtitle(clip));
        let enabled = ui.is_enabled();
        response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, &label));

        let progress = state.progress(clip, now);
        let content = Content {
            name,
            length: state.length_label(clip),
            plays: (state.config.settings.show_play_counts)
                .then(|| state.play_label(clip).unwrap_or_default()),
            triggers: footer_triggers(state, clip),
            progress,
        };
        let look = Look::new(ui, state.tile_color(clip), &response, progress.is_some());
        if ui.is_rect_visible(rect) {
            (shape.paint)(ui, ui.painter(), rect, &content, &look);
        }
        if placement.reorderable {
            let drag = Drag {
                clip,
                shape,
                placement,
            };
            drag.drag_and_drop(ui, state, &response, &content, &look, actions);
        }
        if response.clicked() {
            actions.push(Action::Play(clip.clone()));
        }
        response.context_menu(|ui| clip_menu::show(ui, state, clip, actions));
        let mut hover = format!("{}\n{}", content.name, clip.path.display());
        if let Some(level) = state.level_hover(clip) {
            hover = format!("{hover}\n{level}");
        }
        response.on_hover_text(hover);
    });
}

/// Marks clips whose volume was set by hand before auto leveling.
const NOT_LEVELED_MARKER: &str = "⚠";

/// The triggers for the footer, led by [`NOT_LEVELED_MARKER`] on legacy clips.
fn footer_triggers(state: &AppState, clip: &ClipId) -> String {
    let triggers = state.trigger_label(clip);
    if state.level_state(clip) != LevelState::Legacy {
        return triggers;
    }
    format!("{NOT_LEVELED_MARKER} {triggers}")
        .trim_end()
        .to_owned()
}

/// The colors of a clip in its current state.
#[derive(Clone, Copy)]
pub struct Look {
    pub fill: Color32,
    pub text: Color32,
    /// Length and triggers.
    pub footer: Color32,
    pub stroke: Stroke,
    pub bar: Color32,
}

impl Look {
    /// The clip's color (or the theme's button look), hovered, pressed or playing.
    fn new(
        ui: &egui::Ui,
        color: Option<TileColor>,
        response: &egui::Response,
        playing: bool,
    ) -> Self {
        let visuals = ui.visuals();
        let widget = visuals.widgets.style(response);
        let mut look = match color {
            Some(color) => {
                let fill = tile_color::fill(color, visuals);
                let text = tile_color::text_on(fill);
                let fill = if response.hovered() {
                    fill.lerp_to_gamma(text, 0.1)
                } else {
                    fill
                };
                Self {
                    fill,
                    text,
                    footer: text.gamma_multiply(0.7),
                    stroke: widget.bg_stroke,
                    bar: text,
                }
            }
            None => Self {
                fill: widget.weak_bg_fill,
                text: widget.text_color(),
                footer: visuals.weak_text_color(),
                stroke: widget.bg_stroke,
                bar: visuals.selection.stroke.color,
            },
        };
        if playing {
            look.stroke = Stroke::new(2.0, visuals.selection.stroke.color);
            if color.is_none() {
                look.fill = visuals.selection.bg_fill;
                look.text = visuals.selection.stroke.color;
                look.footer = look.text.gamma_multiply(0.75);
            }
        }
        if !ui.is_enabled() {
            look = look.faded(0.5);
        }
        look
    }

    fn faded(self, factor: f32) -> Self {
        Self {
            fill: self.fill.gamma_multiply(factor),
            text: self.text.gamma_multiply(factor),
            footer: self.footer.gamma_multiply(factor),
            stroke: Stroke::new(self.stroke.width, self.stroke.color.gamma_multiply(factor)),
            bar: self.bar.gamma_multiply(factor),
        }
    }
}

/// One line of `text`, cut off with "…" where it gets wider than `width`.
pub fn one_line(
    ui: &egui::Ui,
    text: &str,
    font: FontId,
    color: Color32,
    width: f32,
) -> Arc<Galley> {
    let mut job = LayoutJob::simple(text.to_owned(), font, color, width.max(0.0));
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    ui.painter().layout_job(job)
}

/// A bar along the bottom of the clip, `progress` of its width.
pub fn progress_bar(painter: &egui::Painter, clip: Rect, progress: f32, color: Color32) {
    let width = (clip.width() - 2.0 * BAR_INSET) * progress.clamp(0.0, 1.0);
    let bar = Rect::from_min_size(
        Pos2::new(
            clip.left() + BAR_INSET,
            clip.bottom() - BAR_INSET - BAR_HEIGHT,
        ),
        Vec2::new(width, BAR_HEIGHT),
    );
    painter.rect_filled(bar, BAR_HEIGHT / 2.0, color);
}

/// Dragging a clip carries it; dropping it onto another clip moves it before or after that one,
/// depending on which half of it the pointer is over.
struct Drag<'a> {
    clip: &'a ClipId,
    shape: Shape,
    placement: Placement,
}

impl Drag<'_> {
    fn drag_and_drop(
        &self,
        ui: &egui::Ui,
        state: &AppState,
        response: &egui::Response,
        content: &Content,
        look: &Look,
        actions: &mut Vec<Action>,
    ) {
        response.dnd_set_drag_payload(self.clip.clone());
        if response.dragged() && egui::DragAndDrop::has_payload_of_type::<ClipId>(ui.ctx()) {
            self.preview(ui, response.rect, content, look);
        }
        let pointer = ui.ctx().input(|input| input.pointer.interact_pos());
        let center = response.rect.center();
        let after = pointer.is_some_and(|pointer| match self.shape.axis {
            Axis::Horizontal => pointer.x > center.x,
            Axis::Vertical => pointer.y > center.y,
        });
        if let Some(dragged) = response.dnd_hover_payload::<ClipId>()
            && *dragged != *self.clip
        {
            self.insertion_marker(ui, response.rect, after);
        }
        if let Some(dragged) = response.dnd_release_payload::<ClipId>()
            && *dragged != *self.clip
        {
            let group = state.group_of(self.clip);
            if self.placement.joins_groups && state.group_of(&dragged) != group {
                actions.push(Action::SetCategory((*dragged).clone(), group.category()));
            }
            if state.config.settings.board_order == BoardOrder::Manual {
                actions.push(Action::MoveClip {
                    dragged: (*dragged).clone(),
                    target: self.clip.clone(),
                    after,
                });
            }
        }
    }

    /// Dims the dragged clip in place and paints a see-through copy of it that follows the
    /// pointer.
    fn preview(&self, ui: &egui::Ui, rect: Rect, content: &Content, look: &Look) {
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        ui.painter()
            .rect_filled(rect, ROUNDING, ui.visuals().panel_fill.gamma_multiply(0.6));
        let (pointer, grabbed) = ui.ctx().input(|input| {
            let pointer = &input.pointer;
            (pointer.latest_pos(), pointer.press_origin())
        });
        let (Some(pointer), Some(grabbed)) = (pointer, grabbed) else {
            return;
        };
        let painter = ui.ctx().layer_painter(overlay(Order::Foreground));
        let moved = rect.translate(pointer - grabbed);
        (self.shape.paint)(ui, &painter, moved, content, &look.faded(0.8));
    }

    /// A bar in the gap before or after `clip`, where the dragged clip would go; above the dragged
    /// copy.
    fn insertion_marker(&self, ui: &egui::Ui, clip: Rect, after: bool) {
        let gap = ui.spacing().item_spacing / 2.0;
        let stroke = Stroke::new(3.0, ui.visuals().selection.stroke.color);
        let painter = ui.ctx().layer_painter(overlay(Order::Tooltip));
        match self.shape.axis {
            Axis::Horizontal => {
                let x = if after {
                    clip.right() + gap.x
                } else {
                    clip.left() - gap.x
                };
                painter.vline(x, clip.y_range().expand(2.0), stroke);
            }
            Axis::Vertical => {
                let y = if after {
                    clip.bottom() + gap.y
                } else {
                    clip.top() - gap.y
                };
                painter.hline(clip.x_range().expand(2.0), y, stroke);
            }
        }
    }
}

/// A layer above the board for painting while dragging.
fn overlay(order: Order) -> LayerId {
    LayerId::new(order, Id::unique(("board drag", order)))
}
