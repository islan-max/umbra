//! What a person records on the keyboard: a combination, or the steps of a macro.
use std::time::Instant;

use egui::{Align2, Color32, Event, Painter, PointerButton, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2};
use umbra_core::{Mode, Step};

use crate::names;
use crate::theme::*;
use crate::widgets::*;

/// Where the keys the person presses go, instead of moving through the screen.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Listen {
    #[default]
    Off,
    Combination,
    Macro,
}

pub struct Press {
    pub key: u8,
    pub down: bool,
    pub at: Instant,
}

const MODES: [Mode; 3] = [Mode::Times, Mode::Toggle, Mode::Hold];
pub const PAUSE: u32 = 10;

/// Ctrl, Shift, Alt and Win while a combination is being pressed.
#[derive(Default)]
pub struct Holding(u8);

impl Holding {
    /// The whole combination, once a key that holds no other goes down.
    pub fn hear(&mut self, press: &Press) -> Option<(u8, u8)> {
        if names::HOLDERS.contains(&press.key) {
            let bit = 1 << ((press.key - names::HOLDERS.start) % 4);
            self.0 = if press.down { self.0 | bit } else { self.0 & !bit };
            return None;
        }
        press.down.then_some((self.0, press.key))
    }
}

#[derive(Default)]
pub struct Recorder {
    /// The same pause between all the steps, instead of the rhythm of the person.
    even: bool,
    last: Option<Instant>,
}

impl Recorder {
    /// The time since the last key goes to the step before.
    pub fn pace(&mut self, events: &mut [Step], at: Instant) {
        if let (Some(last), Some(step), false) = (self.last.replace(at), events.last_mut(), self.even) {
            step.delay = (at.duration_since(last).as_millis() as u32).clamp(1, 25000);
        }
    }

    /// Says if it should start or stop, and gives the clicks on the box where they are recorded.
    pub fn controls(&mut self, ui: &mut Ui, events: &mut Vec<Step>, recording: bool) -> (bool, Vec<Press>) {
        group(ui, "Gravação");
        if let Some(i) = segments(ui, &["Com o meu ritmo", "10 ms entre cada"], |i| (i == 1) == self.even) {
            self.even = i == 1;
        }
        ui.add_space(6.0);
        let clear = if events.is_empty() { Kind::Disabled } else { Kind::Plain };
        let record = if recording {
            ("Parar", Kind::Danger)
        } else {
            ("Gravar", Kind::Strong)
        };
        let button = buttons(ui, [record, ("Limpar", clear)]);
        if button.is_some() {
            self.last = None;
        }
        if button == Some(1) {
            events.clear();
        }
        if !recording {
            return (button == Some(0), Vec::new());
        }
        ui.add_space(6.0);
        let area = listening_box(ui, 84.0, true, "Gravando…", "Digite no teclado ou clique aqui dentro").rect;
        (button == Some(0), clicks(ui, area))
    }
}

/// The clicks of the mouse in a place.
pub fn clicks(ui: &Ui, area: Rect) -> Vec<Press> {
    let at = Instant::now();
    ui.input(|input| {
        let events = input.events.iter().filter_map(|event| match event {
            Event::PointerButton { pos, button, pressed, .. } if area.contains(*pos) => Some(Press {
                key: match button {
                    PointerButton::Primary => 0xF1,
                    PointerButton::Secondary => 0xF2,
                    PointerButton::Middle => 0xF3,
                    PointerButton::Extra1 => 0xF4,
                    PointerButton::Extra2 => 0xF5,
                },
                down: *pressed,
                at,
            }),
            _ => None,
        });
        events.collect()
    })
}

pub fn step(key: u8, down: bool) -> Step {
    Step { key, down, delay: PAUSE }
}

/// What plays a macro, and how it ends when it goes on by itself.
pub struct Words {
    pub place: &'static str,
    pub press: &'static str,
    /// A name, and how it works.
    pub toggle: (&'static str, &'static str),
}

/// The mouse stops at any button or key, and the others at the same one.
pub const BUTTON: Words = Words {
    place: "botão",
    press: "clique",
    toggle: ("Até apertar algo", "Um clique começa. Ela para quando você apertar qualquer botão."),
};
pub const SPOT: Words = Words {
    place: "botão",
    press: "toque",
    toggle: ("Liga e desliga", "Um toque começa. Outro toque para."),
};

pub const KEY: Words = Words {
    place: "tecla",
    press: "toque",
    toggle: ("Liga e desliga", "Um toque começa. Outro toque para."),
};

