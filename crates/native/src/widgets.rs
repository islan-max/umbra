//! The pieces the options are made of, one under the other in a column.
use std::sync::Arc;

use egui::text::{LayoutJob, TextWrapping};
use egui::{
    Align2, Color32, CursorIcon, DragValue, FontId, Galley, Painter, Rect, Response, Sense, Stroke, StrokeKind, TextEdit, Ui, pos2, vec2,
};

use crate::theme::*;

pub const ROW: f32 = 40.0;
pub const CHECK: &str = "\u{E73E}";
pub const OPEN: &str = "\u{E76C}";

pub fn tint(ui: &Ui) -> Color32 {
    ui.visuals().hyperlink_color
}

pub fn hover(ui: &Ui, response: &Response) -> f32 {
    ui.animate_bool_with_time(response.id, response.hovered(), 0.12)
}

/// One line of text that ends in "…" when it does not fit.
pub fn fitted(p: &Painter, text: &str, font: FontId, color: Color32, width: f32) -> Arc<Galley> {
    p.layout_job(LayoutJob {
        wrap: TextWrapping::truncate_at_width(width),
        ..LayoutJob::simple_singleline(text.into(), font, color)
    })
}

fn spot(ui: &mut Ui, height: f32, sense: Sense) -> (Rect, Response) {
    ui.allocate_exact_size(vec2(ui.available_width(), height), sense)
}

fn pointing(ui: &Ui, response: &Response) {
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
}

/// The background of a row under the pointer, a little wider than its text.
fn glow(ui: &Ui, area: Rect, response: &Response) {
    let hot = hover(ui, response);
    let area = area.shrink2(vec2(0.0, 1.0)).expand2(vec2(8.0, 0.0));
    ui.painter().rect_filled(area, 7, CARD_HOVER.gamma_multiply(hot));
    pointing(ui, response);
}

fn underline(ui: &Ui, area: Rect) {
    ui.painter().hline(area.x_range(), area.bottom() - 0.5, Stroke::new(1.0, LINE));
}

/// The name of a group of options.
pub fn group(ui: &mut Ui, name: &str) {
    let (area, _) = spot(ui, 42.0, Sense::hover());
    let at = pos2(area.left(), area.bottom() - 14.0);
    ui.painter().text(at, Align2::LEFT_CENTER, name, semibold(12.5), DIM);
}

/// Small text, on as many lines as it needs.
pub fn note(ui: &mut Ui, about: &str) {
    let galley = ui.painter().layout(about.into(), text(12.5), DIM, ui.available_width());
    let (area, _) = spot(ui, galley.size().y + 8.0, Sense::hover());
    ui.painter().galley(area.min + vec2(0.0, 2.0), galley, DIM);
}

/// Something to choose: a name, what it is now, and a mark (a check, or an arrow if it opens a list).
pub fn row(ui: &mut Ui, name: &str, now: &str, mark: &str) -> bool {
    let (area, response) = spot(ui, ROW, Sense::click());
    if !ui.is_rect_visible(area) {
        return false;
    }
    glow(ui, area, &response);
    underline(ui, area);
    let (p, middle) = (ui.painter(), area.center().y);
    let mut right = area.right();
    if !mark.is_empty() {
        let (size, color) = if mark == OPEN { (10.0, DIM) } else { (14.0, tint(ui)) };
        p.text(pos2(right, middle), Align2::RIGHT_CENTER, mark, icon(size), color);
        right -= 24.0;
    }
    let name = fitted(p, name, text(14.0), TEXT, right - area.left());
    let room = right - area.left() - name.size().x - 12.0;
    p.galley(pos2(area.left(), middle - name.size().y / 2.0), name, TEXT);
    if !now.is_empty() && room > 20.0 {
        let now = fitted(p, now, text(12.5), DIM, room);
        p.galley(pos2(right - now.size().x, middle - now.size().y / 2.0), now, DIM);
    }
    response.clicked()
}

fn pill(ui: &Ui, area: Rect, id: egui::Id, on: bool, enabled: bool) {
    let shift = ui.animate_bool_with_time(id, on, 0.14);
    let fade = if enabled { 1.0 } else { 0.45 };
    let back = BORDER.lerp_to_gamma(tint(ui), shift).gamma_multiply(fade);
    let knob = DIM.lerp_to_gamma(ON_ACCENT, shift).gamma_multiply(fade);
    ui.painter().rect_filled(area, 10, back);
    let x = egui::lerp(area.left() + 10.0..=area.right() - 10.0, shift);
    ui.painter().circle_filled(pos2(x, area.center().y), 6.5, knob);
}

