//! The first screen: the devices that are connected, with what each one has now, and the others under them.
use egui::{Align2, Color32, CursorIcon, Id, Painter, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

use crate::devices::{Light, News, Status};
use crate::portraits::{ASPECT, Portraits};
use crate::theme::*;
use crate::ui::{DEVICES, heading, light};
use crate::widgets::{fitted, hover};

/// A part of a device that opens from here, and what it has now.
pub struct Shortcut {
    pub section: usize,
    pub name: &'static str,
    pub now: String,
}

/// What to do with each of `DEVICES` to connect it.
const CONNECT: [&str; 5] = [
    "Ligue o receptor USB",
    "Ligue o cabo USB",
    "Conecte pelo Bluetooth",
    "Conecte pelo Bluetooth",
    "Tire da caixinha",
];
const GAP: f32 = 14.0;
/// The devices that are away, in less room.
const SMALL: f32 = 76.0;
/// The same when nothing is connected, and there is room for all.
const ALONE: f32 = 196.0;
const TILE: f32 = 50.0;
/// Under this much, the battery asks for attention.
const LOW: u8 = 20;

fn battery(level: u8) -> Color32 {
    match level {
        0..=LOW => RED,
        21..=40 => YELLOW,
        _ => GREEN,
    }
}

/// How many cards there are in each line.
fn lines(count: usize, width: f32) -> Vec<usize> {
    if width < 560.0 {
        return vec![1; count];
    }
    let mut lines = vec![2; count / 2];
    if count % 2 == 1 {
        lines.insert(0, 1);
    }
    lines
}

/// Where each card goes, first the ones of `big` and then the ones of `small`. The places start at the corner.
fn places(room: egui::Vec2, big: usize, small: usize) -> (Vec<Rect>, f32) {
    let (least, low) = if big > 0 { (200.0, SMALL) } else { (270.0, ALONE) };
    let columns = (((room.x + GAP) / (least + GAP)) as usize).clamp(1, small.max(1));
    let below = match small {
        0 => 0.0,
        _ => 38.0 + small.div_ceil(columns) as f32 * (low + GAP) - GAP,
    };
    let lines = lines(big, room.x);
    let count = lines.len() as f32;
    let most = if lines.len() == 1 { 460.0 } else { 280.0 };
    let high = ((room.y - below - GAP * (count - 1.0)) / count.max(1.0)).clamp(186.0, most).floor();
    let mut all = Vec::new();
    let mut y = 0.0;
    for line in lines {
        let wide = (room.x + GAP) / line as f32 - GAP;
        all.extend((0..line).map(|i| Rect::from_min_size(pos2((wide + GAP) * i as f32, y), vec2(wide, high))));
        y += high + GAP;
    }
    if small > 0 {
        y += if big > 0 { 38.0 - GAP } else { 0.0 };
    }
    let wide = (room.x + GAP) / columns as f32 - GAP;
    for i in 0..small {
        let corner = pos2((wide + GAP) * (i % columns) as f32, y + (low + GAP) * (i / columns) as f32);
        all.push(Rect::from_min_size(corner, vec2(wide, low)));
    }
    let bottom = all.last().map_or(0.0, |last| last.bottom());
    (all, bottom)
}

/// The pictures, and what they need to know about the colors of the devices.
pub struct Looks<'a> {
    pub portraits: &'a mut Portraits,
    pub colors: (bool, crate::keyboard::board::Finish),
}