/// How a macro repeats: each way with a drawing of what the finger does and what plays.
pub fn repeats(ui: &mut Ui, words: &Words, mode: &mut Mode, times: &mut u32) {
    let press = words.press;
    for one in MODES {
        let (name, about) = match one {
            Mode::Times if *times == 1 => ("Contar vezes", format!("Um {press} faz tudo 1 vez e para.")),
            Mode::Times => ("Contar vezes", format!("Um {press} faz tudo {times} vezes e para.")),
            Mode::Toggle => (words.toggle.0, words.toggle.1.into()),
            Mode::Hold => ("Segurando", "Repete enquanto você segura. Soltou, parou.".into()),
        };
        let on = *mode == one;
        let counts = on && one == Mode::Times;
        let drawing = (ui.available_width() * 0.3).clamp(64.0, 116.0);
        let left = 14.0 + drawing + 16.0;
        let room = ui.available_width() - left - if counts { 84.0 } else { 14.0 };
        let about = ui.painter().layout(about, text(12.5), DIM, room);
        let high = (about.size().y + 46.0).max(66.0);
        let (area, response) = ui.allocate_exact_size(vec2(ui.available_width(), high), Sense::click());
        let (hot, chosen) = (hover(ui, &response), ui.animate_bool_with_time(response.id.with("on"), on, 0.14));
        if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let accent = tint(ui);
        let p = ui.painter();
        let border = BORDER.lerp_to_gamma(GRAY, hot).lerp_to_gamma(accent, chosen);
        p.rect(
            area,
            12,
            CARD.lerp_to_gamma(CARD_HOVER, hot.max(chosen)),
            Stroke::new(1.0 + 0.5 * chosen, border),
            StrokeKind::Inside,
        );
        let place = Rect::from_center_size(pos2(area.left() + 14.0 + drawing / 2.0, area.center().y), vec2(drawing, 34.0));
        rhythm(p, place, one, *times, DIM.lerp_to_gamma(accent, chosen));
        let top = area.center().y - (about.size().y + 20.0) / 2.0;
        p.text(pos2(area.left() + left, top + 8.0), Align2::LEFT_CENTER, name, semibold(14.0), TEXT);
        p.galley(pos2(area.left() + left, top + 20.0), about, DIM);
        if response.clicked() {
            *mode = one;
        }
        if counts {
            let place = Rect::from_center_size(pos2(area.right() - 44.0, area.center().y), vec2(60.0, 30.0));
            // Apart, so the next card does not start from it.
            let mut inside = ui.new_child(UiBuilder::new().max_rect(place).id_salt("times"));
            number_in(&mut inside, place, times, 1..=255);
        }
        ui.add_space(5.0);
    }
}

/// Above, when the button is pressed. Under it, each time the macro plays.
fn rhythm(p: &Painter, area: Rect, mode: Mode, times: u32, color: Color32) {
    let (finger, plays) = (area.top() + 7.0, area.bottom() - 8.0);
    let (left, right) = (area.left() + 5.0, area.right() - 5.0);
    let end = if mode == Mode::Times { right } else { right - area.width() * 0.16 };
    p.hline(area.x_range(), plays, Stroke::new(1.0, BORDER));
    if mode == Mode::Hold {
        let held = Rect::from_min_max(pos2(left - 4.0, finger - 4.0), pos2(end, finger + 4.0));
        p.rect_filled(held, 4, color);
    } else {
        p.circle_filled(pos2(left, finger), 4.5, color);
        if mode == Mode::Toggle {
            p.circle_filled(pos2(end, finger), 4.5, color);
        }
    }
    let step = (right - left) / 7.0;
    let most = if mode == Mode::Times { times.min(6) } else { 7 };
    for i in 0..most {
        let from = left - 4.0 + step * i as f32;
        let one = Rect::from_min_max(pos2(from, plays - 5.0), pos2(from + step * 0.68, plays + 5.0));
        // More than fit: the last ones fade away.
        let seen = if mode == Mode::Times && times > 6 {
            1.0 - i as f32 / 7.0
        } else {
            1.0
        };
        if one.right() <= end.max(left + step) {
            p.rect_filled(one, 2, color.gamma_multiply(seen));
        }
    }
}

