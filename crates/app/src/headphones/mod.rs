//! The headphones page: the sound around the model, and what the presses do beside it.
mod curve;
pub mod link;

use std::rc::Rc;

use egui::emath::GuiRounding;
use egui::{Align2, Color32, CursorIcon, Id, Key, Painter, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use serde_json::{Value, json};
use umbra_gfx::{Look, Model, Tint, View, narrowed};
use umbra_headphones::State;
use umbra_headphones::protocol::{Change, Equalizer, LIMIT, NAME_LIMIT, OWN, Settings};

use crate::devices::{Device, Order};
use crate::dialog::Notice;
use crate::stage::{self, Orbit, Picture};
use crate::theme::*;
use crate::ui::heading;
use crate::widgets::{self as w, Kind};
use curve::signed;
use link::Said;

const FILE: &[u8] = include_bytes!("../../models/headphones.glb");

const SOUND: usize = 0;
const SECTIONS: [(&str, &str); 2] = [
    ("Som", "Muda na hora no fone"),
    ("Botões e nome", "O que cada toque faz e como o fone aparece"),
];
/// From the front, and from the side of the buttons.
const VIEWS: [View; 2] = [view(0.0, 1.3, 54.0), view(0.95, 1.4, 40.0)];
/// The part that is lit in each section.
const LIT: [&str; 2] = ["anc", "volume"];

/// In the order of the program of the brand. The numbers are from the chip.
const PRESETS: [(u8, &str); 7] = [
    (0, "Normal"),
    (2, "Dance"),
    (3, "Clássica"),
    (1, "Rock"),
    (4, "Jazz"),
    (5, "Blues"),
    (OWN, "Meu"),
];
const PRESSES: [&str; 2] = ["Um toque", "Dois toques"];
const DOES: [(u8, &str); 8] = [
    (5, "Tocar e pausar"),
    (4, "Próxima música"),
    (3, "Música anterior"),
    (9, "Volume mais"),
    (10, "Volume menos"),
    (12, "Assistente de voz"),
    (255, "Cancelamento de ruído"),
    (13, "Modo jogo"),
];

const TILE: egui::Vec2 = vec2(212.0, 96.0);
const PRESS: egui::Vec2 = vec2(172.0, 56.0);

/// How much further the camera goes so the model fits in any window as it does in the usual one. The views
/// are for pictures of `usual` width over height, and `room` is the width that is free for the model.
fn fit(area: Rect, room: f32, wide: f32, usual: f32) -> f32 {
    let missing = (wide * area.height() / room).max(1.0);
    narrowed(area.aspect_ratio()) / narrowed(usual) * missing
}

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
    /// The headphones were asked for, and are only given back when the page closes.
    opened: bool,
    /// How many times they are still being given back.
    closing: usize,
    failed: Option<String>,
    /// What was sent and did not come back yet, from the oldest.
    sent: Vec<Change>,
    /// What is still being dragged.
    draft: Option<Change>,
    /// One press or two.
    press: usize,
    /// The name being typed.
    name: Option<String>,
    notice: Notice,
    pub orders: Vec<Order>,
}

impl Default for Page {
    fn default() -> Self {
        Self {
            model: None,
            orbit: Orbit::new(VIEWS[SOUND]),
            section: SOUND,
            state: State::default(),
            opened: false,
            closing: 0,
            failed: None,
            sent: Vec::new(),
            draft: None,
            press: 0,
            name: None,
            notice: Notice::default(),
            orders: Vec::new(),
        }
    }
}

