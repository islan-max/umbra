//! The controller page: the model does what the hands do, with the gauges around it.
mod buttons;
mod gauges;
pub mod link;
mod parts;

use std::rc::Rc;
use std::time::Instant;

use egui::emath::GuiRounding;
use egui::{Align2, Color32, CursorIcon, Id, Rect, Sense, Stroke, Ui, pos2, vec2};
use serde_json::{Value, json};
use umbra_controller::State;
use umbra_controller::protocol::BUTTONS;
use umbra_controller::show::Light;
use umbra_gfx::{Camera, Model, View};

use crate::devices::{Device, Order};
use crate::dialog::Notice;
use crate::stage::{self, Orbit, Picture};
use crate::theme::*;
use crate::ui::heading;
use crate::widgets::{self as w, Kind};
use buttons::Editor;
use gauges::Trace;
use link::Said;

const FILE: &[u8] = include_bytes!("../../models/controller.glb");

pub const TEST: usize = 0;
pub const FUNCTIONS: usize = 1;
pub const LIGHT: usize = 2;
const SECTIONS: [(&str, &str); 3] = [
    ("Teste", "Aperta tudo: o que já respondeu fica verde"),
    ("Botões", "Clica num botão para escolher o que ele faz no PC"),
    ("Luz e vibração", "Muda na hora no controle"),
];
/// From the hands, from above, and from the side of the light.
const VIEWS: [View; 3] = [view(0.0, 0.62, 34.5), view(0.0, 0.5, 58.0), view(2.75, 1.05, 34.0)];
/// The height of what is under the model in each section.
const BELOW: [f32; 3] = [232.0, 0.0, 260.0];
/// How long a test of the motors lasts, in milliseconds.
const SHAKE: u32 = 800;

const fn view(azimuth: f32, polar: f32, distance: f32) -> View {
    View {
        azimuth,
        polar,
        distance,
        turn: 0.0,
    }
}

pub struct Page {
    /// Read from the file when the page is first seen.
    model: Option<Rc<Model>>,
    orbit: Orbit,
    section: usize,
    state: State,
    trace: Trace,
    editor: Editor,
    plugged: bool,
    /// Whether someone is looking at the page, and with the window in front. The controller knows it too.
    watched: (bool, bool),
    /// The controller was asked for, and is only given back when the page closes, or when the program does
    /// if the buttons have functions.
    opened: bool,
    /// The program is closing.
    ended: bool,
    /// How many times it is still being given back.
    closing: usize,
    /// How many times the functions are still being saved.
    saving: usize,
    /// The last time did not work: tries again when the page or the program closes.
    unsaved: bool,
    failed: Option<String>,
    /// The person turned it off here.
    off: bool,
    react: bool,
    /// What the controller was told about reacting.
    told: Option<bool>,
    /// The light being chosen, and whether it was already saved.
    draft: Option<(Light, bool)>,
    /// In percent, left and right.
    motors: [f32; 2],
    notice: Notice,
    pub orders: Vec<Order>,
}

impl Default for Page {
    fn default() -> Self {
        Self {
            model: None,
            orbit: Orbit::new(VIEWS[TEST]),
            section: TEST,
            state: State::default(),
            trace: Trace::default(),
            editor: Editor::default(),
            plugged: false,
            watched: (false, false),
            opened: false,
            ended: false,
            closing: 0,
            saving: 0,
            unsaved: false,
            failed: None,
            off: false,
            react: true,
            told: None,
            draft: None,
            motors: [80.0, 40.0],
            notice: Notice::default(),
            orders: Vec::new(),
        }
    }
}

impl Page {
    fn order(&mut self, path: &'static str, body: Value) {
        let to = Device::Controller;
        self.orders.push(Order { to, path, body });
    }

    pub fn enter(&mut self) {
        self.orbit.enter(VIEWS[TEST]);
    }

    /// How many of its buttons do something on the computer.
    pub fn changed(&self) -> usize {
        self.editor.map.spots.len()
    }

    pub fn battery(&self) -> Option<u8> {
        self.state.input.battery.level.filter(|_| self.state.connected)
    }