/// The steps one under the other, to change the pauses and the order.
pub fn list(ui: &mut Ui, events: &mut Vec<Step>, longest: u32) {
    let count = events.len();
    group(ui, &format!("Passos ({count})"));
    if count == 0 {
        note(ui, "Nada gravado ainda.");
    }
    let mut change = None;
    for (i, step) in events.iter_mut().enumerate() {
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
        let (p, middle) = (ui.painter(), area.center().y);
        p.hline(area.x_range(), area.bottom() - 0.5, Stroke::new(1.0, LINE));
        let (arrow, color) = if step.down { ("\u{E74B}", tint(ui)) } else { ("\u{E74A}", DIM) };
        p.text(area.left_center(), Align2::LEFT_CENTER, arrow, icon(12.0), color);
        // With room, in words too.
        let wide = area.width() > 360.0;
        let name = fitted(
            p,
            &names::key(step.key),
            text(13.5),
            TEXT,
            area.width() - if wide { 300.0 } else { 184.0 },
        );
        let right = area.left() + 22.0 + name.size().x;
        p.galley(pos2(area.left() + 22.0, middle - name.size().y / 2.0), name, TEXT);
        if wide {
            let way = if step.down { "aperta" } else { "solta" };
            p.text(pos2(right + 8.0, middle), Align2::LEFT_CENTER, way, text(12.5), DIM);
            let at = pos2(area.right() - 164.0, middle);
            p.text(at, Align2::RIGHT_CENTER, "espera", text(12.5), DIM);
        }
        let unit = part(area, area.width() - 88.0, 20.0).left_center();
        p.text(unit, Align2::LEFT_CENTER, "ms", text(12.5), DIM);
        let field = part(area, area.width() - 156.0, 62.0).shrink2(vec2(0.0, 4.0));
        number_in(ui, field, &mut step.delay, 1..=longest);
        for (place, glyph) in ["\u{E70E}", "\u{E70D}", "\u{E711}"].into_iter().enumerate() {
            let spot = part(area, area.width() - 62.0 + 21.0 * place as f32, 21.0);
            if glyph_in(ui, spot, glyph, 10.0) {
                change = Some((i, place));
            }
        }
    }
    match change {
        Some((i, 0)) if i > 0 => events.swap(i, i - 1),
        Some((i, 1)) if i + 1 < count => events.swap(i, i + 1),
        Some((i, 2)) => _ = events.remove(i),
        _ => {}
    }
}

/// Every key that a macro can have.
pub fn any_key(ui: &mut Ui) -> Option<u8> {
    key_list(ui, names::CLICKS.chain(names::keys()).chain(names::HOLDERS), 0)
}

/// A key or a combination, heard or chosen by hand. Says too if the box to listen was clicked.
pub fn keys(ui: &mut Ui, listening: bool, (mods, key): (u8, u8)) -> (bool, Option<(u8, u8)>) {
    let (name, about) = match (listening, mods, key) {
        (true, ..) => ("Aperte agora…".into(), "Uma tecla ou uma combinação"),
        (_, 0, 0) => ("Clique aqui".into(), "e aperte a tecla ou a combinação"),
        _ => (names::combination(mods, key), "Clique aqui para trocar"),
    };
    ui.add_space(8.0);
    let clicked = listening_box(ui, 76.0, listening, &name, about).clicked();
    group(ui, "Ou monte na mão");
    let mut set = None;
    if let Some(bit) = segments(ui, &["Ctrl", "Shift", "Alt", "Win"], |bit| mods >> bit & 1 == 1) {
        set = Some((mods ^ (1 << bit), key));
    }
    ui.add_space(8.0);
    if let Some(chosen) = key_list(ui, names::keys(), key) {
        set = Some((mods, chosen));
    }
    (clicked, set.filter(|set| *set != (0, 0)))
}

pub fn key_list(ui: &mut Ui, keys: impl Iterator<Item = u8>, now: u8) -> Option<u8> {
    let mut chosen = None;
    for key in keys {
        if row(ui, &names::key(key), "", if key == now { CHECK } else { "" }) {
            chosen = Some(key);
        }
    }
    chosen
}

/// Where the keyboard is heard.
pub fn listening_box(ui: &mut Ui, height: f32, on: bool, name: &str, about: &str) -> egui::Response {
    let (area, response) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    let border = if on {
        tint(ui)
    } else {
        BORDER.lerp_to_gamma(GRAY, hover(ui, &response))
    };
    let p = ui.painter();
    p.rect(area, 10, CARD, Stroke::new(1.0, border), StrokeKind::Inside);
    let (x, y) = (area.center().x, area.center().y);
    let title = fitted(p, name, semibold(15.0), TEXT, area.width() - 24.0);
    p.galley(pos2(x - title.size().x / 2.0, y - 10.0 - title.size().y / 2.0), title, TEXT);
    p.text(pos2(x, y + 13.0), Align2::CENTER_CENTER, about, text(12.5), DIM);
    response
}