/// Something to turn on and off, as a card. Says when it is clicked.
fn tile(ui: &mut Ui, area: Rect, glyph: &str, name: &str, on: bool) -> bool {
    let response = ui.interact(area, Id::new(name), Sense::click());
    let (p, accent) = (ui.painter().clone(), w::tint(ui));
    let lit = ui.animate_bool_with_time(response.id.with("on"), on, 0.14);
    let fill = CARD.lerp_to_gamma(CARD_HOVER, w::hover(ui, &response));
    let border = Stroke::new(1.0, BORDER.lerp_to_gamma(accent.gamma_multiply(0.55), lit));
    p.rect(area, 12, fill, border, StrokeKind::Inside);
    let middle = area.min + vec2(18.0, 26.0);
    p.text(middle, Align2::LEFT_CENTER, glyph, icon(20.0), DIM.lerp_to_gamma(accent, lit));
    let left = |up: f32| pos2(area.left() + 18.0, area.bottom() - up);
    p.text(left(37.0), Align2::LEFT_CENTER, name, semibold(14.0), TEXT);
    let about = if on { "Ligado" } else { "Desligado" };
    p.text(left(18.0), Align2::LEFT_CENTER, about, text(12.5), DIM);
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let place = Rect::from_min_max(area.min + vec2(0.0, 14.0), pos2(area.right() - 16.0, area.top() + 38.0));
    w::switch_in(ui, place, on, true) || response.clicked()
}

/// A slider in a card of its own. Gives the new value while it is held.
fn tone(ui: &mut Ui, area: Rect, name: &str, value: i8) -> Option<i8> {
    ui.painter().rect(area, 12, CARD, Stroke::new(1.0, BORDER), StrokeKind::Inside);
    let inside = area.shrink2(vec2(18.0, 20.0));
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(inside).id_salt(name));
    let span = f32::from(LIMIT);
    let at = w::slider(&mut ui, name, &signed(value), (f32::from(value) / span + 1.0) / 2.0)?;
    Some(((at * 2.0 - 1.0) * span).round() as i8)
}

/// A way of pressing, and what it does now.
fn press(ui: &mut Ui, area: Rect, name: &str, now: &str, on: bool) -> bool {
    let response = ui.interact(area, Id::new(name), Sense::click());
    let (p, accent) = (ui.painter(), w::tint(ui));
    let lit = ui.animate_bool_with_time(response.id.with("on"), on, 0.14);
    let idle = CARD.lerp_to_gamma(CARD_HOVER, w::hover(ui, &response));
    let fill = idle.lerp_to_gamma(accent.gamma_multiply(0.14), lit);
    p.rect(
        area,
        9,
        fill,
        Stroke::new(1.0, BORDER.lerp_to_gamma(accent, lit)),
        StrokeKind::Inside,
    );
    p.text(area.min + vec2(14.0, 19.0), Align2::LEFT_CENTER, name, semibold(13.5), TEXT);
    let color = DIM.lerp_to_gamma(accent, lit);
    p.text(area.min + vec2(14.0, 39.0), Align2::LEFT_CENTER, now, text(12.5), color);
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response.clicked()
}

impl Page {
    fn order(&mut self, path: &'static str, body: Value) {
        let to = Device::Headphones;
        self.orders.push(Order { to, path, body });
    }

    fn send(&mut self, change: Change) {
        self.order(link::CHANGE, json!(change));
        self.sent.push(change);
    }

    /// As they will be when everything that was asked is done.
    fn settings(&self) -> Option<Settings> {
        let mut settings = self.state.settings.clone().filter(|_| self.state.connected)?;
        self.sent.iter().chain(&self.draft).for_each(|change| change.put(&mut settings));
        Some(settings)
    }

    pub fn battery(&self) -> Option<u8> {
        self.state.battery.filter(|_| self.state.connected)
    }

    /// The last changes have to arrive before the program ends.
    pub fn busy(&self) -> bool {
        self.closing > 0
    }

    pub fn enter(&mut self) {
        self.orbit.enter(VIEWS[SOUND]);
    }

    /// Nobody is looking: the headphones go back to the others.
    pub fn rest(&mut self) {
        if std::mem::take(&mut self.opened) {
            self.order(link::CLOSE, Value::Null);
            self.closing += 1;
        }
        self.forget();
    }

    fn forget(&mut self) {
        self.state = State::default();
        self.sent.clear();
        (self.failed, self.draft, self.name) = (None, None, None);
    }

