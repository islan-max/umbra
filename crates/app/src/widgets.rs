//! The pieces the options are made of, one under the other in a column.
use std::sync::Arc;

use egui::ecolor::{hsv_from_rgb, rgb_from_hsv};
use egui::emath::TSTransform;
use egui::layers::ShapeIdx;
use egui::text::{LayoutJob, TextWrapping};
use egui::{
    Align2, Color32, CursorIcon, DragValue, FontId, Frame, Galley, Id, Margin, Mesh, Painter, Rect, Response, ScrollArea, Sense, Shape,
    Stroke, StrokeKind, TextEdit, Ui, UiBuilder, Vec2, pos2, vec2,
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

/// How long something takes to come in, in seconds.
const ARRIVE: f64 = 0.24;

/// Moves everything that was drawn since `start`, and only what is seen of it: the clicks are already in the right place.
pub fn shift(ui: &Ui, start: ShapeIdx, by: Vec2) {
    let layer = ui.layer_id();
    ui.ctx().graphics_mut(|all| {
        let list = all.entry(layer);
        list.transform_range(start, list.next_idx(), TSTransform::from_translation(by.round()));
    });
}

pub fn next_shape(ui: &Ui) -> ShapeIdx {
    let layer = ui.layer_id();
    ui.ctx().graphics_mut(|all| all.entry(layer).next_idx())
}

/// What `add` draws comes in from a side when `place` changes: from the right or from below when it grows, and from the
/// other side when it shrinks.
pub fn arrive<R>(ui: &mut Ui, id: &'static str, place: [usize; 2], add: impl FnOnce(&mut Ui) -> R) -> R {
    let (id, now) = (Id::new(("arrive", id)), ui.input(|input| input.time));
    let known: Option<([usize; 2], Vec2, f64)> = ui.data(|data| data.get_temp(id));
    let (_, from, since) = match known {
        Some(known) if known.0 == place => known,
        Some((old, ..)) => {
            let way = |i: usize, far: f32| far * (place[i] as f32 - old[i] as f32).clamp(-1.0, 1.0);
            (place, vec2(way(0, 28.0), if place[0] == old[0] { way(1, 16.0) } else { 0.0 }), now)
        }
        None => (place, Vec2::ZERO, f64::NEG_INFINITY),
    };
    ui.data_mut(|data| data.insert_temp(id, (place, from, since)));
    let time = ((now - since) / ARRIVE).clamp(0.0, 1.0) as f32;
    let left = if still(ui) { 0.0 } else { (1.0 - time).powi(3) };
    let start = next_shape(ui);
    let result = ui.scope(|ui| {
        ui.multiply_opacity(1.0 - left);
        add(ui)
    });
    if left > 0.0 {
        shift(ui, start, from * left);
        ui.ctx().request_repaint();
    }
    result.inner
}

/// The person turned off the animations of Windows.
pub fn still(ui: &Ui) -> bool {
    ui.style().animation_time == 0.0
}

/// One line of text that ends in "…" when it does not fit.
pub fn fitted(p: &Painter, text: &str, font: FontId, color: Color32, width: f32) -> Arc<Galley> {
    p.layout_job(LayoutJob {
        wrap: TextWrapping::truncate_at_width(width),
        ..LayoutJob::simple_singleline(text.into(), font, color)
    })
}

/// Text in the middle, a bit smaller when that is enough for it to fit.
fn centered(p: &Painter, area: Rect, text: &str, mut font: FontId, color: Color32) {
    if p.layout_no_wrap(text.into(), font.clone(), color).size().x > area.width() {
        font.size -= 1.5;
    }
    let galley = fitted(p, text, font, color, area.width());
    p.galley(area.center() - galley.size() / 2.0, galley, color);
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

/// A place of its own for some options, that scrolls when they do not fit. What lights up under the
/// pointer goes 8 points to each side of it.
pub fn block(ui: &mut Ui, area: Rect, id: impl egui::AsIdSalt, add: impl FnOnce(&mut Ui)) {
    let area = area.expand2(vec2(8.0, 0.0));
    let mut ui = ui.new_child(UiBuilder::new().max_rect(area).id_salt(&id));
    ScrollArea::vertical().id_salt(id).auto_shrink(false).show(&mut ui, |ui| {
        Frame::new().inner_margin(Margin::symmetric(8, 0)).show(ui, add);
    });
}

/// Small choices, as many in each line as there is room for.
pub fn chips<'a>(ui: &mut Ui, names: impl Iterator<Item = &'a str>, on: impl Fn(usize) -> bool) -> Option<usize> {
    let (high, gap) = (30.0, 6.0);
    let (start, width) = (ui.cursor().min, ui.available_width());
    let (mut x, mut y) = (0.0, 0.0);
    let mut clicked = None;
    for (i, name) in names.enumerate() {
        let on = on(i);
        let color = if on { ON_ACCENT } else { TEXT };
        let font = if on { semibold(13.0) } else { text(13.0) };
        let galley = fitted(ui.painter(), name, font, color, width - 20.0);
        let wide = (galley.size().x + 20.0).max(34.0);
        if x > 0.0 && x + wide > width {
            (x, y) = (0.0, y + high + gap);
        }
        let area = Rect::from_min_size(start + vec2(x, y), vec2(wide, high));
        x += wide + gap;
        let id = ui.next_auto_id();
        ui.skip_ahead_auto_ids(1);
        let response = ui.interact(area, id, Sense::click());
        pointing(ui, &response);
        let fill = if on {
            tint(ui)
        } else {
            CARD.lerp_to_gamma(CARD_HOVER, hover(ui, &response))
        };
        let border = if on { Color32::TRANSPARENT } else { BORDER };
        ui.painter().rect(area, 7, fill, Stroke::new(1.0, border), StrokeKind::Inside);
        ui.painter().galley(area.center() - galley.size() / 2.0, galley, color);
        if response.clicked() {
            clicked = Some(i);
        }
    }
    ui.allocate_space(vec2(width, y + high));
    clicked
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
    let write = |y: f32, words: &str, size: f32, color| {
        let galley = fitted(p, words, text(size), color, area.width() - 46.0);
        p.galley(pos2(area.left(), y - galley.size().y / 2.0), galley, color);
    };
    if about.is_empty() {
        write(middle, name, 14.0, TEXT);
    } else {
        write(middle - 9.0, name, 14.0, TEXT);
        write(middle + 10.0, about, 12.0, DIM);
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
        centered(ui.painter(), one.shrink(2.0), name, font, color);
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
    centered(ui.painter(), area.shrink(4.0), name, font, color);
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

pub fn part(area: Rect, from: f32, width: f32) -> Rect {
    Rect::from_min_size(pos2(area.left() + from, area.top()), vec2(width, area.height()))
}

pub fn color(text: &str) -> Color32 {
    Color32::from_hex(text).unwrap_or(GRAY)
}

/// A square with the shades of a color, and a bar with all of them. Says when the person lets go.
pub fn palette(ui: &mut Ui, chosen: &mut String) -> bool {
    let bytes = color(chosen).to_array();
    let known = hsv_from_rgb([0, 1, 2].map(|i| bytes[i] as f32 / 255.0));
    // Black and gray have no hue of their own, so the last one stays.
    let id = ui.id().with("hue");
    let kept: f32 = ui.data(|data| data.get_temp(id)).unwrap_or(known.0);
    let (mut hue, mut shade, mut light) = (if known.1 * known.2 > 0.0 { known.0 } else { kept }, known.1, known.2);
    if (hue - kept).abs() < 0.02 || (hue - kept).abs() > 0.98 {
        hue = kept; // eight bits do not hold the exact place of the bar
    }
    let paint = |h: f32, s: f32, v: f32| {
        let [r, g, b] = rgb_from_hsv((h, s, v)).map(|part| (part * 255.0).round() as u8);
        Color32::from_rgb(r, g, b)
    };
    let held = |response: &egui::Response| response.interact_pointer_pos().filter(|_| response.is_pointer_button_down_on());
    let across = |x: f32, area: Rect| ((x - area.left()) / area.width()).clamp(0.0, 1.0);
    let mut changed = false;

    let (space, _) = ui.allocate_exact_size(vec2(ui.available_width(), 132.0), Sense::hover());
    let square = Rect::from_min_size(space.min + vec2(0.0, 4.0), vec2(space.width(), 96.0));
    let bar = Rect::from_min_size(pos2(space.left(), square.bottom() + 10.0), vec2(space.width(), 12.0));
    let places = [(square, "square"), (bar.expand(4.0), "bar")];
    let [on_square, on_bar] = places.map(|(area, name)| ui.interact(area, id.with(name), Sense::click_and_drag()));
    if let Some(at) = held(&on_square) {
        shade = across(at.x, square);
        light = 1.0 - ((at.y - square.top()) / square.height()).clamp(0.0, 1.0);
        changed = true;
    }
    if let Some(at) = held(&on_bar) {
        hue = across(at.x, bar);
        changed = true;
    }
    if changed {
        let [r, g, b, _] = paint(hue, shade, light).to_array();
        *chosen = format!("#{r:02x}{g:02x}{b:02x}");
    }
    ui.data_mut(|data| data.insert_temp(id, hue));

    let p = ui.painter();
    let none = Color32::TRANSPARENT;
    gradient(
        p,
        square,
        [Color32::WHITE, paint(hue, 1.0, 1.0), Color32::WHITE, paint(hue, 1.0, 1.0)],
    );
    gradient(p, square, [none, none, Color32::BLACK, Color32::BLACK]);
    for i in 0..6 {
        let piece = part(bar, bar.width() / 6.0 * i as f32, bar.width() / 6.0);
        let (from, to) = (paint(i as f32 / 6.0, 1.0, 1.0), paint((i + 1) as f32 / 6.0, 1.0, 1.0));
        gradient(p, piece, [from, to, from, to]);
    }
    for (area, radius) in [(square, 7), (bar, 6)] {
        // Rounds the corners by covering them with the color of the sheet.
        p.rect_stroke(area.expand(3.0), radius + 3, Stroke::new(3.0, SHEET), StrokeKind::Inside);
    }
    let ring = Stroke::new(2.0, Color32::WHITE);
    let at = square.lerp_inside(vec2(shade, 1.0 - light));
    p.circle(at, 6.0, paint(hue, shade, light), ring);
    p.circle(bar.lerp_inside(vec2(hue, 0.5)), 7.0, paint(hue, 1.0, 1.0), ring);
    [on_square, on_bar].iter().any(|one| one.clicked() || one.drag_stopped())
}

/// The colors of the four corners: top left and right, bottom left and right.
pub fn gradient(p: &Painter, area: Rect, colors: [Color32; 4]) {
    let mut mesh = Mesh::default();
    let corners = [area.left_top(), area.right_top(), area.left_bottom(), area.right_bottom()];
    for (at, color) in corners.into_iter().zip(colors) {
        mesh.colored_vertex(at, color);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 2, 3);
    p.add(Shape::mesh(mesh));
}
