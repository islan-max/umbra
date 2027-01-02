//! Everything on the screen.
use std::time::Instant;

use egui::{Align2, Color32, CornerRadius, Id, Painter, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2};

use crate::controller;
use crate::devices::{self, Answer, Light, News, Order, Status};
use crate::earbuds;
use crate::headphones;
use crate::home::{Looks, Shortcut, home};
use crate::keyboard;
use crate::mouse;
use crate::portraits::Portraits;
use crate::stage::Shown;
use crate::steps::Press;
use crate::theme::*;
use crate::widgets::{hover, next_shape, shift, still, tint};

pub struct Device {
    pub kind: &'static str,
    pub name: &'static str,
    icon: &'static str,
    pub sections: &'static [(&'static str, &'static str)],
}

pub const DEVICES: [Device; 5] = [
    Device {
        kind: "Mouse",
        name: "Attack Shark V6",
        icon: "\u{E962}",
        sections: &[
            ("Botões", "\u{E7C9}"),
            ("DPI", "\u{F272}"),
            ("Desempenho", "\u{E945}"),
            ("Energia", "\u{E83F}"),
            ("Macros", "\u{E768}"),
            ("Perfis", "\u{E77B}"),
        ],
    },
    Device {
        kind: "Keyboard",
        name: "Pichau VirgoPro",
        icon: "\u{E765}",
        sections: &[
            ("Teclas", "\u{E92E}"),
            ("Sensibilidade", "\u{E9E9}"),
            ("Avançadas", "\u{E945}"),
            ("Macros", "\u{E768}"),
            ("Luzes", "\u{E706}"),
            ("Ajustes", "\u{E713}"),
        ],
    },
    Device {
        kind: "Controller",
        name: "PS4 Controller",
        icon: "\u{E7FC}",
        sections: &[("Teste", "\u{E9D9}"), ("Botões", "\u{E7C9}"), ("Luz e vibração", "\u{E706}")],
    },
    Device {
        kind: "Headphones",
        name: "Havit H612BT Pro",
        icon: "\u{E7F6}",
        sections: &[("Som", "\u{E767}"), ("Botões e nome", "\u{E7C9}")],
    },
    Device {
        kind: "Earbuds",
        name: "Kaidi KNC-4226",
        icon: "\u{F4C0}",
        sections: &[],
    },
];

const MOUSE: usize = 0;
const KEYBOARD: usize = 1;
const CONTROLLER: usize = 2;
const HEADPHONES: usize = 3;
const EARBUDS: usize = 4;

/// How long a page takes to leave and the next one to come, in seconds.
const LEAVE: f64 = 0.09;
const COME: f64 = 0.28;

/// A page comes in only after its first picture, that takes longer than the others.
#[derive(Clone, Copy, PartialEq)]
enum Coming {
    First,
    Second,
    Since(f64),
}

pub struct State {
    /// `None` is the first screen.
    device: Option<usize>,
    section: usize,
    /// Where the person is going, and since when.
    next: Option<(f64, Option<usize>, usize)>,
    coming: Coming,
    /// It comes from below or from above, as in the menu.
    upwards: bool,
    /// The pages change at once, which is easier to test.
    instant: bool,
    portraits: Portraits,
    news: News,
    pub accent: Color32,
    mouse: mouse::Page,
    pub keyboard: keyboard::Page,
    pub controller: controller::Page,
    headphones: headphones::Page,
    earbuds: earbuds::Page,
    /// The 3D model that goes on the screen, if there is one.
    pub picture: Option<Shown>,
}

impl State {
    pub fn new() -> Self {
        Self {
            device: None,
            section: 0,
            next: None,
            coming: Coming::First,
            upwards: true,
            instant: cfg!(test),
            portraits: Portraits::default(),
            news: News::default(),
            accent: accent(),
            mouse: mouse::Page::default(),
            keyboard: keyboard::Page::default(),
            controller: controller::Page::default(),
            headphones: headphones::Page::default(),
            earbuds: earbuds::Page::default(),
            picture: None,
        }
    }

    fn open(&mut self, device: Option<usize>, section: usize) {
        let place = |device: Option<usize>| device.map_or(0, |device| device + 1);
        self.upwards = place(device) >= place(self.device);
        (self.device, self.section, self.next, self.coming) = (device, section, None, Coming::First);
        self.mouse.edit.rest();
        self.keyboard.open();
        self.controller.rest();
        self.headphones.rest();
        match device {
            None => {}
            Some(MOUSE) => self.mouse.enter(),
            Some(CONTROLLER) => self.controller.enter(),
            Some(HEADPHONES) => self.headphones.enter(),
            Some(EARBUDS) => self.earbuds.enter(),
            Some(_) => {}
        }
        if device.is_some() {
            self.portraits = Portraits::default();
        }
    }

    /// Opens a page once the one on the screen has left.
    fn go(&mut self, ui: &Ui, device: Option<usize>, section: usize) {
        if device == self.device || still(ui) || self.instant {
            self.open(device, section);
        } else {
            self.next = Some((ui.input(|input| input.time), device, section));
            ui.ctx().request_repaint();
        }
    }

    /// How much of the page is seen now, and how far it is from its place.
    fn presence(&mut self, ui: &Ui) -> (f32, f32) {
        let now = ui.input(|input| input.time);
        if let Some((since, device, section)) = self.next {
            let left = 1.0 - ((now - since) / LEAVE) as f32;
            if left > 0.0 {
                ui.ctx().request_repaint();
                return (left, 0.0);
            }
            self.open(device, section);
        }
        if still(ui) {
            return (1.0, 0.0);
        }
        let time = match self.coming {
            Coming::First => {
                self.coming = Coming::Second;
                0.0
            }
            Coming::Second => {
                self.coming = Coming::Since(now);
                0.0
            }
            Coming::Since(since) => ((now - since) / COME).min(1.0) as f32,
        };
        if time < 1.0 {
            ui.ctx().request_repaint();
        }
        let away = (1.0 - time).powi(3);
        (1.0 - away, away * if self.upwards { 18.0 } else { -18.0 })
    }

    pub fn learn(&mut self, news: News) {
        self.keyboard.follow(news.statuses[KEYBOARD].light != Light::Off);
        self.controller.follow(news.statuses[CONTROLLER].light != Light::Off);
        self.news = news;
        self.news.statuses[CONTROLLER].battery = self.controller.battery();
        self.news.statuses[HEADPHONES].battery = self.headphones.battery();
    }

    /// What the controller says.
    pub fn hands(&mut self, said: controller::link::Said) {
        self.controller.hear(said);
        self.news.statuses[CONTROLLER].battery = self.controller.battery();
    }

    /// What the headphones say.
    pub fn ears(&mut self, said: headphones::link::Said) {
        self.headphones.hear(said);
        self.news.statuses[HEADPHONES].battery = self.headphones.battery();
    }