/// Gives what the person wants to open: a device, and one of its sections.
pub fn home(ui: &mut Ui, sheet: Rect, news: &News, looks: Looks, shortcuts: impl Fn(usize) -> Vec<Shortcut>) -> Option<(usize, usize)> {
    let (on, off): (Vec<usize>, Vec<usize>) = (0..DEVICES.len()).partition(|i| news.statuses[*i].light != Light::Off);
    // At first nothing is known, not even that they are away.
    let known = news.statuses.iter().any(|status| !status.text.is_empty());
    let low = on
        .iter()
        .find_map(|i| Some((i, news.statuses[*i].battery.filter(|level| *level <= LOW)?)));
    let about = match (on.len(), low) {
        _ if !known => String::new(),
        (0, _) => "Ligue um e ele aparece aqui sozinho".into(),
        (_, Some((i, level))) => format!("{} com {level}% de bateria: carregue em breve", DEVICES[*i].kind),
        (1, _) => "1 conectado".into(),
        (count, _) => format!("{count} conectados"),
    };
    heading(ui.painter(), sheet, "Seus aparelhos", &about);
    if !known {
        return None;
    }
    let area = Rect::from_min_max(sheet.min + vec2(PAD, 84.0), sheet.max - vec2(PAD, 10.0));
    let room = vec2(area.width(), area.height() - 12.0);
    let (places, bottom) = places(room, on.len(), off.len());
    let mut open = None;
    crate::widgets::block(ui, area, "home", |ui| {
        let corner = ui.cursor().min.to_vec2();
        ui.allocate_space(vec2(room.x, bottom + 2.0));
        // Cards go to their new places when something is connected, but not when the window changes.
        let id = Id::new("home room");
        let same = ui.data(|data| data.get_temp(id)) == Some(room);
        ui.data_mut(|data| data.insert_temp(id, room));
        let time = if same { 0.3 } else { 0.0 };
        if let Some(first) = places.get(on.len()).filter(|_| !on.is_empty()) {
            let y = ui.ctx().animate_value_with_time(Id::new("away"), first.top() - 18.0, time);
            let at = pos2(0.0, y) + corner;
            ui.painter().text(at, Align2::LEFT_CENTER, "Desconectados", semibold(12.5), DIM);
        }
        for (i, place) in on.iter().chain(&off).copied().zip(places) {
            let side = |name: &str, to: f32| ui.ctx().animate_value_with_time(Id::new(("card", i, name)), to, time);
            let min = pos2(side("x", place.left()), side("y", place.top()));
            let size = vec2(side("wide", place.width()), side("high", place.height()));
            let card = Rect::from_min_size(min + corner, size);
            let one = Card {
                device: i,
                status: &news.statuses[i],
                portrait: looks.portraits,
                colors: looks.colors,
            };
            let chosen = if on.contains(&i) {
                one.big(ui, card, shortcuts(i))
            } else {
                one.small(ui, card)
            };
            open = chosen.map(|section| (i, section)).or(open);
        }
    });
    open
}

struct Card<'a> {
    device: usize,
    status: &'a Status,
    portrait: &'a mut Portraits,
    colors: (bool, crate::keyboard::board::Finish),
}