    pub fn hear(&mut self, said: Said) {
        match said {
            Said::Done(link::CLOSE, _) => self.closing = self.closing.saturating_sub(1),
            // From before the last time the page was closed.
            _ if self.closing > 0 || !self.opened => {}
            Said::Live(state) => {
                if self.state.connected && !state.connected {
                    self.forget();
                    self.failed = Some("O fone parou de responder".into());
                }
                self.state = *state;
            }
            Said::Done(link::CHANGE, result) if !self.sent.is_empty() => match (self.sent.remove(0), result) {
                (_, Err(error)) => self.notice.say(error, false),
                (Change::Name(_), Ok(())) => self.notice.say("Nome salvo no fone", true),
                _ => {}
            },
            Said::Done(link::OPEN, Err(error)) => self.failed = Some(error),
            Said::Done(..) => {}
        }
    }

    fn keep_open(&mut self, plugged: bool) {
        if !plugged {
            if std::mem::take(&mut self.opened) {
                self.forget();
            }
            self.failed = None;
        } else if !self.opened {
            self.opened = true;
            self.order(link::OPEN, Value::Null);
        }
    }

    /// `section` is the one open in the menu.
    pub fn draw(&mut self, ui: &mut Ui, sheet: Rect, section: usize, plugged: bool, accent: Color32) -> Picture {
        self.keep_open(plugged);
        if section != self.section {
            self.section = section;
            self.orbit.leave(ui.input(|input| input.time));
        }
        let scale = ui.ctx().pixels_per_point();
        // What is under the model, or beside it.
        let below = sheet.bottom() - 286.0_f32.min(sheet.height() - 290.0);
        let beside = sheet.right() - 356.0_f32.min(sheet.width() * 0.42);
        let area = if section == SOUND {
            Rect::from_min_max(sheet.min + vec2(EDGE, 20.0), pos2(sheet.right() - EDGE, below - 4.0))
        } else {
            Rect::from_min_max(sheet.min + vec2(196.0, 64.0), pos2(beside - EDGE, sheet.bottom() - EDGE))
        };
        let area = area.round_to_pixels(scale);
        let fit = if section == SOUND {
            fit(area, area.width() - 2.0 * (TILE.x + PAD), 0.77, 2.5)
        } else {
            fit(area, area.width(), 0.68, 0.68)
        };
        let p = ui.painter().with_clip_rect(sheet);
        stage::place(&p, area, 0);
        heading(&p, sheet, SECTIONS[section].0, SECTIONS[section].1);
        let stage = ui.interact(area, Id::new("headphones"), Sense::click_and_drag());
        self.orbit.follow(ui, &stage, 1.5, VIEWS[section]);
        if stage.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        } else if stage.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
        }

        let settings = self.settings();
        let model = self
            .model
            .get_or_insert_with(|| Rc::new(Model::new(FILE).expect("headphones.glb")))
            .clone();
        let lit = settings.as_ref().is_some_and(|settings| section != SOUND || settings.noise);
        let tints = [0, 1].into_iter().filter_map(|i| {
            let shown = ui.ctx().animate_bool_with_time(Id::new(LIT[i]), lit && i == section, 0.2);
            (shown > 0.0).then(|| Tint {
                part: model.part(LIT[i]).unwrap_or_else(|| panic!("headphones.glb: {}", LIT[i])),
                color: [accent.r(), accent.g(), accent.b()],
                amount: 0.9 * shown,
            })
        });
        let look = Look {
            tints: tints.collect(),
            ..Default::default()
        };
        let options = if section == SOUND {
            p.hline(sheet.x_range().shrink(PAD), below, Stroke::new(1.0, LINE));
            Rect::from_min_max(pos2(sheet.left() + PAD, below), sheet.max - vec2(PAD, 12.0))
        } else {
            p.vline(beside, sheet.y_range().shrink(26.0), Stroke::new(1.0, LINE));
            Rect::from_min_max(pos2(beside + 26.0, sheet.top() + 16.0), sheet.max - vec2(PAD, 14.0))
        };
        w::arrive(ui, "headphones", [0, section], |ui| match settings {
            None => self.waiting(ui, options),
            Some(settings) if section == SOUND => self.sound(ui, sheet, options, &settings),
            Some(settings) => self.presses(ui, pos2(sheet.left() + PAD, area.center().y), options, &settings),
        });
        // It goes to the headphones when the person lets go.
        if !ui.input(|input| input.pointer.any_down())
            && let Some(change) = self.draft.take()
        {
            self.send(change);
        }
        Picture {
            view: View {
                distance: self.orbit.distance() * fit,
                ..self.orbit.view
            },
            look,
            size: [area.width(), area.height()].map(|side| (side * scale).round() as u32),
            model,
        }
    }

    /// Why there is nothing to change yet.
    fn waiting(&mut self, ui: &mut Ui, area: Rect) {
        let about = match &self.failed {
            Some(error) => error,
            None if self.opened => "Abrindo o fone…",
            None => "Conecta o fone no Bluetooth para mudar",
        };
        let color = if self.failed.is_some() { RED } else { TEXT };
        let p: &Painter = ui.painter();
        let at = area.center() - vec2(0.0, 20.0);
        p.text(at, Align2::CENTER_CENTER, about, semibold(14.0), color);
        let again = Rect::from_center_size(at + vec2(0.0, 40.0), vec2(180.0, 32.0));
        if self.failed.is_some() && w::button_in(ui, again, "Tentar de novo", Kind::Strong) {
            self.failed = None;
            self.order(link::OPEN, Value::Null);
        }
    }

    fn sound(&mut self, ui: &mut Ui, sheet: Rect, strip: Rect, settings: &Settings) {
        // Lower than the title, and with the same room for both rows in a small window.
        let top = sheet.top() + 112.0_f32.min(strip.top() - sheet.top() - 2.0 * TILE.y - 22.0);
        let place = |x: f32, row: f32| Rect::from_min_size(pos2(x, top + (TILE.y + 14.0) * row), TILE);
        let (left, right) = (strip.left(), strip.right() - TILE.x);
        if tile(ui, place(left, 0.0), "\u{E7F6}", "Cancelamento de ruído", settings.noise) {
            self.send(Change::Noise(!settings.noise));
        }
        if tile(ui, place(left, 1.0), "\u{E7FC}", "Modo jogo", settings.game) {
            self.send(Change::Game(!settings.game));
        }
        for (i, name) in ["Graves", "Agudos"].into_iter().enumerate() {
            if let Some(value) = tone(ui, place(right, i as f32), name, settings.tone[i]) {
                let mut tone = settings.tone;
                tone[i] = value;
                self.draft = Some(Change::Tone(tone));
            }
        }

        let title = strip.min + vec2(0.0, 32.0);
        ui.painter().text(title, Align2::LEFT_CENTER, "Equalizador", semibold(15.0), TEXT);
        let line = Rect::from_min_size(pos2(strip.right() - 407.0, strip.top() + 17.0), vec2(407.0 + PAD, 33.0));
        let mut chips = ui.new_child(egui::UiBuilder::new().max_rect(line).id_salt("presets"));
        let on = |i: usize| PRESETS[i].0 == settings.equalizer.preset;
        let chosen = w::chips(&mut chips, PRESETS.iter().map(|(_, name)| *name), on);
        if let Some(preset) = chosen.map(|i| PRESETS[i].0)
            && let Some(known) = settings.presets.iter().find(|known| known.preset == preset)
        {
            self.send(Change::Equalizer(*known));
        }
        let place = Rect::from_min_max(strip.min + vec2(-8.0, 62.0), strip.max + vec2(8.0, 0.0));
        if let Some((band, gain)) = curve::draw(ui, place, &settings.equalizer.gains, &settings.bands) {
            let mut gains = settings.equalizer.gains;
            gains[band] = gain;
            self.draft = Some(Change::Equalizer(Equalizer { preset: OWN, gains }));
        }
    }

    /// `middle` is the left of the model, half way down.
    fn presses(&mut self, ui: &mut Ui, middle: egui::Pos2, column: Rect, settings: &Settings) {
        for (i, name) in PRESSES.into_iter().enumerate() {
            let at = middle + vec2(0.0, (PRESS.y + 12.0) * (i as f32 - 1.0) + 6.0);
            let now = DOES.iter().find(|(does, _)| *does == settings.presses[i]);
            let now = now.map_or("Outra função", |(_, name)| name);
            if press(ui, Rect::from_min_size(at, PRESS), name, now, self.press == i) {
                self.press = i;
            }
        }
        let mut change = None;
        w::block(ui, column, "presses", |ui| {
            w::group(ui, "Nome do fone");
            let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
            let line = line.with_max_y(line.top() + 32.0);
            let name = self.name.get_or_insert_with(|| settings.name.clone());
            let field = w::field_in(ui, w::part(line, 0.0, line.width() - 128.0), name, NAME_LIMIT);
            let wanted = Change::Name(name.trim().into());
            let good = wanted.order(settings).is_ok() && name.trim() != settings.name;
            let enter = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
            let kind = if good { Kind::Strong } else { Kind::Disabled };
            if w::button_in(ui, w::part(line, line.width() - 120.0, 120.0), "Salvar nome", kind) || enter && good {
                change = Some(wanted);
            }
            w::note(ui, "Muda quando o fone conectar de novo");
            let (title, _) = ui.allocate_exact_size(vec2(ui.available_width(), 58.0), Sense::hover());
            let at = pos2(title.left(), title.bottom() - 10.0);
            ui.painter()
                .text(at, Align2::LEFT_CENTER, PRESSES[self.press], semibold(17.0), TEXT);
            w::group(ui, "O que faz");
            for (does, name) in DOES {
                let on = settings.presses[self.press] == does;
                if w::row(ui, name, "", if on { w::CHECK } else { "" }) && !on {
                    change = Some(Change::Press(self.press as u8 + 1, does));
                }
            }
        });
        if let Some(change) = change {
            self.send(change);
        }
    }

    pub fn footer(&mut self, ui: &mut Ui, side: Rect) {
        let area = Rect::from_min_max(pos2(side.left() + 18.0, side.top()), side.max - vec2(18.0, 20.0));
        if let Some((about, color)) = self.notice.now(ui) {
            let galley = ui.painter().layout(about.into(), text(12.5), color, area.width());
            let at = pos2(area.left(), area.bottom() - galley.size().y);
            ui.painter().galley(at, galley, color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, Event, PointerButton, Pos2, RawInput};
    use umbra_headphones::protocol::DOES as KNOWN;

    const USUAL: egui::Vec2 = vec2(984.0, 692.0);
    const SMALLEST: egui::Vec2 = vec2(704.0, 552.0);
    // Where things are in the usual window.
    const NOISE: Pos2 = pos2(140.0, 190.0);
    const GAME: Pos2 = pos2(140.0, 300.0);
    const ROCK: Pos2 = pos2(790.0, 479.0);

    struct Bench {
        egui: Context,
        page: Page,
        section: usize,
        size: egui::Vec2,
        plugged: bool,
    }

    impl Bench {
        fn new() -> Self {
            let egui = Context::default();
            fonts(&egui).unwrap();
            style(&egui, GREEN);
            Self {
                egui,
                page: Page::default(),
                section: SOUND,
                size: USUAL,
                plugged: true,
            }
        }

        /// Open and already read.
        fn ready(section: usize) -> Self {
            let mut bench = Self::new();
            bench.section = section;
            bench.frame(vec![]);
            assert_eq!(bench.paths(), [link::OPEN]);
            bench.page.hear(Said::Live(known()));
            bench.page.hear(Said::Done(link::OPEN, Ok(())));
            bench.frame(vec![]);
            bench
        }

        fn frame(&mut self, events: Vec<Event>) -> Picture {
            let sheet = Rect::from_min_size(pos2(8.0, 40.0), self.size);
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size + vec2(196.0, 48.0))),
                events,
                ..Default::default()
            };
            let mut picture = None;
            let _ = self.egui.run_ui(input, |ui| {
                picture = Some(self.page.draw(ui, sheet, self.section, self.plugged, GREEN));
            });
            picture.unwrap()
        }

        fn button(&mut self, pos: Pos2, pressed: bool) {
            self.frame(vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            }]);
        }

        fn click(&mut self, pos: Pos2) {
            self.frame(vec![Event::PointerMoved(pos)]);
            self.button(pos, true);
            self.button(pos, false);
        }

        fn paths(&mut self) -> Vec<&'static str> {
            self.page.orders.drain(..).map(|order| order.path).collect()
        }

        /// The only change that was sent.
        fn change(&mut self) -> Change {
            let mut orders = std::mem::take(&mut self.page.orders);
            assert_eq!((orders.len(), orders[0].path), (1, link::CHANGE), "{orders:?}");
            serde_json::from_value(orders.remove(0).body).unwrap()
        }
    }

    fn known() -> Box<State> {
        let golden: Value = serde_json::from_str(include_str!("../../../../tests/golden/headphones.json")).unwrap();
        let bytes = |name: &str| umbra_core::unhex(golden[name].as_str().unwrap()).unwrap();
        Box::new(State {
            connected: true,
            battery: Some(40),
            settings: Settings::read(&bytes("sound"), &bytes("device")),
        })
    }

    #[test]
    fn everything_on_the_screen_is_something_the_headphones_know() {
        assert_eq!(DOES.map(|(does, _)| does), KNOWN);
        let settings = known().settings.unwrap();
        for (preset, name) in PRESETS {
            assert!(settings.presets.iter().any(|known| known.preset == preset), "{name}");
        }
    }

    #[test]
    fn the_headphones_are_opened_once_and_given_back() {
        let mut bench = Bench::new();
        bench.plugged = false;
        bench.frame(vec![]);
        assert!(bench.paths().is_empty());
        let mut bench = Bench::ready(SOUND);
        assert!(bench.paths().is_empty() && bench.page.battery() == Some(40));
        bench.page.rest();
        assert_eq!((bench.paths(), bench.page.busy()), (vec![link::CLOSE], true));
        bench.page.hear(Said::Done(link::CLOSE, Ok(())));
        assert!(!bench.page.busy() && bench.page.battery().is_none());
    }

    #[test]
    fn a_click_shows_at_once_and_goes_once() {
        let mut bench = Bench::ready(SOUND);
        bench.click(NOISE);
        assert_eq!(bench.change(), Change::Noise(false));
        assert!(!bench.page.settings().unwrap().noise && bench.page.state.settings.as_ref().unwrap().noise);
        bench.click(GAME);
        assert_eq!(bench.change(), Change::Game(true));
        bench.click(ROCK);
        let Change::Equalizer(rock) = bench.change() else { panic!() };
        assert_eq!((rock.preset, rock.gains[3]), (1, 4));
        // The first one did not work, and the others are still on the way.
        bench.page.hear(Said::Done(link::CHANGE, Err("não deu".into())));
        let settings = bench.page.settings().unwrap();
        assert!(settings.noise && settings.game && settings.equalizer == rock);
        assert!(bench.paths().is_empty());
    }

    #[test]
    fn what_is_dragged_goes_when_the_person_lets_go() {
        let mut bench = Bench::ready(SOUND);
        // The first band goes to the top, and the bass to its end.
        for (from, to) in [(pos2(105.0, 600.0), pos2(105.0, 400.0)), (pos2(860.0, 212.0), pos2(1100.0, 212.0))] {
            bench.frame(vec![Event::PointerMoved(from)]);
            bench.button(from, true);
            for step in 0..=10 {
                bench.frame(vec![Event::PointerMoved(from.lerp(to, step as f32 / 10.0))]);
            }
            assert!(bench.page.orders.is_empty());
            bench.button(to, false);
            match bench.change() {
                Change::Equalizer(own) => assert_eq!((own.preset, own.gains[..3].to_vec()), (OWN, vec![6, 2, -2])),
                change => assert_eq!(change, Change::Tone([6, 0])),
            }
        }
    }

    #[test]
    fn each_press_takes_its_own_function() {
        let mut bench = Bench::ready(1);
        let next = pos2(800.0, 306.0);
        bench.click(next);
        assert_eq!(bench.change(), Change::Press(1, 4));
        bench.click(pos2(120.0, 460.0)); // "Dois toques"
        assert_eq!(bench.page.press, 1);
        bench.click(next);
        assert_eq!(bench.change(), Change::Press(2, 4));
        bench.click(next);
        assert!(bench.paths().is_empty()); // it is already like that
        assert_eq!(bench.page.settings().unwrap().presses, [4, 4]);
    }

    #[test]
    fn the_name_only_goes_when_it_is_another() {
        let mut bench = Bench::ready(1);
        let save = pos2(906.0, 114.0);
        bench.click(save);
        assert!(bench.paths().is_empty());
        for (name, goes) in [("  ", false), ("ééééééééééééééé", false), (" Meu fone ", true)] {
            bench.page.name = Some(name.into());
            bench.click(save);
            assert_eq!(!bench.page.orders.is_empty(), goes, "{name}");
        }
        assert_eq!(bench.change(), Change::Name("Meu fone".into()));
    }

    #[test]
    fn answers_from_before_the_page_closed_are_ignored() {
        let mut bench = Bench::ready(SOUND);
        bench.click(NOISE);
        bench.page.rest();
        bench.frame(vec![]);
        assert_eq!(bench.paths(), [link::CHANGE, link::CLOSE, link::OPEN]);
        bench.click(GAME); // nothing is known yet
        for said in [
            Said::Live(known()),
            Said::Done(link::CHANGE, Err("velho".into())),
            Said::Live(Box::default()),
            Said::Done(link::CLOSE, Ok(())),
        ] {
            bench.page.hear(said);
        }
        assert!(bench.page.settings().is_none() && bench.page.failed.is_none());
        bench.page.hear(Said::Live(known()));
        assert!(bench.page.settings().unwrap().noise);
    }

    #[test]
    fn headphones_that_stop_answering_wait_for_the_person() {
        let mut bench = Bench::ready(SOUND);
        bench.click(NOISE);
        bench.page.orders.clear();
        bench.page.hear(Said::Live(Box::default()));
        bench.page.hear(Said::Done(link::CHANGE, Err("caiu".into())));
        bench.frame(vec![]);
        assert!(bench.page.failed.is_some() && bench.page.orders.is_empty());
        bench.click(pos2(500.0, 603.0)); // "Tentar de novo"
        assert_eq!(bench.paths(), [link::OPEN]);
        assert!(bench.page.failed.is_none());
    }

    #[test]
    fn the_model_is_never_cut() {
        for section in [SOUND, 1] {
            for size in [USUAL, SMALLEST, vec2(2364.0, 1344.0), vec2(1084.0, 1352.0), vec2(1700.0, 552.0)] {
                let mut bench = Bench::ready(section);
                bench.size = size;
                let picture = bench.frame(vec![]);
                let aspect = picture.size[0] as f32 / picture.size[1] as f32;
                let camera = umbra_gfx::Camera::new(&picture.view, picture.model.middle, aspect);
                for corner in 0..8 {
                    let end = |bit: i32, low: f32, high: f32| if corner >> bit & 1 == 1 { high } else { low };
                    // The headphones themselves, a little inside of the box around them.
                    let at = camera.project([end(0, -7.0, 7.0), end(1, 0.5, 19.5), end(2, -2.5, 2.5)]);
                    assert!(at.iter().all(|part| (0.0..=1.0).contains(part)), "{section} {size:?} {at:?}");
                }
            }
        }
    }

    #[test]
    fn every_section_draws_in_the_smallest_window() {
        for section in [SOUND, 1] {
            let mut bench = Bench::ready(section);
            bench.size = SMALLEST;
            let picture = bench.frame(vec![]);
            assert!(picture.size.iter().all(|side| *side > 150), "{:?}", picture.size);
            bench.plugged = false;
            bench.frame(vec![]);
            assert!(bench.paths().is_empty() && bench.page.settings().is_none());
        }
    }
}