    /// Its motors have to stop before the program ends, and nothing can be lost.
    pub fn busy(&self) -> bool {
        self.closing + self.saving > 0
    }

    /// Nobody is looking: the controller goes back to the others, unless its buttons have functions.
    pub fn rest(&mut self) {
        self.editor.rest();
        if std::mem::take(&mut self.unsaved) {
            self.editor.lost();
        }
        self.keep();
        self.watch(false, false);
        if self.opened && !self.ended && self.failed.is_none() && !self.editor.map.spots.is_empty() {
            if self.told.take() == Some(true) {
                self.order("api/react", json!({ "on": false }));
            }
            self.order("api/check", json!({ "on": false }));
            self.trace = Trace::default();
            self.draft = None;
        } else {
            self.close();
        }
    }

    /// The program closes, and the buttons go back to normal.
    pub fn end(&mut self) {
        self.ended = true;
        self.rest();
    }

    fn close(&mut self) {
        if std::mem::take(&mut self.opened) {
            self.order(link::CLOSE, Value::Null);
            self.closing += 1;
        }
        self.state = State::default();
        self.trace = Trace::default();
        (self.failed, self.draft) = (None, None);
    }

    pub fn hear(&mut self, said: Said) {
        match said {
            Said::Map(map) => {
                self.editor.load(map);
                self.follow(self.plugged);
            }
            Said::Program(path) => self.editor.chose(path),
            Said::Live(state) if self.opened => {
                if self.section == FUNCTIONS && self.watched.0 && self.state.connected {
                    self.editor.follow(&self.state.input, &state.input);
                }
                if self.state.connected && !state.connected && !self.off {
                    self.failed = Some("O controle parou de responder".into());
                }
                self.trace.follow(&state.input.fingers, Instant::now());
                self.state = *state;
            }
            Said::Live(_) => {}
            Said::Done(link::CLOSE, _) => self.closing = self.closing.saturating_sub(1),
            Said::Done(link::OPEN, Ok(())) if self.opened => self.order("api/check", json!({ "on": true })),
            Said::Done(link::OPEN, Err(error)) if self.opened => self.failed = Some(error),
            Said::Done(link::MAP, result) => {
                self.saving = self.saving.saturating_sub(1);
                self.unsaved = result.is_err();
                if let Err(error) = result {
                    self.notice.say(error, false);
                }
            }
            Said::Done("api/off", Ok(())) => self.notice.say("Controle desligado", true),
            Said::Done(path, Err(error)) => {
                if path == "api/off" {
                    (self.off, self.opened) = (false, false); // opens again
                }
                self.notice.say(error, false);
            }
            Said::Done(..) => {}
        }
    }

    /// The controller comes and goes. With functions in its buttons, it is opened without anybody looking.
    pub fn follow(&mut self, plugged: bool) {
        self.plugged = plugged;
        if !plugged {
            if std::mem::take(&mut self.opened) {
                self.state = State::default();
            }
            (self.failed, self.off) = (None, false);
        } else if !self.opened && !self.ended && (self.watched.0 || !self.editor.map.spots.is_empty()) {
            (self.opened, self.told) = (true, None);
            self.order(link::OPEN, Value::Null);
        }
    }

    fn watch(&mut self, seen: bool, front: bool) {
        let before = std::mem::replace(&mut self.watched, (seen, front));
        if before == (seen, front) {
            return;
        }
        self.order("api/watch", json!({ "seen": seen, "front": front }));
        if seen && !before.0 && self.opened {
            self.order("api/check", json!({ "on": true }));
        }
    }

    fn keep_open(&mut self, plugged: bool, focused: bool) {
        if plugged {
            self.watch(true, focused);
        }
        self.follow(plugged);
        // With another program in front, light and motors are left to it.
        let react = self.react && focused;
        if self.state.connected && self.told != Some(react) {
            self.told = Some(react);
            self.order("api/react", json!({ "on": react }));
        }
    }

