//! What a person records on the keyboard: a combination, or the steps of a macro.
use std::time::Instant;

use egui::{Align2, Event, PointerButton, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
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
        let area = listening_box(ui, 84.0, true, "Gravando…", "Digite no teclado ou clique aqui dentro");
        let at = Instant::now();
        let clicks = ui.input(|input| {
            let events = input.events.iter().filter_map(|event| match event {
                Event::PointerButton { pos, button, pressed, .. } if area.rect.contains(*pos) => Some(Press {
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
        });
        (button == Some(0), clicks)
    }
}

pub fn step(key: u8, down: bool) -> Step {
    Step { key, down, delay: PAUSE }
}

/// How a macro repeats. `toggle` is how the mode that goes on by itself ends.
pub fn repeats(ui: &mut Ui, toggle: &str, mode: &mut Mode, times: &mut u32) {
    group(ui, "Como repete");
    if let Some(i) = segments(ui, &["Contar vezes", toggle, "Segurando"], |i| *mode == MODES[i]) {
        *mode = MODES[i];
    }
    if *mode == Mode::Times {
        let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::hover());
        let at = line.left_center();
        ui.painter().text(at, Align2::LEFT_CENTER, "Repetições", text(14.0), TEXT);
        let place = part(line, line.width() - 74.0, 74.0).shrink2(vec2(0.0, 6.0));
        number_in(ui, place, times, 1..=255);
    }
}

/// The steps one under the other, to change the pauses and the order.
pub fn list(ui: &mut Ui, events: &mut Vec<Step>) {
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
        let name = fitted(p, &names::key(step.key), text(13.5), TEXT, area.width() - 184.0);
        p.galley(pos2(area.left() + 22.0, middle - name.size().y / 2.0), name, TEXT);
        let unit = part(area, area.width() - 88.0, 20.0).left_center();
        p.text(unit, Align2::LEFT_CENTER, "ms", text(12.5), DIM);
        let field = part(area, area.width() - 156.0, 62.0).shrink2(vec2(0.0, 4.0));
        number_in(ui, field, &mut step.delay, 1..=25000);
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