    /// A macro that is not saved is asked about before the program closes. Says if it can close now.
    pub fn may_close(&mut self) -> bool {
        let (device, section) = match (self.macro_unsaved(MOUSE), self.macro_unsaved(KEYBOARD)) {
            (true, _) => (MOUSE, mouse::MACROS),
            (_, true) => (KEYBOARD, keyboard::MACROS),
            _ => return true,
        };
        if (self.device, self.section) != (Some(device), section) {
            self.open(Some(device), section);
        }
        match device {
            MOUSE => self.mouse.edit.ask_to_close(),
            _ => self.keyboard.ask_to_close(),
        }
        false
    }

    /// The person said yes, and the macro is not waiting anymore.
    fn closing(&mut self) -> bool {
        std::mem::take(&mut self.mouse.edit.close) || std::mem::take(&mut self.keyboard.close)
    }

    fn macro_unsaved(&self, device: usize) -> bool {
        match device {
            MOUSE => self.mouse.edit.macro_unsaved(),
            KEYBOARD => self.keyboard.macro_unsaved(),
            _ => false,
        }
    }

    /// The program closes.
    pub fn end(&mut self) {
        self.keyboard.rest();
        self.controller.end();
        self.headphones.rest();
    }

    /// The window goes away.
    pub fn leave(&mut self) {
        self.keyboard.rest();
        self.controller.rest();
        self.headphones.rest();
    }

    pub fn answer(&mut self, answer: Answer) {
        self.mouse.edit.receive(answer, &self.news);
    }

    /// What the devices have to do.
    pub fn orders(&mut self) -> Vec<Order> {
        let mut orders = std::mem::take(&mut self.mouse.edit.orders);
        orders.append(&mut self.keyboard.orders);
        orders.append(&mut self.controller.orders);
        orders.append(&mut self.headphones.orders);
        orders
    }

    /// The keyboard is being recorded, so its keys do nothing on the screen.
    pub fn listening(&self) -> bool {
        self.mouse.edit.listening() || self.keyboard.listening() || self.controller.listening()
    }

    pub fn hear(&mut self, key: u8, down: bool) {
        let at = Instant::now();
        if self.keyboard.listening() {
            self.keyboard.hear(key, down, at);
        } else if self.controller.listening() {
            self.controller.press(key, down, at);
        } else {
            self.mouse.edit.keys.push(Press { key, down, at });
        }
    }

    /// The person typed something that no one asked for. Says if the screen changes.
    pub fn typed(&mut self, key: u8, down: bool) -> bool {
        self.device == Some(KEYBOARD) && self.keyboard.typed(key, down)
    }

    /// A device is receiving something that should not stop in the middle.
    pub fn busy(&self) -> bool {
        self.mouse.edit.busy || self.keyboard.busy() || self.controller.busy() || self.headphones.busy()
    }

    /// Another program took the keyboard.
    pub fn quiet(&mut self) {
        self.mouse.edit.quiet();
        self.keyboard.quiet();
        self.controller.quiet();
    }