    /// `section` is the one open in the menu.
    pub fn draw(&mut self, ui: &mut Ui, sheet: Rect, section: usize, plugged: bool, accent: Color32) -> Picture {
        self.keep_open(plugged, ui.input(|input| input.focused));
        if section != self.section {
            self.section = section;
            self.editor.rest();
            self.orbit.leave(ui.input(|input| input.time));
        }
        let scale = ui.ctx().pixels_per_point();
        let split = sheet.bottom() - BELOW[section];
        let area = match section {
            FUNCTIONS => buttons::scene(sheet),
            _ => Rect::from_min_max(sheet.min + vec2(EDGE, 64.0), pos2(sheet.right() - EDGE, split)),
        };
        let area = area.round_to_pixels(scale);
        let p = ui.painter().with_clip_rect(sheet);
        stage::place(&p, area, 0);
        heading(&p, sheet, SECTIONS[section].0, SECTIONS[section].1);
        let stage = ui.interact(area, Id::new("controller"), Sense::click_and_drag());
        self.orbit.follow(ui, &stage, 1.5, VIEWS[section]);
        if stage.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        } else if stage.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
        }

        let model = self
            .model
            .get_or_insert_with(|| Rc::new(Model::new(FILE).expect("controller.glb")))
            .clone();
        let input = self.state.input;
        let down: [f32; BUTTONS.len()] = std::array::from_fn(|button| {
            let pressed = input.buttons >> button & 1 == 1;
            ui.ctx().animate_bool_with_time(Id::new(("down", button)), pressed, 0.05)
        });
        let triggers = [0, 1].map(|side| {
            let to = input.triggers[side] as f32 / 255.0;
            ui.ctx().animate_value_with_time(Id::new(("trigger", side)), to, 0.1)
        });
        let fit = if section == FUNCTIONS { buttons::fit(sheet) } else { 1.0 };
        let view = View {
            distance: self.orbit.distance() * fit,
            ..self.orbit.view
        };
        let mut marks = (GREEN, [0.0; BUTTONS.len()]);
        if section == TEST {
            let tested = parts::tested(&self.state);
            marks.1 = std::array::from_fn(|button| if tested[button] { parts::green(button) } else { 0.0 });
            w::arrive(ui, "controller", [0, section], |ui| self.test(ui, sheet, area, split));
        } else if section == FUNCTIONS {
            let camera = Camera::new(&view, model.middle, area.width() / area.height());
            marks = (accent, self.buttons(ui, sheet, (&stage, area), (&model, &camera), accent));
            if !ui.input(|input| input.pointer.any_down()) && !self.listening() {
                self.keep();
            }
        } else {
            p.hline(sheet.x_range().shrink(PAD), split, Stroke::new(1.0, LINE));
            let strip = Rect::from_min_max(pos2(sheet.left() + PAD, split + 10.0), sheet.max - vec2(PAD, 8.0));
            w::arrive(ui, "controller", [0, section], |ui| self.lights(ui, strip));
        }
        Picture {
            view,
            look: parts::look(&model, &self.state, down, marks, triggers, accent),
            size: [area.width(), area.height()].map(|side| (side * scale).round() as u32),
            model,
        }
    }

    fn test(&mut self, ui: &mut Ui, sheet: Rect, area: Rect, split: f32) {
        let p = ui.painter().with_clip_rect(sheet);
        let (input, check) = (self.state.input, self.state.check.clone().unwrap_or_default());
        if self.state.connected {
            let pressed = check.presses.iter().filter(|count| **count > 0).count();
            let about = format!(
                "{pressed} de {} botões  ·  {} mensagens por segundo",
                BUTTONS.len(),
                self.state.rate
            );
            p.text(
                pos2(sheet.right() - PAD, sheet.top() + 30.0),
                Align2::RIGHT_CENTER,
                about,
                text(12.5),
                DIM,
            );
        }
        let high = (area.height() * 0.4).min(150.0);
        for (side, name, x) in [(0, "L2", sheet.left() + 51.0), (1, "R2", sheet.right() - 51.0)] {
            let bar = Rect::from_min_size(pos2(x - 11.0, area.top() + 44.0), vec2(22.0, high));
            gauges::trigger(ui, bar, name, input.triggers[side]);
        }
        for (side, name, x) in [
            (0, "Analógico esquerdo", sheet.left() + 90.0),
            (1, "Analógico direito", sheet.right() - 90.0),
        ] {
            let middle = pos2(x, sheet.bottom() - 98.0);
            gauges::stick(ui, middle, name, parts::place(input.sticks[side]), &check.sticks[side]);
        }

        let strip = Rect::from_min_max(pos2(sheet.left() + 180.0, split), sheet.max - vec2(180.0, 16.0));
        let pad = Rect::from_min_size(pos2(strip.center().x - 115.0, strip.top()), vec2(230.0, 113.0));
        self.trace.draw(ui, pad, &input.fingers, check.pad);
        let line = |text: &str, color| {
            let at = pos2(strip.center().x, strip.top() + 132.0);
            p.text(at, Align2::CENTER_CENTER, text, semibold(14.0), color);
        };
        let buttons = Rect::from_center_size(pos2(strip.center().x, strip.bottom() - 16.0), vec2(strip.width().min(380.0), 32.0));
        let half = (buttons.width() - 8.0) / 2.0;
        if let Some(error) = &self.failed {
            line(error, RED);
            let again = Rect::from_center_size(buttons.center(), vec2(half, 32.0));
            if w::button_in(ui, again, "Tentar de novo", Kind::Strong) {
                (self.failed, self.opened) = (None, false);
            }
            return;
        }
        if !self.state.connected {
            line(
                if self.opened {
                    "Abrindo o controle…"
                } else {
                    "Liga o controle no Bluetooth para testar"
                },
                TEXT,
            );
            return;
        }
        if self.state.missing.is_empty() && self.state.check.is_some() {
            line("Tudo respondeu", GREEN);
        } else {
            line("Falta testar", TEXT);
            gauges::missing(&p, strip.with_min_y(strip.top() + 146.0), &self.state.missing);
        }
        let kind = if self.react { Kind::Strong } else { Kind::Plain };
        if w::button_in(ui, w::part(buttons, 0.0, half), "Controle responde", kind) {
            self.react = !self.react;
        }
        if w::button_in(ui, w::part(buttons, half + 8.0, half), "Recomeçar", Kind::Plain) {
            self.trace = Trace::default();
            self.order("api/check", json!({ "on": true }));
        }
    }

    fn lights(&mut self, ui: &mut Ui, strip: Rect) {
        if !self.state.connected {
            let about = self.failed.as_deref().unwrap_or("Liga o controle no Bluetooth para mudar a luz");
            ui.painter()
                .text(strip.center(), Align2::CENTER_CENTER, about, semibold(14.0), TEXT);
            return;
        }
        let gap = 40.0;
        let half = (strip.width() - gap) / 2.0;
        let old = self.draft.map_or(self.state.light, |(light, _)| light);
        let mut light = old;
        w::block(ui, w::part(strip, 0.0, half), "light", |ui| {
            let [r, g, b] = light.color;
            let mut color = format!("#{r:02x}{g:02x}{b:02x}");
            ui.add_space(6.0);
            w::palette(ui, &mut color);
            let [r, g, b, _] = w::color(&color).to_array();
            light.color = [r, g, b];
            if let Some(at) = w::slider(ui, "Brilho", &format!("{}%", light.brightness), light.brightness as f32 / 100.0) {
                light.brightness = (at * 100.0).round() as u8;
            }
            w::switch(ui, "Piscar", "", &mut light.blink);
        });
        if light != old {
            self.draft = Some((light, false));
            self.order("api/try", json!(light));
        }
        match self.draft {
            Some((light, false)) if !ui.input(|input| input.pointer.any_down()) => {
                self.draft = Some((light, true));
                self.order("api/light", json!(light));
            }
            Some((light, true)) if self.state.light == light => self.draft = None,
            _ => {}
        }

        let mut shake = None;
        w::block(ui, w::part(strip, half + gap, half), "motors", |ui| {
            w::switch(ui, "Controle responde", "Luz e vibração seguem teus dedos", &mut self.react);
            for (name, power) in ["Motor forte, na esquerda", "Motor fraco, na direita"].iter().zip(&mut self.motors) {
                if let Some(at) = w::slider(ui, name, &format!("{power:.0}%"), *power / 100.0) {
                    *power = (at * 100.0).round();
                }
            }
            ui.add_space(8.0);
            shake = w::buttons(ui, [("Vibrar", Kind::Strong), ("Parar", Kind::Plain)]);
        });
        if let Some(button) = shake {
            let [heavy, light] = self.motors.map(|power| (power * 2.55).round() as u8);
            let time = if button == 0 { SHAKE } else { 0 };
            self.order("api/shake", json!({ "heavy": heavy, "light": light, "time": time }));
        }
    }

    pub fn footer(&mut self, ui: &mut Ui, side: Rect) {
        let area = Rect::from_min_max(pos2(side.left() + 18.0, side.top()), side.max - vec2(18.0, 20.0));
        let button = Rect::from_min_max(pos2(area.left(), area.bottom() - 32.0), area.max);
        if self.state.connected && w::button_in(ui, button, "Desligar controle", Kind::Plain) {
            self.off = true;
            self.order("api/off", Value::Null);
        }
        if let Some((about, color)) = self.notice.now(ui) {
            let galley = ui.painter().layout(about.into(), text(12.5), color, area.width());
            let at = pos2(area.left(), button.top() - 12.0 - galley.size().y);
            ui.painter().galley(at, galley, color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use umbra_controller::check::Check;
    use umbra_controller::protocol::Input;

    fn frame(page: &mut Page, section: usize, plugged: bool, focused: bool) -> Picture {
        let egui = egui::Context::default();
        fonts(&egui).unwrap();
        let sheet = Rect::from_min_size(pos2(8.0, 40.0), vec2(984.0, 692.0));
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1180.0, 740.0))),
            focused,
            ..Default::default()
        };
        let mut picture = None;
        let _ = egui.run_ui(input, |ui| picture = Some(page.draw(ui, sheet, section, plugged, GREEN)));
        picture.unwrap()
    }

    fn paths(page: &mut Page) -> Vec<&'static str> {
        page.orders.drain(..).map(|order| order.path).collect()
    }

    fn connected(input: Input) -> Box<State> {
        Box::new(State {
            connected: true,
            input,
            check: Some(Check::default()),
            ..Default::default()
        })
    }

    #[test]
    fn the_controller_is_opened_once_and_given_back() {
        let mut page = Page::default();
        frame(&mut page, TEST, false, true);
        assert!(paths(&mut page).is_empty());
        frame(&mut page, TEST, true, true);
        frame(&mut page, TEST, true, true);
        assert_eq!(paths(&mut page), ["api/watch", link::OPEN]);
        page.hear(Said::Done(link::OPEN, Ok(())));
        page.hear(Said::Live(connected(Input::default())));
        frame(&mut page, TEST, true, true);
        assert_eq!(paths(&mut page), ["api/check", "api/react"]);
        page.rest();
        assert_eq!((paths(&mut page), page.busy()), (vec!["api/watch", link::CLOSE], true));
        page.hear(Said::Done(link::CLOSE, Ok(())));
        assert!(!page.busy());
    }

    #[test]
    fn another_program_in_front_gets_the_light_and_the_motors() {
        let mut page = Page::default();
        frame(&mut page, TEST, true, true);
        page.hear(Said::Live(connected(Input::default())));
        frame(&mut page, TEST, true, true);
        page.orders.clear();
        frame(&mut page, TEST, true, false);
        let last = page.orders.last().unwrap();
        assert_eq!((last.path, &last.body["on"]), ("api/react", &json!(false)));
    }

    /// Functions are asked for in the background, stay when nobody looks, and end with the program.
    #[test]
    fn functions_keep_the_controller_until_the_program_closes() {
        let mut page = Page::default();
        page.follow(true);
        assert!(paths(&mut page).is_empty());
        let mut map = umbra_controller::map::Map::default();
        let action = umbra_controller::map::Action::Off;
        let when = Default::default();
        map.set(12, Some(umbra_controller::map::Spot { when, action }));
        page.hear(Said::Map(map));
        assert_eq!(paths(&mut page), [link::OPEN]);
        page.hear(Said::Live(connected(Input::default())));

        frame(&mut page, FUNCTIONS, true, true);
        assert_eq!(paths(&mut page), ["api/watch", "api/check", "api/react"]);
        page.rest();
        assert_eq!(paths(&mut page), ["api/watch", "api/react", "api/check"]);
        assert!(!page.busy() && page.battery().is_none() && page.opened);

        page.follow(false);
        page.follow(true);
        assert_eq!(paths(&mut page), [link::OPEN]);
        page.end();
        assert_eq!((paths(&mut page), page.busy()), (vec![link::CLOSE], true));
        page.follow(true);
        assert!(paths(&mut page).is_empty());
    }

    #[test]
    fn a_change_is_saved_once_and_before_the_end() {
        let mut page = Page::default();
        frame(&mut page, FUNCTIONS, false, true);
        page.orders.clear();
        page.editor.map.set(
            5,
            Some(umbra_controller::map::Spot {
                when: Default::default(),
                action: umbra_controller::map::Action::Off,
            }),
        );
        frame(&mut page, FUNCTIONS, false, true);
        frame(&mut page, FUNCTIONS, false, true);
        assert_eq!((paths(&mut page), page.busy()), (vec![link::MAP], true));
        page.hear(Said::Done(link::MAP, Ok(())));
        assert!(!page.busy());
        page.editor.map.set(5, None);
        page.end();
        assert_eq!((paths(&mut page), page.busy()), (vec![link::MAP], true));

        page.hear(Said::Done(link::MAP, Err("disco cheio".into())));
        frame(&mut page, FUNCTIONS, false, true);
        assert!(paths(&mut page).is_empty()); // not in a loop
        page.end();
        assert_eq!((paths(&mut page), page.busy()), (vec![link::MAP], true));
        page.hear(Said::Done(link::MAP, Ok(())));
        page.end();
        assert!(paths(&mut page).is_empty());
    }

    #[test]
    fn a_controller_that_stops_answering_is_not_opened_in_a_loop() {
        let mut page = Page::default();
        frame(&mut page, TEST, true, true);
        page.hear(Said::Live(connected(Input::default())));
        page.orders.clear();
        page.hear(Said::Live(Box::default()));
        frame(&mut page, TEST, true, true);
        assert!(page.failed.is_some() && page.orders.is_empty());
        frame(&mut page, TEST, false, true);
        frame(&mut page, TEST, true, true);
        assert_eq!(paths(&mut page), [link::OPEN]);
    }

    #[test]
    fn everything_in_the_hands_moves_together() {
        let mut page = Page::default();
        frame(&mut page, TEST, true, true);
        page.hear(Said::Live(connected(Input {
            buttons: 1 << 5 | 1 << 10,
            sticks: [[255, 128], [128, 0]],
            triggers: [255, 0],
            fingers: [Some([960, 471]), None],
            ..Default::default()
        })));
        let look = frame(&mut page, TEST, true, true).look;
        let model = page.model.clone().unwrap();
        let part = |name| model.part(name).unwrap();
        assert!(look.sunk.iter().any(|(sunk, _)| *sunk == part("button_a")));
        assert!(look.sunk.iter().any(|(sunk, _)| *sunk == part("symbol_a")));
        let lean = |name| look.leans.iter().find(|lean| lean.part == part(name)).unwrap().by;
        assert!(lean("stick_left")[2] < 0.0 && lean("stick_right")[0] < 0.0 && lean("trigger_left")[0] < 0.0);
        assert!(look.tilt[0] > 0.0);
        frame(&mut page, 2, true, true);
        page.rest();
        assert_eq!(frame(&mut page, TEST, false, true).look.tilt, [0.0; 3]);
    }

    #[test]
    fn what_answered_turns_green() {
        let mut state = connected(Input::default());
        state.missing = vec!["l2-travel", "cross"];
        let tested = parts::tested(&state);
        assert!(!tested[5] && !tested[10] && tested[11] && tested[14]);
        state.check = None;
        assert!(!parts::tested(&state)[11]);
    }
}