impl Card<'_> {
    /// The background, that opens the device. Says how much of it is under the pointer.
    fn base(&self, ui: &mut Ui, card: Rect) -> (bool, f32) {
        let response = ui.interact(card, Id::new(("card", self.device)), Sense::click());
        if response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let hot = hover(ui, &response);
        let border = Stroke::new(1.0, BORDER.lerp_to_gamma(GRAY, hot * 0.6));
        ui.painter()
            .rect(card, 16, CARD.lerp_to_gamma(CARD_HOVER, hot * 0.6), border, StrokeKind::Inside);
        (response.clicked(), hot)
    }

    /// The device itself, `high` points tall.
    fn picture(&mut self, p: &Painter, middle: Pos2, high: f32, grown: f32, faded: f32) {
        let pixels = high * p.ctx().pixels_per_point();
        if let Some(texture) = self.portrait.of(p.ctx(), self.device, self.colors, pixels) {
            let area = Rect::from_center_size(middle, vec2(high * ASPECT, high) * grown);
            // What is past the last dots is white.
            let edge = vec2(0.5, 0.5) / texture.size_vec2();
            let whole = Rect::from_min_max(edge.to_pos2(), pos2(1.0, 1.0) - edge);
            p.image(texture.id(), area, whole, Color32::WHITE.gamma_multiply(faded));
        }
    }

    fn big(mut self, ui: &mut Ui, card: Rect, shortcuts: Vec<Shortcut>) -> Option<usize> {
        let (clicked, hot) = self.base(ui, card);
        let p = ui.painter().with_clip_rect(card.shrink(1.0).intersect(ui.clip_rect()));
        // The picture has what is above the shortcuts, at the right of the names or, in a tall card, under them.
        let above = card.height() - if shortcuts.is_empty() { 0.0 } else { TILE + 18.0 };
        let (high, middle) = if above > card.width() * 0.7 {
            let high = (above - 84.0).min(card.width() / 1.35);
            (high, pos2(card.center().x, card.top() + 84.0 + (above - 84.0) / 2.0))
        } else {
            let high = (above * 1.16).min((card.width() - 130.0) / 1.15);
            (high, pos2(card.right() - high * 0.72 - 8.0, card.top() + above * 0.52))
        };
        self.picture(&p, middle, high, 1.0 + 0.05 * hot, 1.0);

        let device = &DEVICES[self.device];
        let left = card.left() + 22.0;
        let line = |y: f32| pos2(left, card.top() + y);
        p.text(line(32.0), Align2::LEFT_CENTER, device.kind, semibold(20.0), TEXT);
        p.text(line(56.0), Align2::LEFT_CENTER, device.name, text(13.0), DIM);
        light(&p, line(84.0) + vec2(4.0, 0.0), self.status);
        p.text(line(84.0) + vec2(14.0, 0.0), Align2::LEFT_CENTER, self.status.text, text(12.5), DIM);
        if let Some(level) = self.status.battery {
            let bar = Rect::from_min_size(line(102.0), vec2(92.0, 4.0));
            p.rect_filled(bar, 2, BORDER);
            let full = bar.width() * f32::from(level.min(100)) / 100.0;
            p.rect_filled(bar.with_max_x(bar.left() + full), 2, battery(level));
            let at = bar.right_center() + vec2(8.0, 0.0);
            p.text(at, Align2::LEFT_CENTER, format!("{level}%"), semibold(12.5), TEXT);
        }

        let room = card.width() - 2.0 * 12.0;
        let count = shortcuts.len().min(((room + 8.0) / (118.0 + 8.0)) as usize).max(1);
        let wide = (room + 8.0) / count as f32 - 8.0;
        let mut open = clicked.then_some(0);
        for (i, one) in shortcuts.iter().take(count).enumerate() {
            let corner = pos2(card.left() + 12.0 + (wide + 8.0) * i as f32, card.bottom() - 12.0 - TILE);
            if self.tile(ui, Rect::from_min_size(corner, vec2(wide, TILE)), one) {
                open = Some(one.section);
            }
        }
        open
    }

    fn tile(&self, ui: &mut Ui, area: Rect, one: &Shortcut) -> bool {
        let response = ui.interact(area, Id::new(("tile", self.device, one.section)), Sense::click());
        let hot = hover(ui, &response);
        if response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let p = ui.painter();
        let border = Stroke::new(1.0, BORDER.lerp_to_gamma(GRAY, hot));
        p.rect(area, 10, WINDOW.lerp_to_gamma(WINDOW_SELECTED, hot), border, StrokeKind::Inside);
        let glyph = DEVICES[self.device].sections[one.section].1;
        let accent = crate::widgets::tint(ui);
        p.text(
            area.left_center() + vec2(21.0, 0.0),
            Align2::CENTER_CENTER,
            glyph,
            icon(16.0),
            accent,
        );
        for (words, font, color, y) in [(one.name, text(11.5), DIM, 16.0), (&one.now, semibold(13.0), TEXT, 33.0)] {
            let line = fitted(p, words, font, color, area.width() - 48.0);
            p.galley(area.min + vec2(39.0, y - line.size().y / 2.0), line, color);
        }
        response.clicked()
    }

    fn small(mut self, ui: &mut Ui, card: Rect) -> Option<usize> {
        let (clicked, hot) = self.base(ui, card);
        let p = ui.painter().with_clip_rect(card.shrink(1.0).intersect(ui.clip_rect()));
        let tall = card.height() > 120.0;
        let (middle, high) = match tall {
            true => (card.center_top() + vec2(0.0, 72.0), 132.0),
            false => (card.left_center() + vec2(42.0, 0.0), 62.0),
        };
        self.picture(&p, middle, high, 1.0 + 0.06 * hot, 0.75 + 0.25 * hot);
        let room = card.width() - if tall { 24.0 } else { 92.0 };
        for (words, font, color, y) in [
            (DEVICES[self.device].kind, semibold(14.0), TEXT, 29.0),
            (CONNECT[self.device], text(12.0), DIM, 48.0),
        ] {
            let line = fitted(&p, words, font, color, room);
            let corner = match tall {
                true => card.center_bottom() + vec2(-line.size().x / 2.0, y - 76.0),
                false => card.min + vec2(82.0, y),
            };
            p.galley(corner - vec2(0.0, line.size().y / 2.0), line, color);
        }
        clicked.then_some(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_never_touch_and_stay_inside() {
        for room in [vec2(932.0, 590.0), vec2(652.0, 450.0), vec2(2200.0, 1200.0)] {
            for big in 0..=5 {
                let (places, bottom) = places(room, big, 5 - big);
                assert_eq!(places.len(), 5);
                for (i, one) in places.iter().enumerate() {
                    assert!(one.left() >= 0.0 && one.right() <= room.x + 0.1 && one.bottom() <= bottom + 0.1);
                    assert!(places[..i].iter().all(|other| !other.shrink(1.0).intersects(*one)), "{big} {i}");
                }
                // In the usual window everything is seen without scrolling.
                assert!(room.x < 900.0 || bottom <= room.y, "{big}: {bottom}");
            }
        }
    }
}