    /// Where each message of the mouse is counted, while someone wants to know.
    pub fn meter(&mut self) -> Option<&mut mouse::Meter> {
        Some(&mut self.mouse.edit.meter).filter(|meter| meter.on)
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum After {
    Nothing,
    Minimize,
    Maximize,
    Close,
}

fn round(radius: f32) -> CornerRadius {
    CornerRadius::same(radius as u8)
}

pub fn draw(ui: &mut Ui, state: &mut State, maximized: bool) -> After {
    let radius = if maximized { 0.0 } else { RADIUS };
    let window = ui.ctx().content_rect();
    let p = ui.painter().clone();
    p.rect(window, round(radius), WINDOW, Stroke::new(1.0, WINDOW_BORDER), StrokeKind::Inside);
    p.text(
        pos2(window.center().x, window.top() + 21.0),
        Align2::CENTER_CENTER,
        "Umbra",
        semibold(14.0),
        TEXT,
    );
    let sheet = Rect::from_min_max(window.min + vec2(EDGE, TOP), window.max - vec2(MENU, EDGE));
    let inside = round((radius - EDGE).max(10.0));
    p.rect_filled(sheet, inside, SHEET);

    menu(ui, state, Rect::from_min_max(pos2(sheet.right(), window.top()), window.max));
    let (seen, away) = state.presence(ui);
    let start = next_shape(ui);
    let page = &mut ui.new_child(UiBuilder::new().max_rect(window).id_salt("page"));
    page.set_opacity(seen);
    match state.device {
        None => {
            state.keyboard.ask_color();
            let looks = Looks {
                portraits: &mut state.portraits,
                colors: (state.news.mouse.black, state.keyboard.finish()),
            };
            let (mouse, keyboard, controller) = (&state.news.mouse, &state.keyboard, &state.controller);
            let shortcuts = |device: usize| shortcuts(device, mouse, keyboard, controller);
            if let Some((device, section)) = home(page, sheet, &state.news, looks, shortcuts) {
                state.go(page, Some(device), section);
            }
        }
        Some(MOUSE) => {
            let picture = state.mouse.draw(page, sheet, &mut state.section, &state.news, state.accent);
            state.picture = Some(Shown::Model(picture));
            state.mouse.edit.ask(page, sheet, inside, &state.news);
        }
        Some(KEYBOARD) => {
            let plugged = state.news.statuses[KEYBOARD].light != Light::Off;
            let picture = state.keyboard.draw(page, (sheet, inside), state.section, plugged, state.accent);
            state.picture = Some(Shown::Desk(picture));
            state.keyboard.answer(page, sheet, inside);
            if let Some(section) = state.keyboard.go.take() {
                state.section = section;
                page.ctx().request_repaint();
            }
        }
        Some(CONTROLLER) => {
            let plugged = state.news.statuses[CONTROLLER].light != Light::Off;
            let picture = state.controller.draw(page, sheet, state.section, plugged, state.accent);
            state.picture = Some(Shown::Model(picture));
            state.controller.ask(page, sheet, inside);
        }
        Some(HEADPHONES) => {
            let plugged = state.news.statuses[HEADPHONES].light != Light::Off;
            let picture = state.headphones.draw(page, sheet, state.section, plugged, state.accent);
            state.picture = Some(Shown::Model(picture));
        }
        Some(_) => {
            let (about, status) = (&DEVICES[EARBUDS], &state.news.statuses[EARBUDS]);
            let picture = state.earbuds.draw(page, sheet, about.kind, about.name, status);
            state.picture = Some(Shown::Model(picture));
        }
    }
    if away != 0.0 {
        shift(ui, start, vec2(0.0, away));
    }
    focus(ui);
    match dots(ui, window) {
        After::Nothing if state.closing() => After::Close,
        after => after,
    }
}

/// What of each device can be opened from the first screen, and what it has now.
fn shortcuts(device: usize, mouse: &devices::Mouse, keyboard: &keyboard::Page, controller: &controller::Page) -> Vec<Shortcut> {
    let one = |section, name, now: String| Shortcut { section, name, now };
    let count = |count: usize, none: &str, many: &str| match count {
        0 => none.into(),
        1 => format!("1 {}", many.trim_end_matches('s')),
        _ => format!("{count} {many}"),
    };
    match (device, &mouse.saved) {
        (MOUSE, Some(saved)) => {
            let profile = mouse.profiles.get(mouse.active).cloned().unwrap_or_default();
            vec![
                one(mouse::DPI, "DPI", saved.dpi.stages[saved.dpi.active].dpi.to_string()),
                one(mouse::MACROS, "Macros", count(saved.macros.len(), "Nenhuma", "salvas")),
                one(mouse::PROFILES, "Perfil", profile),
                one(mouse::RESPONSE, "Resposta", format!("{} Hz", saved.polling)),
            ]
        }
        (KEYBOARD, _) => {
            let [keys, macros, lights] = keyboard.summary();
            vec![
                one(keyboard::KEYS, "Teclas", keys),
                one(keyboard::LIGHTS, "Luzes", lights),
                one(keyboard::MACROS, "Macros", macros),
            ]
        }
        (CONTROLLER, _) => vec![
            one(controller::TEST, "Teste", "Conferir tudo".into()),
            one(controller::FUNCTIONS, "Botões", count(controller.changed(), "Normais", "mudados")),
            one(controller::LIGHT, "Luz e vibração", "Ajustar".into()),
        ],
        (HEADPHONES, _) => vec![one(0, "Som", "Equalizador".into()), one(1, "Botões e nome", "Ajustar".into())],
        _ => Vec::new(),
    }
}

/// A ring around what Tab chose, that Enter clicks.
fn focus(ui: &Ui) {
    let writing = ui.ctx().egui_wants_keyboard_input();
    let Some(id) = ui.memory(|memory| memory.focused()).filter(|_| !writing) else {
        return;
    };
    if let Some(response) = ui.ctx().read_response(id) {
        let p = ui.ctx().layer_painter(response.layer_id);
        p.rect_stroke(response.rect.expand(2.0), 10, Stroke::new(2.0, tint(ui)), StrokeKind::Inside);
    }
}

fn dots(ui: &mut Ui, window: Rect) -> After {
    let mut after = After::Nothing;
    for (i, (color, action)) in [(YELLOW, After::Minimize), (GREEN, After::Maximize), (RED, After::Close)]
        .into_iter()
        .enumerate()
    {
        let area = Rect::from_min_size(pos2(window.right() - DOTS + 22.0 * i as f32, window.top() + 10.0), vec2(22.0, 22.0));
        let dot = ui.interact(area, Id::new(("dot", i)), Sense::click());
        let grown = hover(ui, &dot);
        let size = 6.5 * (1.0 + 0.2 * grown);
        for step in 1..=5 {
            ui.painter()
                .circle_filled(area.center(), size + step as f32 * 0.7, color.gamma_multiply(0.04 * grown));
        }
        ui.painter().circle_filled(area.center(), size, color);
        if dot.clicked() {
            after = action;
        }
    }
    after
}

pub fn light(p: &Painter, at: egui::Pos2, status: &Status) {
    let color = match status.light {
        Light::On => GREEN,
        Light::Idle => YELLOW,
        Light::Off => GRAY,
    };
    p.circle_filled(at, 3.5, color);
}

pub fn heading(p: &Painter, sheet: Rect, title: &str, about: &str) {
    heading_in(p, sheet.min, title, about, [TEXT, DIM]);
}

/// The title of a page over something light needs a dark line around it.
pub fn heading_over(p: &Painter, sheet: Rect, title: &str, about: &str) {
    for by in [vec2(-1.0, 0.0), vec2(1.0, 0.0), vec2(0.0, -1.0), vec2(0.0, 1.0)] {
        heading_in(p, sheet.min + by, title, about, [SHEET; 2]);
    }
    heading(p, sheet, title, about);
}

fn heading_in(p: &Painter, from: egui::Pos2, title: &str, about: &str, colors: [Color32; 2]) {
    p.text(from + vec2(PAD, 30.0), Align2::LEFT_CENTER, title, semibold(22.0), colors[0]);
    p.text(from + vec2(PAD, 56.0), Align2::LEFT_CENTER, about, text(13.0), colors[1]);
}

fn menu(ui: &mut Ui, state: &mut State, side: Rect) {
    let p = ui.painter().clone();
    let x = side.left() + 18.0;
    let mut y = side.top() + TOP;
    match state.device {
        None => {
            p.text(pos2(x, y + 22.0), Align2::LEFT_CENTER, "Umbra", semibold(14.0), TEXT);
            let version = concat!("Versão ", env!("CARGO_PKG_VERSION"));
            p.text(pos2(x, y + 46.0), Align2::LEFT_CENTER, version, text(12.5), DIM);
        }
        Some(device) => {
            let status = &state.news.statuses[device];
            p.text(pos2(x, y + 22.0), Align2::LEFT_CENTER, DEVICES[device].name, semibold(14.0), TEXT);
            light(&p, pos2(x + 4.0, y + 46.0), status);
            let about = match status.battery {
                Some(level) if status.light == Light::On => format!("{} · {level}%", status.text),
                _ => status.text.into(),
            };
            p.text(pos2(x + 14.0, y + 46.0), Align2::LEFT_CENTER, about, text(12.5), DIM);
        }
    }
    y += 66.0;

    let accent = state.accent;
    let line = |y: &mut f32| {
        p.rect_filled(
            Rect::from_min_size(pos2(x, *y + 8.0), vec2(side.width() - 34.0, 1.0)),
            0,
            WINDOW_LINE,
        );
        *y += 17.0;
    };
    let item = |ui: &Ui, y: &mut f32, label: &str, glyph: &str, on: bool| {
        let area = Rect::from_min_size(pos2(side.left() + 8.0, *y), vec2(side.width() - 16.0, 30.0));
        *y += 30.0;
        let row = ui.interact(area, Id::new(("menu", area.top() as i32)), Sense::click());
        let hot = hover(ui, &row);
        let color = if on { TEXT } else { DIM.lerp_to_gamma(TEXT, hot * 0.6) };
        if !on {
            p.rect_filled(area.shrink2(vec2(0.0, 1.0)), 7, WINDOW_SELECTED.gamma_multiply(hot * 0.7));
        }
        let middle = area.center().y;
        p.text(
            pos2(x + 9.0, middle),
            Align2::CENTER_CENTER,
            glyph,
            icon(16.0),
            if on { accent } else { color },
        );
        let font = if on { semibold(14.0) } else { text(14.0) };
        p.text(pos2(x + 28.0, middle), Align2::LEFT_CENTER, label, font, color);
        row.clicked()
    };

    // What is chosen has a light behind it, that goes from one to the other.
    let chosen = |name: &str, top: f32, row: usize| {
        let id = Id::new(("chosen", name));
        let row = ui.ctx().animate_value_with_time(id, row as f32, 0.16);
        let area = Rect::from_min_size(pos2(side.left() + 8.0, top + 30.0 * row), vec2(side.width() - 16.0, 30.0));
        p.rect_filled(area.shrink2(vec2(0.0, 1.0)), 7, WINDOW_SELECTED);
    };

    line(&mut y);
    let mut open = None;
    let going = state.next.map_or(state.device, |(_, device, _)| device);
    chosen("device", y, going.map_or(0, |device| device + 1));
    if item(ui, &mut y, "Início", "\u{E80F}", going.is_none()) {
        open = Some(None);
    }
    for (i, device) in DEVICES.iter().enumerate() {
        if item(ui, &mut y, device.kind, device.icon, going == Some(i)) {
            open = Some(Some(i));
        }
    }
    let sections = state.device.map_or(&[][..], |device| DEVICES[device].sections);
    if !sections.is_empty() {
        line(&mut y);
        chosen(DEVICES[state.device.unwrap_or(0)].kind, y, state.section);
    }
    for (i, (label, glyph)) in sections.iter().enumerate() {
        let clicked = item(ui, &mut y, label, glyph, state.section == i);
        // Something there waits to be saved.
        if *label == "Macros" && state.device.is_some_and(|device| state.macro_unsaved(device)) {
            p.circle_filled(pos2(side.right() - 24.0, y - 15.0), 3.5, YELLOW);
        }
        if clicked {
            state.section = i;
        }
    }
    let rest = Rect::from_min_max(pos2(side.left(), y), side.max);
    match state.device {
        Some(MOUSE) => state.mouse.edit.footer(ui, rest, &state.news),
        Some(KEYBOARD) => state.keyboard.footer(ui, rest),
        Some(CONTROLLER) => state.controller.footer(ui, rest),
        Some(HEADPHONES) => state.headphones.footer(ui, rest),
        _ => {}
    }
    if let Some(device) = open {
        state.go(ui, device, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Key, PointerButton, Pos2, RawInput};
    use keyboard::link::tests::sample;
    use serde_json::json;

    fn click(egui: &egui::Context, state: &mut State, pos: Pos2) -> After {
        click_in(vec2(1180.0, 740.0), egui, state, pos)
    }

    fn click_in(window: egui::Vec2, egui: &egui::Context, state: &mut State, pos: Pos2) -> After {
        let button = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let mut result = After::Nothing;
        for events in [vec![Event::PointerMoved(pos)], vec![button(true)], vec![button(false)]] {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, window)),
                events,
                ..Default::default()
            };
            let _ = egui.run_ui(input, |root| {
                let after = draw(root, state, false);
                if after != After::Nothing {
                    result = after;
                }
            });
        }
        result
    }