/// A small switch alone, at the right of `area`.
pub fn switch_in(ui: &mut Ui, area: Rect, on: bool, enabled: bool) -> bool {
    let area = Rect::from_center_size(pos2(area.right() - 18.0, area.center().y), vec2(36.0, 20.0));
    let id = ui.next_auto_id();
    ui.skip_ahead_auto_ids(1);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let response = ui.interact(area.expand(6.0), id, sense);
    if enabled {
        pointing(ui, &response);
    }
    pill(ui, area, id, on, enabled);
    response.clicked()
}

pub fn switch(ui: &mut Ui, name: &str, about: &str, on: &mut bool) {
    let (area, response) = spot(ui, if about.is_empty() { ROW } else { 54.0 }, Sense::click());
    glow(ui, area, &response);
    underline(ui, area);
    let p = ui.painter();
    let middle = area.center().y;
    if about.is_empty() {
        p.text(pos2(area.left(), middle), Align2::LEFT_CENTER, name, text(14.0), TEXT);
    } else {
        p.text(pos2(area.left(), middle - 9.0), Align2::LEFT_CENTER, name, text(14.0), TEXT);
        p.text(pos2(area.left(), middle + 10.0), Align2::LEFT_CENTER, about, text(12.0), DIM);
    }
    let place = Rect::from_center_size(pos2(area.right() - 18.0, middle), vec2(36.0, 20.0));
    if response.clicked() {
        *on = !*on;
    }
    pill(ui, place, response.id.with("pill"), *on, true);
}

/// Choices side by side. More than one can be on, such as Ctrl and Shift.
pub fn segments(ui: &mut Ui, names: &[&str], on: impl Fn(usize) -> bool) -> Option<usize> {
    let (area, _) = spot(ui, 34.0, Sense::hover());
    ui.painter().rect(area, 9, CARD, Stroke::new(1.0, BORDER), StrokeKind::Inside);
    let inside = area.shrink(3.0);
    let width = inside.width() / names.len() as f32;
    let mut clicked = None;
    for (i, name) in names.iter().enumerate() {
        let one = Rect::from_min_size(pos2(inside.left() + width * i as f32, inside.top()), vec2(width, inside.height()));
        let id = ui.next_auto_id();
        ui.skip_ahead_auto_ids(1);
        let response = ui.interact(one, id, Sense::click());
        pointing(ui, &response);
        let chosen = ui.animate_bool_with_time(id.with("on"), on(i), 0.14);
        let color = DIM.lerp_to_gamma(TEXT, chosen.max(hover(ui, &response) * 0.6));
        ui.painter().rect_filled(one, 7, BORDER.gamma_multiply(chosen));
        let font = if on(i) { semibold(12.5) } else { text(12.5) };
        ui.painter().text(one.center(), Align2::CENTER_CENTER, name, font, color);
        if response.clicked() {
            clicked = Some(i);
        }
    }
    clicked
}

/// From 0 to 1, with what it means at the right. Gives the new place while it is held.
pub fn slider(ui: &mut Ui, name: &str, now: &str, at: f32) -> Option<f32> {
    let (area, response) = spot(ui, 56.0, Sense::click_and_drag());
    let (top, y, knob) = (area.top() + 16.0, area.bottom() - 16.0, 8.0);
    let track = area.x_range().shrink(knob);
    let moved = response.is_pointer_button_down_on() || response.clicked();
    let pointer = response.interact_pointer_pos().filter(|_| moved);
    let new = pointer.map(|p| ((p.x - track.min) / track.span()).clamp(0.0, 1.0));
    pointing(ui, &response);

    let (p, accent) = (ui.painter(), tint(ui));
    p.text(pos2(area.left(), top), Align2::LEFT_CENTER, name, text(14.0), TEXT);
    p.text(pos2(area.right(), top), Align2::RIGHT_CENTER, now, semibold(13.5), TEXT);
    let x = egui::lerp(track.min..=track.max, new.unwrap_or(at));
    let bar = |from: f32, to: f32| Rect::from_min_max(pos2(from, y - 2.0), pos2(to, y + 2.0));
    p.rect_filled(bar(area.left(), area.right()), 2, BORDER);
    p.rect_filled(bar(area.left(), x), 2, accent);
    let grown = hover(ui, &response);
    p.circle_filled(pos2(x, y), knob + 5.0 * grown, accent.gamma_multiply(0.18 * grown));
    p.circle_filled(pos2(x, y), knob, accent);
    new
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Plain,
    Strong,
    Danger,
    Disabled,
}