    fn portrait(state: &mut State) -> crate::stage::Picture {
        match state.picture.take() {
            Some(Shown::Model(picture)) => picture,
            _ => panic!("no model"),
        }
    }

    /// Takes the pictures of the first screen again.
    #[test]
    #[ignore]
    fn portraits() {
        let egui = egui::Context::default();
        fonts(&egui).unwrap();
        let mut state = State::new();
        style(&egui, state.accent);
        let size = [880, (880.0 / crate::portraits::ASPECT) as u32];
        let mut take = |device: usize, name: &str, change: &dyn Fn(&mut State), seen: umbra_gfx::View| {
            state.open(Some(device), 0);
            state.news.statuses[device].light = Light::On;
            for frame in 0..300 {
                if frame == 1 {
                    change(&mut state);
                }
                click(&egui, &mut state, pos2(1080.0, 60.0));
            }
            let mut shown = state.picture.take().unwrap();
            match &mut shown {
                Shown::Model(picture) => (picture.view, picture.size) = (umbra_gfx::View { turn: 0.0, ..seen }, size),
                Shown::Desk(table) => {
                    let (s, c) = (seen.azimuth.sin_cos(), seen.polar.sin_cos());
                    let back = [c.0 * s.0, c.1, c.0 * s.1];
                    let eye = std::array::from_fn(|i| [-3.4, 0.8, 0.2][i] + back[i] * seen.distance);
                    state.open(None, 0); // the page also had it
                    let shot = std::rc::Rc::get_mut(&mut table.shot).unwrap();
                    shot.camera = umbra_gfx::Camera::at(eye, back, 1.0, crate::portraits::ASPECT, 5.0, 300.0);
                    table.size = size;
                }
            }
            crate::portraits::tests::take(name, &shown).unwrap();
        };
        let view = |azimuth, polar, distance| umbra_gfx::View {
            azimuth,
            polar,
            distance,
            turn: 0.0,
        };
        for (black, name) in [(false, "mouse-white"), (true, "mouse-black")] {
            take(MOUSE, name, &|state| state.news.mouse.black = black, view(-0.66, 0.8, 32.0));
        }
        for color in umbra_keyboard::COLORS {
            let change = |state: &mut State| {
                let mut answer = sample(&[], &[]);
                let known = std::sync::Arc::get_mut(answer.result.as_mut().unwrap().as_mut().unwrap()).unwrap();
                (known.settings.mode, known.settings.brightness, known.settings.color) = (10, 4, "#ffffff".into());
                state.keyboard.receive(keyboard::link::Answer { result: Ok(None), color });
                state.keyboard.receive(keyboard::link::Answer { color, ..answer });
            };
            take(KEYBOARD, &format!("keyboard-{color}"), &change, view(-0.26, 0.72, 73.0));
        }
        take(CONTROLLER, "controller", &|_| {}, view(0.3, 0.62, 40.0));
        take(HEADPHONES, "headphones", &|_| {}, view(0.5, 1.3, 64.0));
        take(EARBUDS, "earbuds", &|_| {}, view(0.36, 1.22, 25.0));
    }

    #[test]
    fn the_earbuds_page_draws_in_both_states() {
        for window in [vec2(1180.0, 740.0), vec2(900.0, 600.0)] {
            let egui = egui::Context::default();
            fonts(&egui).unwrap();
            let mut state = State::new();
            for (light, text, battery) in [(Light::Off, "Desconectado", None), (Light::On, "Conectado", Some(60))] {
                state.news.statuses[EARBUDS] = Status { light, text, battery };
                click_in(window, &egui, &mut state, pos2(window.x - 100.0, 288.0));
                assert_eq!((state.device, state.section), (Some(EARBUDS), 0));
                assert!(state.picture.take().is_some() && asked(&mut state).is_empty() && !state.busy());
            }
        }
    }

    /// What was asked of the devices, without the color the first screen reads from the disk.
    fn asked(state: &mut State) -> Vec<Order> {
        let color = |order: &Order| order.to == crate::devices::Device::Keyboard && order.path == keyboard::link::COLOR;
        state.orders().into_iter().filter(|order| !color(order)).collect()
    }

    /// The first screen with some devices connected.
    fn first(window: egui::Vec2, on: &[usize]) -> (egui::Context, State) {
        let egui = egui::Context::default();
        fonts(&egui).unwrap();
        let mut state = State::new();
        style(&egui, state.accent);
        let mut news = News::default();
        for (device, status) in news.statuses.iter_mut().enumerate() {
            (status.light, status.text) = match on.contains(&device) {
                true => (Light::On, "Conectado"),
                false => (Light::Off, "Desconectado"),
            };
        }
        news.mouse.profiles = vec!["Meu perfil".into()];
        news.mouse.saved = Some(Default::default());
        state.learn(news);
        click_in(window, &egui, &mut state, pos2(500.0, 60.0));
        (egui, state)
    }

    #[test]
    fn the_first_screen_opens_a_device_or_a_part_of_it() {
        // What is connected comes first, and the others are under it.
        let window = vec2(1180.0, 740.0);
        let (egui, mut state) = first(window, &[MOUSE, CONTROLLER]);
        for (at, place) in [
            (pos2(100.0, 250.0), (Some(MOUSE), 0)),
            (pos2(700.0, 250.0), (Some(CONTROLLER), 0)),
            (pos2(100.0, 540.0), (Some(MOUSE), mouse::DPI)),
            (pos2(250.0, 540.0), (Some(MOUSE), mouse::MACROS)),
            (pos2(700.0, 540.0), (Some(CONTROLLER), controller::FUNCTIONS)),
            (pos2(100.0, 670.0), (Some(KEYBOARD), 0)),
            (pos2(400.0, 670.0), (Some(HEADPHONES), 0)),
        ] {
            click(&egui, &mut state, at);
            assert_eq!((state.device, state.section), place, "{at}");
            state.open(None, 0);
        }
        // With nothing connected they are all in the same place.
        let (egui, mut state) = first(window, &[]);
        click(&egui, &mut state, pos2(100.0, 160.0));
        assert_eq!(state.device, Some(MOUSE));
    }

    #[test]
    fn the_keys_alone_open_a_device() {
        let (egui, mut state) = first(vec2(1180.0, 740.0), &[MOUSE]);
        let key = |key| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        };
        let press = |state: &mut State, one| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1180.0, 740.0))),
                events: vec![key(one)],
                ..Default::default()
            };
            let _ = egui.run_ui(input, |root| _ = draw(root, state, false));
        };
        press(&mut state, Key::Tab);
        press(&mut state, Key::Tab); // "Início" and then "Mouse"
        press(&mut state, Key::Enter);
        assert_eq!(state.device, Some(MOUSE));
    }

    #[test]
    fn a_page_leaves_before_the_next_one_comes() {
        let (egui, mut state) = first(vec2(1180.0, 740.0), &[MOUSE]);
        state.instant = false;
        click(&egui, &mut state, pos2(1080.0, 168.0));
        assert!(state.device.is_none() && state.next.is_some());
        wait(&egui, &mut state);
        assert!(state.device == Some(MOUSE) && state.next.is_none());
        assert!(matches!(state.coming, Coming::Since(_)));
    }

    #[test]
    fn menu_cards_and_dots_answer_to_clicks() {
        let (egui, mut state) = first(vec2(1180.0, 740.0), &[KEYBOARD]);
        click(&egui, &mut state, pos2(1080.0, 168.0));
        assert_eq!((state.device, state.section), (Some(0), 0));
        click(&egui, &mut state, pos2(1080.0, 365.0));
        assert_eq!((state.device, state.section), (Some(0), 1));
        click(&egui, &mut state, pos2(1080.0, 198.0));
        assert_eq!((state.device, state.section), (Some(1), 0));
        click(&egui, &mut state, pos2(1080.0, 138.0));
        assert_eq!(state.device, None);
        click(&egui, &mut state, pos2(400.0, 200.0));
        assert_eq!(state.device, Some(1));
        assert!(click(&egui, &mut state, pos2(1111.0, 21.0)) == After::Minimize);
        assert!(click(&egui, &mut state, pos2(1155.0, 21.0)) == After::Close);
    }

    #[test]
    fn the_mouse_page_sends_the_model_and_marks_the_chosen_button() {
        let egui = egui::Context::default();
        fonts(&egui).unwrap();
        let mut state = State::new();
        assert!(state.picture.is_none());
        click(&egui, &mut state, pos2(1080.0, 168.0));
        let picture = portrait(&mut state);
        assert!(picture.look.tints.is_empty() && picture.view.turn == 0.0);
        assert_eq!(picture.size, [968, 614]);

        // The label of the left click, and then an empty place.
        click(&egui, &mut state, pos2(180.0, 233.0));
        assert_eq!(state.mouse.selected(), Some(0));
        click(&egui, &mut state, pos2(500.0, 715.0));
        assert_eq!(state.mouse.selected(), None);

        // Leaving the page leaves no model behind.
        state.picture = None;
        click(&egui, &mut state, pos2(1080.0, 138.0));
        state.picture = None;
        click(&egui, &mut state, pos2(1080.0, 60.0));
        assert!(state.picture.is_none());
    }

    #[test]
    fn the_mouse_turns_over_to_show_the_button_underneath() {
        let egui = egui::Context::default();
        fonts(&egui).unwrap();
        let mut state = State::new();
        click(&egui, &mut state, pos2(1080.0, 168.0));
        click(&egui, &mut state, pos2(830.0, 590.0));
        assert_eq!(state.mouse.selected(), Some(5));
        let mut turns = Vec::new();
        for _ in 0..15 {
            click(&egui, &mut state, pos2(5.0, 5.0));
            turns.push(portrait(&mut state).view.turn);
        }
        assert!(turns.is_sorted() && turns[0] < 0.5, "{turns:?}");
        assert_eq!(turns.last(), Some(&1.0));
    }

    /// The mouse page open, with factory settings saved and already in the mouse.
    fn mouse_page() -> (egui::Context, State) {
        let egui = egui::Context::default();
        fonts(&egui).unwrap();
        let mut state = State::new();
        style(&egui, state.accent);
        let mouse = &mut state.news.mouse;
        mouse.profiles = vec!["Meu perfil".into(), "Jogo".into()];
        mouse.saved = Some(Default::default());
        mouse.applied = mouse.saved.clone();
        state.news.statuses[0].light = Light::On;
        click(&egui, &mut state, pos2(1080.0, 168.0));
        asked(&mut state);
        (egui, state)
    }

    /// Clicks on nothing until the animations end.
    fn wait(egui: &egui::Context, state: &mut State) {
        for _ in 0..12 {
            click(egui, state, pos2(1080.0, 60.0));
        }
    }

    const APPLY: Pos2 = pos2(1080.0, 710.0);

    #[test]
    fn a_new_function_goes_to_the_mouse_once() {
        let (egui, mut state) = mouse_page();
        click(&egui, &mut state, APPLY);
        assert!(state.orders().is_empty()); // nothing to send

        click(&egui, &mut state, pos2(180.0, 233.0));
        wait(&egui, &mut state);
        // "Clique do meio", and then something the mouse can not take: no left click at all.
        click(&egui, &mut state, pos2(800.0, 218.0));
        assert_eq!(state.mouse.edit.draft.buttons[0].action, "middle");
        click(&egui, &mut state, APPLY);
        assert!(state.orders().is_empty() && !state.busy());

        // "Clique esquerdo", and "Clique direito" on another button.
        click(&egui, &mut state, pos2(800.0, 138.0));
        click(&egui, &mut state, pos2(90.0, 415.0));
        wait(&egui, &mut state);
        assert_eq!(state.mouse.selected(), Some(3));
        click(&egui, &mut state, pos2(800.0, 178.0));
        click(&egui, &mut state, APPLY);
        click(&egui, &mut state, APPLY);
        let mut orders = state.orders();
        assert_eq!(orders.len(), 1);
        assert!(state.busy());
        let order = orders.remove(0);
        assert_eq!(order.path, "api/apply");
        assert_eq!(order.body["settings"]["buttons"][3]["action"], "right");

        state.news.mouse.applied = Some(state.mouse.edit.draft.clone());
        let result = Ok(serde_json::json!({ "ok": true }));
        state.answer(Answer { order, result });
        click(&egui, &mut state, APPLY);
        assert!(!state.busy() && state.orders().is_empty());
    }

    #[test]
    fn keys_are_heard_only_while_a_combination_is_wanted() {
        let (egui, mut state) = mouse_page();
        click(&egui, &mut state, pos2(180.0, 233.0));
        wait(&egui, &mut state);
        assert!(!state.listening());
        click(&egui, &mut state, pos2(800.0, 378.0)); // "Tecla ou combinação"
        click(&egui, &mut state, pos2(800.0, 160.0)); // the box
        assert!(state.listening());
        for (key, down) in [(0xE4, true), (0xE1, true), (0xE1, false), (0x06, true)] {
            state.hear(key, down);
        }
        wait(&egui, &mut state);
        assert!(!state.listening());
        let button = &state.mouse.edit.draft.buttons[0];
        assert_eq!((button.mods, button.key), (Some(1), Some(0x06)));
    }

    #[test]
    fn a_macro_recorded_for_a_button_goes_with_it() {
        let (egui, mut state) = mouse_page();
        // "Lateral da frente", "Macro" and "Nova macro", that opens its own section.
        click(&egui, &mut state, pos2(152.0, 417.0));
        wait(&egui, &mut state);
        click(&egui, &mut state, pos2(800.0, 578.0));
        click(&egui, &mut state, pos2(800.0, 138.0));
        wait(&egui, &mut state);
        assert_eq!(state.section, mouse::MACROS);
        let record = pos2(90.0, 218.0);
        click(&egui, &mut state, record);
        assert!(state.listening());
        state.hear(0x04, true);
        state.hear(0x04, false);
        wait(&egui, &mut state);
        click(&egui, &mut state, record);
        assert!(!state.listening() && state.orders().is_empty());
        click(&egui, &mut state, SAVE);
        let order = state.orders().remove(0);
        let settings = &order.body["settings"];
        assert_eq!(settings["buttons"][3]["macro"], settings["macros"][0]["id"]);
        assert_eq!(settings["macros"][0]["events"].as_array().unwrap().len(), 2);
        state.news.mouse.applied = Some(state.mouse.edit.draft.clone());
        state.news.mouse.saved = Some(state.mouse.edit.draft.clone());
        let result = Ok(serde_json::json!({ "ok": true }));
        state.answer(Answer { order, result });

        // Back to a key, pressed in the box of "Tecla ou combinação".
        click(&egui, &mut state, pos2(1080.0, 335.0));
        wait(&egui, &mut state);
        click(&egui, &mut state, pos2(152.0, 417.0));
        wait(&egui, &mut state);
        click(&egui, &mut state, pos2(800.0, 378.0));
        click(&egui, &mut state, pos2(800.0, 160.0));
        state.hear(0x28, true);
        state.hear(0x28, false);
        wait(&egui, &mut state);
        click(&egui, &mut state, APPLY);
        let button = &state.orders()[0].body["settings"]["buttons"][3];
        assert_eq!(*button, serde_json::json!({ "action": "key", "mods": 0, "key": 0x28 }));
    }

    /// Where the macro on the screen is saved, and the button next to it.
    const SAVE: Pos2 = pos2(880.0, 701.0);
    const LEAVE: Pos2 = pos2(740.0, 701.0);

    #[test]
    fn a_macro_waits_for_the_person_until_it_is_saved() {
        let (egui, mut state) = mouse_page();
        click(&egui, &mut state, section(mouse::MACROS));
        wait(&egui, &mut state);
        click(&egui, &mut state, pos2(800.0, 138.0)); // "Nova macro"
        wait(&egui, &mut state);
        click(&egui, &mut state, SAVE); // nothing to save yet
        assert!(state.orders().is_empty() && state.may_close());
        click(&egui, &mut state, pos2(90.0, 218.0));
        state.hear(0x04, true);
        state.hear(0x04, false);
        wait(&egui, &mut state);

        // To another page and back: it is still there, and the program does not close with it.
        click(&egui, &mut state, pos2(1080.0, 138.0));
        assert!(!state.listening() && state.mouse.edit.macro_unsaved());
        assert!(!state.may_close());
        assert_eq!((state.device, state.section), (Some(MOUSE), mouse::MACROS));
        let question = |state: &State| state.mouse.edit.question.is_some();
        wait(&egui, &mut state);
        click(&egui, &mut state, pos2(420.0, 422.0)); // "Cancelar"
        assert!(!question(&state) && !state.mouse.edit.close);

        // It leaves only after a yes.
        click(&egui, &mut state, LEAVE);
        assert!(question(&state) && state.mouse.edit.studio.is_some());
        click(&egui, &mut state, pos2(420.0, 422.0));
        assert!(!question(&state) && state.mouse.edit.studio.is_some());
        click(&egui, &mut state, SAVE);
        assert!(state.mouse.edit.studio.is_none());
        assert_eq!(state.orders()[0].path, "api/save");
    }

    #[test]
    fn the_rate_is_sent() {
        let (egui, mut state) = mouse_page();
        click(&egui, &mut state, pos2(1080.0, 395.0));
        wait(&egui, &mut state);
        for (x, rate) in [(856.0, 500), (928.0, 1000)] {
            state.mouse.edit.draft.polling = 125;
            click(&egui, &mut state, pos2(x, 254.0));
            click(&egui, &mut state, APPLY);
            assert_eq!(state.mouse.edit.draft.polling, rate);
            state.mouse.edit.busy = false;
        }
        assert_eq!(state.orders()[0].body["settings"]["polling"], 500);
    }

    #[test]
    fn changing_the_profile_asks_before_losing_changes() {
        let (egui, mut state) = mouse_page();
        click(&egui, &mut state, pos2(1080.0, 485.0));
        wait(&egui, &mut state);
        click(&egui, &mut state, pos2(800.0, 178.0));
        assert_eq!(state.orders()[0].body["index"], 1);

        state.mouse.edit.draft.polling = 125;
        click(&egui, &mut state, pos2(800.0, 178.0));
        assert!(state.orders().is_empty() && state.mouse.edit.question.is_some());
        // "Cancelar", and then "Descartar".
        click(&egui, &mut state, pos2(420.0, 422.0));
        assert!(state.orders().is_empty() && state.mouse.edit.question.is_none());
        click(&egui, &mut state, pos2(800.0, 178.0));
        click(&egui, &mut state, pos2(580.0, 422.0));
        assert_eq!(state.orders()[0].body["index"], 1);
    }

    #[test]
    fn only_a_profile_the_mouse_takes_is_exported() {
        let (egui, mut state) = mouse_page();
        click(&egui, &mut state, pos2(1080.0, 485.0));
        wait(&egui, &mut state);
        let export = pos2(745.0, 270.0); // one row lower than with a single profile
        state.mouse.edit.draft.buttons[0] = mouse::settings::Button::new("off");
        click(&egui, &mut state, export);
        assert!(state.orders().is_empty());
        state.mouse.edit.draft.buttons[0] = mouse::settings::Button::factory(0);
        click(&egui, &mut state, export);
        assert_eq!(state.orders()[0].path, crate::devices::EXPORT);
    }

    #[test]
    fn nothing_changes_before_the_saved_profile_is_known() {
        let (egui, mut state) = mouse_page();
        let news = std::mem::take(&mut state.news);
        state.mouse = Default::default();
        let rate = pos2(730.0, 254.0); // "125 Hz"
        click(&egui, &mut state, pos2(1080.0, 395.0));
        wait(&egui, &mut state);
        click(&egui, &mut state, rate);
        assert_eq!(state.mouse.edit.draft, Default::default());
        state.news = news;
        wait(&egui, &mut state);
        click(&egui, &mut state, rate);
        assert_eq!(state.mouse.edit.draft.polling, 125);
    }

    #[test]
    fn labels_leave_when_the_options_take_their_room() {
        let (egui, mut state) = mouse_page();
        let smallest = vec2(900.0, 600.0);
        let mut click = |x, y| {
            click_in(smallest, &egui, &mut state, pos2(x, y));
            for _ in 0..12 {
                click_in(smallest, &egui, &mut state, pos2(790.0, 60.0)); // until the animations end
            }
            state.mouse.selected()
        };
        // "Lateral da frente", and then where "Lateral de trás" would be over the mouse.
        assert_eq!(click(111.0, 346.0), Some(3));
        assert_ne!(click(98.0, 478.0), Some(4));
    }

    #[test]
    fn every_section_draws_with_a_macro_in_it() {
        let (egui, mut state) = mouse_page();
        let edit = &mut state.mouse.edit;
        let step = |down| crate::steps::step(0x04, down);
        edit.draft.macros.push(mouse::settings::Macro {
            id: "m1".into(),
            name: "Andar".into(),
            mode: mouse::settings::Mode::Hold,
            repeat: 1,
            events: vec![step(true), step(false)],
        });
        edit.draft.buttons[4] = mouse::settings::Button::of_macro("m1");
        for row in 0..6 {
            click(&egui, &mut state, pos2(1080.0, 335.0 + 30.0 * row as f32));
            wait(&egui, &mut state);
            assert_eq!(state.section, row);
            assert!(state.picture.take().is_some());
        }
        assert!(!state.listening() && state.meter().is_none());
    }
    /// Where some keys of the drawing and the parts of the strip are, in the usual window.
    const CAPS: Pos2 = pos2(301.0, 223.0);
    const KEY_A: Pos2 = pos2(355.0, 219.0);
    const KEY_D: Pos2 = pos2(433.0, 213.0);

    fn section(row: usize) -> Pos2 {
        pos2(1080.0, 335.0 + 30.0 * row as f32)
    }

    /// The keyboard page open in one of its sections, with the keyboard already read.
    fn keyboard_page(row: usize) -> (egui::Context, State) {
        let egui = egui::Context::default();
        fonts(&egui).unwrap();
        let mut state = State::new();
        style(&egui, state.accent);
        let mut news = News::default();
        news.statuses[KEYBOARD].light = Light::On;
        state.learn(news);
        click(&egui, &mut state, pos2(1080.0, 198.0));
        let asked: Vec<_> = state.orders().iter().map(|order| order.path).collect();
        assert_eq!(asked, ["api/color", "api/state"]);
        assert!(state.orders().is_empty() && !state.busy()); // asked only once
        state.keyboard.receive(keyboard::link::Answer {
            result: Ok(None),
            color: "black",
        });
        state.keyboard.receive(sample(&[], &[]));
        click(&egui, &mut state, section(row));
        for _ in 0..6 {
            wait(&egui, &mut state); // the keyboard lands
        }
        assert_eq!(state.section, row);
        (egui, state)
    }

    fn only_order(state: &mut State) -> (&'static str, serde_json::Value) {
        let mut orders = state.orders();
        assert_eq!(orders.len(), 1, "{orders:?}");
        let order = orders.remove(0);
        assert_eq!(order.to, crate::devices::Device::Keyboard);
        (order.path, order.body)
    }

    #[test]
    fn the_drawing_gets_the_color_of_the_keyboard() {
        let (egui, mut state) = keyboard_page(5);
        click(&egui, &mut state, pos2(179.0, 628.0));
        assert_eq!(only_order(&mut state), ("api/color", json!({ "color": "white" })));
        assert_eq!(state.keyboard.finish(), keyboard::board::Finish::White); // at once
        state.keyboard.receive(keyboard::link::Answer {
            result: Err("disco cheio".into()),
            color: "black",
        });
        assert_eq!(state.keyboard.finish(), keyboard::board::Finish::Black);
    }

    #[test]
    fn a_key_takes_another_function() {
        let (egui, mut state) = keyboard_page(0);
        click(&egui, &mut state, pos2(52.0, 594.0)); // no key chosen, so nothing to click there
        assert!(state.orders().is_empty());
        click(&egui, &mut state, CAPS);
        wait(&egui, &mut state);
        click(&egui, &mut state, pos2(52.0, 594.0)); // "A"
        let action = json!({ "kind": "key", "id": "KeyA" });
        let body = json!({ "layer": "base", "index": 30, "action": action });
        assert_eq!(only_order(&mut state), ("api/key", body));
        assert!(state.busy());
        state.keyboard.receive(sample(&[], &[]));
        assert!(!state.busy());
    }

    #[test]
    fn a_change_that_fails_reads_the_keyboard_again() {
        let (egui, mut state) = keyboard_page(5);
        click(&egui, &mut state, pos2(180.0, 483.0)); // "Várias teclas juntas"
        assert_eq!(only_order(&mut state), ("api/settings", json!({ "changes": { "nkro": false } })));
        let result = Err("não respondeu".into());
        state.keyboard.receive(keyboard::link::Answer { result, color: "black" });
        assert_eq!(only_order(&mut state).0, "api/state");
        assert!(!state.busy());
    }

    #[test]
    fn everything_goes_back_only_after_a_yes() {
        let (egui, mut state) = keyboard_page(1);
        let back = pos2(180.0, 616.0);
        click(&egui, &mut state, back);
        assert!(state.orders().is_empty());
        click(&egui, &mut state, pos2(420.0, 415.0)); // "Cancelar"
        click(&egui, &mut state, back);
        click(&egui, &mut state, pos2(580.0, 415.0));
        assert_eq!(only_order(&mut state), ("api/reset", json!({ "section": "travel" })));
    }

    #[test]
    fn the_travel_goes_to_the_chosen_keys() {
        let (egui, mut state) = keyboard_page(1);
        click(&egui, &mut state, pos2(745.0, 83.0)); // "WASD"
        wait(&egui, &mut state);
        click(&egui, &mut state, pos2(180.0, 513.0)); // "Equilibrado"
        wait(&egui, &mut state);
        click(&egui, &mut state, pos2(820.0, 597.0)); // "Aplicar"
        let (path, body) = only_order(&mut state);
        assert_eq!((path, &body["keys"]), ("api/travel", &json!([17, 31, 32, 33])));
        let changes = &body["changes"];
        assert_eq!((&changes["press"], &changes["rapid"]), (&json!(1.2), &json!(true)));
        assert_eq!(changes["rapid_press"], 0.3);
    }

    #[test]
    fn the_live_test_never_stays_on() {
        type Leave = fn(&egui::Context, &mut State);
        let ways: [Leave; 4] = [
            |egui, state| _ = click(egui, state, pos2(895.0, 472.0)), // "Parar"
            |egui, state| _ = click(egui, state, section(0)),
            |egui, state| _ = click(egui, state, pos2(1080.0, 138.0)), // "Início"
            |_, state| state.leave(),
        ];
        for leave in ways {
            let (egui, mut state) = keyboard_page(1);
            click(&egui, &mut state, pos2(105.0, 577.0)); // "Testar ao vivo"
            assert_eq!(only_order(&mut state), ("api/live", json!({ "mode": "test" })));
            state.keyboard.receive(keyboard::link::Answer {
                result: Ok(None),
                color: "black",
            });
            wait(&egui, &mut state);
            assert!(state.listening() && state.busy());
            leave(&egui, &mut state);
            assert_eq!(only_order(&mut state), ("api/live", json!({ "mode": "off" })));
            assert!(!state.listening() && state.busy()); // the window waits for the answer
            state.keyboard.receive(keyboard::link::Answer {
                result: Ok(None),
                color: "black",
            });
            assert!(!state.busy());
        }
    }

    #[test]
    fn a_level_goes_once_when_the_slider_is_let_go() {
        let (egui, mut state) = keyboard_page(4);
        let event = |event| RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1180.0, 740.0))),
            events: vec![event],
            ..Default::default()
        };
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let mut steps = vec![Event::PointerMoved(pos2(422.0, 494.0)), button(pos2(422.0, 494.0), true)];
        steps.extend((0..20).map(|i| Event::PointerMoved(pos2(422.0 + 6.0 * i as f32, 494.0))));
        for one in steps {
            let _ = egui.run_ui(event(one), |root| _ = draw(root, &mut state, false));
            assert!(state.orders().is_empty());
        }
        let _ = egui.run_ui(event(button(pos2(536.0, 494.0), false)), |root| _ = draw(root, &mut state, false));
        wait(&egui, &mut state);
        assert_eq!(only_order(&mut state), ("api/settings", json!({ "changes": { "brightness": 2 } })));
    }

    #[test]
    fn an_advanced_key_is_made_from_the_drawing() {
        let (egui, mut state) = keyboard_page(2);
        click(&egui, &mut state, pos2(200.0, 475.0)); // "SOCD"
        wait(&egui, &mut state);
        let save = pos2(888.0, 472.0);
        click(&egui, &mut state, KEY_A);
        click(&egui, &mut state, save);
        assert!(state.orders().is_empty()); // one key is missing
        click(&egui, &mut state, KEY_D);
        wait(&egui, &mut state);
        click(&egui, &mut state, save);
        let (path, body) = only_order(&mut state);
        // The sample has its letters in another order.
        let item = json!({ "type": "socd", "keys": [31, 33], "ids": ["KeyF", "KeyH"], "priority": "last" });
        assert_eq!((path, body), ("api/advanced", json!({ "items": [item] })));
    }

    #[test]
    fn a_macro_is_recorded_from_the_keys() {
        let (egui, mut state) = keyboard_page(3);
        click(&egui, &mut state, pos2(180.0, 558.0)); // "Nova macro"
        wait(&egui, &mut state);
        let record = pos2(90.0, 218.0);
        click(&egui, &mut state, record);
        assert!(state.listening());
        for (key, down) in [(0xE0, true), (0x06, true), (0x06, false)] {
            state.hear(key, down);
        }
        wait(&egui, &mut state);
        click(&egui, &mut state, record);
        assert!(!state.listening() && !state.may_close());
        wait(&egui, &mut state);
        click(&egui, &mut state, pos2(420.0, 422.0)); // "Cancelar"
        click(&egui, &mut state, pos2(540.0, 436.0)); // a key of the small keyboard
        wait(&egui, &mut state);
        click(&egui, &mut state, SAVE);
        let (path, body) = only_order(&mut state);
        let steps: Vec<_> = body["events"]
            .as_array()
            .unwrap()
            .iter()
            .map(|one| (one["id"].as_str().unwrap(), one["down"] == true))
            .collect();
        assert_eq!(path, "api/macro");
        assert_eq!(
            steps,
            [("ControlLeft", true), ("KeyC", true), ("KeyC", false), ("ControlLeft", false)]
        );
        assert_eq!(
            (&body["index"], &body["note"], &body["keys"]),
            (&json!(0), &json!({ "name": "Macro 1", "mode": "once" }), &json!([0]))
        );
        // It closes when the keyboard has it, and not before.
        assert!(state.busy() && !state.may_close());
        state.keyboard.receive(sample(&[], &[]));
        assert!(!state.busy() && state.may_close());
    }

    #[test]
    fn without_the_keyboard_nothing_can_be_changed() {
        let (egui, mut state) = keyboard_page(0);
        state.learn(News::default());
        for row in 0..6 {
            click(&egui, &mut state, section(row));
            for place in [CAPS, pos2(52.0, 594.0), pos2(180.0, 483.0), pos2(820.0, 597.0)] {
                click(&egui, &mut state, place);
            }
        }
        assert!(state.orders().is_empty() && !state.busy());
        // It comes back, and is read again.
        let mut news = News::default();
        news.statuses[KEYBOARD].light = Light::On;
        state.learn(news);
        wait(&egui, &mut state);
        assert_eq!(only_order(&mut state).0, "api/state");
    }

    #[test]
    fn a_function_chosen_with_clicks_is_saved() {
        let egui = egui::Context::default();
        fonts(&egui).unwrap();
        let mut state = State::new();
        style(&egui, state.accent);
        state.news.statuses[CONTROLLER].light = Light::On;
        click(&egui, &mut state, pos2(1080.0, 228.0));
        click(&egui, &mut state, section(1));
        assert_eq!((state.device, state.section), (Some(CONTROLLER), 1));
        state.orders();
        // "R1", "Mídia e volume" and "Volume mais".
        for at in [pos2(608.0, 206.0), pos2(760.0, 366.0), pos2(760.0, 248.0)] {
            click(&egui, &mut state, at);
        }
        let orders = state.orders();
        let maps: Vec<_> = orders.iter().filter(|order| order.path == controller::link::MAP).collect();
        assert_eq!(maps.len(), 1);
        let r1 = json!({ "when": "held", "action": { "kind": "ready", "id": "volume_up" } });
        assert_eq!(maps[0].body, json!({ "spots": { "r1": r1 }, "macros": [] }));
        // The controller understands what the screen says.
        serde_json::from_value::<umbra_controller::map::Map>(maps[0].body.clone()).unwrap();
    }

    #[test]
    fn every_section_of_the_keyboard_draws_in_the_smallest_window() {
        let (egui, mut state) = keyboard_page(0);
        for row in 0..6 {
            click_in(vec2(900.0, 600.0), &egui, &mut state, pos2(800.0, 335.0 + 30.0 * row as f32));
            assert_eq!(state.section, row);
            assert!(state.picture.take().is_some() && state.orders().is_empty());
        }
    }
}