pub fn button_in(ui: &mut Ui, area: Rect, name: &str, kind: Kind) -> bool {
    let id = ui.next_auto_id();
    ui.skip_ahead_auto_ids(1);
    let enabled = kind != Kind::Disabled;
    let response = ui.interact(area, id, if enabled { Sense::click() } else { Sense::hover() });
    let hot = if enabled { hover(ui, &response) } else { 0.0 };
    let accent = tint(ui);
    let (fill, border, color) = match kind {
        Kind::Strong => (accent.lerp_to_gamma(Color32::WHITE, hot * 0.25), Color32::TRANSPARENT, ON_ACCENT),
        Kind::Plain => (CARD.lerp_to_gamma(CARD_HOVER, hot), BORDER, TEXT),
        Kind::Danger => (CARD.lerp_to_gamma(CARD_HOVER, hot), BORDER, RED),
        Kind::Disabled => (WINDOW_SELECTED, Color32::TRANSPARENT, GRAY),
    };
    let font = if kind == Kind::Strong { semibold(14.0) } else { text(13.5) };
    ui.painter().rect(area, 7, fill, Stroke::new(1.0, border), StrokeKind::Inside);
    ui.painter().text(area.center(), Align2::CENTER_CENTER, name, font, color);
    if enabled {
        pointing(ui, &response);
    }
    response.clicked()
}

/// Buttons side by side.
pub fn buttons<const N: usize>(ui: &mut Ui, all: [(&str, Kind); N]) -> Option<usize> {
    let (area, _) = spot(ui, 40.0, Sense::hover());
    let gap = 8.0;
    let width = (area.width() - gap * (N - 1) as f32) / N as f32;
    let mut clicked = None;
    for (i, (name, kind)) in all.into_iter().enumerate() {
        let at = pos2(area.left() + (width + gap) * i as f32, area.top() + 4.0);
        if button_in(ui, Rect::from_min_size(at, vec2(width, 32.0)), name, kind) {
            clicked = Some(i);
        }
    }
    clicked
}

/// A glyph to click, inside of something else.
pub fn glyph_in(ui: &mut Ui, area: Rect, glyph: &str, size: f32) -> bool {
    let id = ui.next_auto_id();
    ui.skip_ahead_auto_ids(1);
    let response = ui.interact(area, id, Sense::click());
    let color = DIM.lerp_to_gamma(TEXT, hover(ui, &response));
    ui.painter().text(area.center(), Align2::CENTER_CENTER, glyph, icon(size), color);
    pointing(ui, &response);
    response.clicked()
}

/// A number to type, ready when the person leaves it.
pub fn number_in(ui: &mut Ui, area: Rect, value: &mut u32, range: std::ops::RangeInclusive<u32>) -> bool {
    let field = DragValue::new(value).range(range).speed(0.0).update_while_editing(false);
    let response = ui.put(area, field);
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::Text);
    }
    response.changed()
}

/// A line of text to type.
pub fn field_in(ui: &mut Ui, area: Rect, value: &mut String, limit: usize) -> Response {
    let field = TextEdit::singleline(value).char_limit(limit).margin(vec2(10.0, 7.0));
    ui.put(area, field)
}

/// How full something is.
pub fn meter(ui: &mut Ui, part: f32) {
    let (area, _) = spot(ui, 14.0, Sense::hover());
    let bar = Rect::from_center_size(area.center(), vec2(area.width(), 4.0));
    let color = if part > 1.0 { RED } else { tint(ui) };
    ui.painter().rect_filled(bar, 2, BORDER);
    let filled = Rect::from_min_size(bar.min, vec2(bar.width() * part.min(1.0), 4.0));
    ui.painter().rect_filled(filled, 2, color);
}
