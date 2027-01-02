//! The keyboard in 3D, with its options underneath.
mod advanced;
pub mod board;
mod effects;
mod inside;
mod keys;
mod lights;
pub mod link;
mod macros;
mod names;
mod physics;
mod setup;
mod travel;

use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use egui::emath::GuiRounding;
use egui::epaint::{RectShape, TextShape};
use egui::{Align2, Color32, CornerRadius, Id, Key, Painter, Pos2, Rect, Sense, Stroke, Ui, UiBuilder, pos2, vec2};
use serde_json::{Value, json};
use umbra_keyboard::COLORS;
use umbra_keyboard::codec::Action;

use crate::devices::{Device, Order};
use crate::dialog::{self, Notice, Question};
use crate::stage::{self, Table};
use crate::studio::Studio;
use crate::theme::*;
use crate::ui::{heading, heading_over};
use crate::widgets::{Kind, arrive, button_in, fitted, hover, still, tint};
use board::{Board, Body, Dress, Finish, Tint};
use link::{Answer, COLOR, Known, LIVE, Live, STATE};

/// In the order of the menu.
const SECTIONS: [(&str, &str); 6] = [
    ("Teclas", "Clique numa tecla para mudar o que ela faz"),
    ("Sensibilidade", "Clique nas teclas que quer ajustar"),
    ("Avançadas", "Funções que só um teclado magnético faz"),
    ("Macros", "Uma sequência que uma tecla só repete"),
    ("Luzes", "Cores e efeitos do teclado"),
    ("Ajustes", "Opções gerais e cópias de segurança"),
];
/// Half of a common key, in centimeters.
const HALF: f32 = 0.9;
pub const KEYS: usize = 0;
const TRAVEL: usize = 1;
const ADVANCED: usize = 2;
pub const MACROS: usize = 3;
pub const LIGHTS: usize = 4;

/// The key that opens when none is chosen.
const SHOWN: usize = 17;
const HINT: &str = "Arraste para girar o teclado · puxe a alça";
const CLICK_HINT: &str = "Arraste para girar o teclado · puxe a alça · clique numa tecla para escolher";
const OPEN_HINT: &str = "O sensor mede a distância do ímã e sabe quanto a tecla afundou · arraste para girar";

/// Between two pictures of the lights.
const LIGHTS_PACE: Duration = Duration::from_millis(33);
/// Between two pictures of the keyboard that only sways in the air.
const SWAY_PACE: Duration = Duration::from_millis(16);

/// The keys of games.
const WASD: [usize; 4] = [17, 30 + 1, 32, 33];

/// The colors of what is written over a key.
struct Pen {
    ink: Color32,
    /// Behind the letters.
    pill: Option<Color32>,
    /// At their side.
    bolt: Option<Color32>,
}

/// What a yes does.
enum Then {
    Order(&'static str, Value, &'static str),
    /// Closes the macro without saving it.
    Leave,
    /// And the program too.
    Close,
}

/// What an order was for, to go on when it is done.
#[derive(Clone, Copy, PartialEq)]
enum Job {
    Read,
    /// What to say in the end.
    Write(&'static str),
    /// Closes the editor that was open too.
    Finish(&'static str),
    Watch,
    Color,
}

/// The keyboard is saying how deep each key is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Watch {
    #[default]
    Off,
    Test,
    Calibration,
}

/// What is written over a key.
struct Tag {
    text: String,
    mark: Mark,
}

#[derive(Clone, Copy, PartialEq)]
enum Mark {
    Plain,
    /// With a small bolt at its side.
    Bolt,
    /// Over the accent color: the person changed it.
    Changed,
}

pub struct Page {
    /// Read from the file when the page is first seen.
    body: Option<Rc<Body>>,
    /// Lives while the page is open.
    board: Option<Board>,
    /// The color of the keyboard, and if it was asked.
    finish: Option<Finish>,
    /// The section in the last picture.
    section: usize,
    known: Option<Arc<Known>>,
    trouble: Option<String>,
    /// The keyboard was asked about itself since it was connected.
    asked: bool,
    jobs: VecDeque<Job>,
    selected: Vec<usize>,
    keys: keys::Draft,
    travel: link::Travel,
    watch: Watch,
    live: Live,
    /// The last key that moved.
    moved: Option<usize>,
    advanced: Option<advanced::Draft>,
    /// The macro being made or changed, and its number.
    studio: Option<(usize, Studio)>,
    /// The section to open next.
    pub go: Option<usize>,
    /// The person wants to close the program now.
    pub close: bool,
    lights: lights::Draft,
    question: Option<Question<Then>>,
    notice: Notice,
    pub orders: Vec<Order>,
}

impl Default for Page {
    fn default() -> Self {
        Self {
            body: None,
            board: None,
            finish: None,
            section: 0,
            known: None,
            trouble: None,
            asked: false,
            jobs: VecDeque::new(),
            selected: Vec::new(),
            keys: Default::default(),
            travel: Default::default(),
            watch: Watch::Off,
            live: Live::default(),
            moved: None,
            advanced: None,
            studio: None,
            go: None,
            close: false,
            lights: Default::default(),
            question: None,
            notice: Notice::default(),
            orders: Vec::new(),
        }
    }
}

impl Page {
    fn order(&mut self, path: &'static str, body: Value, job: Job) {
        self.jobs.push_back(job);
        let to = Device::Keyboard;
        self.orders.push(Order { to, path, body });
    }

    fn save(&mut self, path: &'static str, body: Value) {
        self.order(path, body, Job::Write("Salvo no teclado."));
    }

    /// Nothing is on the way, so what is known is what the keyboard has. Lists are sent whole: one made from
    /// an old copy would undo the change before it.
    fn idle(&self) -> bool {
        self.jobs.is_empty()
    }

    fn ask(&mut self, text: impl Into<String>, yes: &'static str, path: &'static str, body: Value, done: &'static str) {
        self.question = Some(Question::new(text, yes, Then::Order(path, body, done)));
    }

    /// Something is being written, or the keyboard is not in its normal state.
    pub fn busy(&self) -> bool {
        self.watch != Watch::Off || self.jobs.iter().any(|job| *job != Job::Read)
    }

    pub fn ask_color(&mut self) {
        if self.finish.is_none() {
            self.finish = Some(Finish::default());
            self.order(COLOR, Value::Null, Job::Read);
        }
    }

    /// In a few words, for the first screen: the keys, the macros and the lights. The keyboard is only read when its
    /// page opens, so before that it is what each one is for.
    pub fn summary(&self) -> [String; 3] {
        let Some(known) = &self.known else {
            return ["Mudar funções", "Gravar e usar", "Cores e efeitos"].map(String::from);
        };
        let changed = known
            .keys
            .iter()
            .zip(&known.default_keys)
            .filter(|(now, first)| now != first)
            .count();
        let macros = known.macros.iter().filter(|one| !one.events.is_empty()).count();
        let count = |count: usize, none: &str, name: &str| match count {
            0 => none.into(),
            1 => format!("1 {name}"),
            _ => format!("{count} {name}s"),
        };
        let light = umbra_keyboard::codec::LIGHT_MODES.get(known.settings.mode as usize);
        [
            count(changed, "De fábrica", "mudada"),
            count(macros, "Nenhuma", "salva"),
            light.map_or("", |(_, name, ..)| name).into(),
        ]
    }

    /// The color of the drawing.
    pub fn finish(&self) -> Finish {
        self.finish.unwrap_or_default()
    }

    pub fn listening(&self) -> bool {
        self.watch != Watch::Off || self.studio.as_ref().is_some_and(|(_, studio)| studio.recording)
    }

    /// Another program took the keyboard.
    pub fn quiet(&mut self) {
        if let Some((_, studio)) = &mut self.studio {
            studio.stop();
        }
        if let Some(board) = &mut self.board {
            board.let_go();
        }
    }

    /// The person is typing: the keys of the drawing go down too. Says if there is something new to see.
    pub fn typed(&mut self, key: u8, down: bool) -> bool {
        let (Some(board), Some(known), Some(heard)) = (&mut self.board, &self.known, names::heard(key)) else {
            return false;
        };
        if self.watch != Watch::Off {
            return false;
        }
        let mut found = false;
        for (index, action) in known.keys.iter().enumerate() {
            if matches!(action, Action::Key { id } if id == heard) {
                board.press(index, down.then_some(f64::MAX));
                found = true;
                let caps = self.body.iter().flat_map(|body| &body.caps);
                if let (true, Some(cap)) = (down, caps.into_iter().find(|cap| cap.index == index)) {
                    self.lights.press(cap);
                }
            }
        }
        found
    }

    /// Closes what was open, and leaves the keyboard in its normal state. A macro that is not saved waits for the
    /// person.
    pub fn rest(&mut self) {
        self.quiet();
        self.watch(Watch::Off);
        self.advanced = None;
        self.selected.clear();
    }

    /// The page is about to be seen, or left.
    pub fn open(&mut self) {
        self.rest();
        self.forget();
        self.board = None;
        self.asked = false;
    }

    /// Closes the macro that has nothing to save.
    fn forget(&mut self) {
        if !self.macro_unsaved() {
            self.studio = None;
        }
    }

    fn watch(&mut self, watch: Watch) {
        if self.watch == watch {
            return;
        }
        self.watch = watch;
        (self.live, self.moved) = (Live::default(), None);
        if let Some(board) = &mut self.board {
            board.let_go();
        }
        let mode = match watch {
            Watch::Off => "off",
            Watch::Test => "test",
            Watch::Calibration => "calibration",
        };
        self.order(LIVE, json!({ "mode": mode }), Job::Watch);
    }

    pub fn feel(&mut self, live: Live) {
        if self.watch == Watch::Off {
            return;
        }
        let moved = live.values.iter().find(|(key, depth)| self.live.values.get(key) != Some(depth));
        self.moved = moved.map(|(key, _)| *key).or(self.moved);
        if let Some(board) = &mut self.board {
            for (key, depth) in &live.values {
                board.press(*key, Some(*depth).filter(|depth| *depth > 0.0));
            }
        }
        self.live = live;
    }

    pub fn receive(&mut self, answer: Answer) {
        let job = self.jobs.pop_front();
        // While a new one is being saved, the drawing already has it.
        if !self.jobs.contains(&Job::Color) {
            self.finish = Finish::ALL
                .iter()
                .zip(COLORS)
                .find(|(_, name)| *name == answer.color)
                .map(|(one, _)| one.0);
        }
        match answer.result {
            Ok(known) => {
                if known.is_some() {
                    (self.known, self.trouble) = (known, None);
                }
                match job {
                    Some(Job::Write(done)) => self.notice.say(done, true),
                    Some(Job::Finish(done)) => {
                        (self.advanced, self.studio) = (None, None);
                        self.notice.say(done, true);
                    }
                    _ => {}
                }
            }
            Err(why) if job == Some(Job::Read) => (self.known, self.trouble) = (None, Some(why)),
            Err(why) => {
                self.notice.say(format!("Não deu certo: {why}."), false);
                if job == Some(Job::Watch) {
                    self.watch = Watch::Off;
                }
                // Part of it may have been written.
                self.order(STATE, Value::Null, Job::Read);
            }
        }
    }

    /// Without the keyboard there is nothing to show, and the next one has to be read.
    pub fn follow(&mut self, plugged: bool) {
        if !plugged {
            self.asked = false;
            (self.known, self.trouble) = (None, None);
            (self.advanced, self.watch) = (None, Watch::Off);
            self.forget();
            self.selected.clear();
        }
    }

    /// The name printed on a key.
    fn printed(&self, index: usize) -> String {
        let key = self.known.as_ref().and_then(|known| known.default_keys.get(index));
        key.map(names::on_key).unwrap_or_default()
    }

    /// A click on a key does something in this section.
    fn clickable(&self) -> bool {
        self.known.is_some()
            && match self.section {
                KEYS => true,
                TRAVEL => self.watch == Watch::Off,
                ADVANCED => self.advanced.is_some(),
                LIGHTS => self.lights.painting(),
                _ => false,
            }
    }

    fn click(&mut self, index: usize) {
        let Some(known) = self.known.clone() else { return };
        match self.section {
            KEYS if self.selected == [index] => self.selected.clear(),
            KEYS => self.selected = vec![index],
            TRAVEL => self.toggle(&known, index),
            ADVANCED => self.pick(&known, index),
            LIGHTS => self.paint(vec![index]),
            _ => {}
        }
    }

    /// `section` is the one open in the menu.
    pub fn draw(&mut self, ui: &mut Ui, (sheet, corners): (Rect, CornerRadius), section: usize, plugged: bool, accent: Color32) -> Table {
        self.ask_color();
        if plugged && !self.asked {
            self.asked = true;
            // What is known may be old: the keyboard changes its own keys with Fn + X and Fn + Z.
            let path = if self.known.is_some() { "api/reload" } else { STATE };
            self.order(path, Value::Null, Job::Read);
        }
        if let (Some(known), true) = (&self.known, self.idle()) {
            self.lights.follow(known);
        }
        if section != self.section {
            self.rest();
            self.section = section;
            if section != MACROS {
                self.forget();
            }
        }
        let studio = section == MACROS && self.studio.is_some() && self.known.is_some();
        let hidden = ui.ctx().animate_bool_with_time(Id::new("studio"), studio, 0.16);
        let whole_ui = ui;
        let ui = &mut whole_ui.new_child(UiBuilder::new().max_rect(sheet).id_salt("keyboard page"));
        ui.multiply_opacity(1.0 - hidden);
        if studio {
            ui.disable();
        }
        if !studio && self.question.is_none() && ui.input(|input| input.key_pressed(Key::Escape)) {
            self.back();
        }

        let split = (sheet.bottom() - (sheet.height() * 0.42).clamp(250.0, 320.0)).round();
        let scale = ui.ctx().pixels_per_point();
        let area = sheet.with_max_y(split - 1.0).round_to_pixels(scale);
        let p = ui.painter().with_clip_rect(sheet);
        let top = CornerRadius { sw: 0, se: 0, ..corners };
        stage::place(&p, area, top);

        let (now, aspect) = (ui.input(|input| input.time), area.width() / area.height());
        let view = if self.watch == Watch::Off { section } else { board::LIVE };
        let body = self.body.get_or_insert_with(|| Rc::new(Body::new())).clone();
        let mut board = self.board.take().unwrap_or_else(|| Board::new(body.clone(), view, aspect));
        board.see(view, now);
        let clickable = self.clickable();
        let stage = ui.interact(area, Id::new("keyboard"), Sense::click_and_drag());
        let touch = board.touch(ui, &stage, area, clickable);
        if board.advance(now, aspect) {
            match board.calm() {
                true => stage::again(ui, SWAY_PACE),
                false => ui.ctx().request_repaint(),
            }
        }
        // The lights only move while the person is here to see them.
        let seen = hidden < 1.0 && ui.input(|input| input.focused) && !still(ui);
        if let (Some(known), true) = (&self.known, seen)
            && self.lights.advance(now, known)
        {
            stage::again(ui, LIGHTS_PACE);
        }
        if let (Some(index), true) = (touch.clicked, clickable) {
            self.click(index);
        }

        let open = board.inside().map_or(0.0, |inside| inside.out());
        let mut title = p.clone();
        title.multiply_opacity(1.0 - open);
        let (name, about) = SECTIONS[section];
        match self.finish() {
            Finish::White => heading_over(&title, sheet, name, about), // the strap passes behind it
            _ => heading(&title, sheet, name, about),
        }
        let dress = self.dress(ui, &p, area, &mut board, touch.pointed.filter(|_| clickable), accent);
        let shot = board.shot(dress);
        part_names(&p, area, &mut board);
        self.controls(ui, area, &mut board, clickable);
        let table = Table {
            keyboard: body.model.clone(),
            inner: board.inner(),
            triangles: body.triangles.clone(),
            shot,
            size: [area.width(), area.height()].map(|side| (side * scale).round() as u32),
        };
        self.board = Some(board);

        p.hline(sheet.x_range().shrink(PAD), split, Stroke::new(1.0, LINE));
        let strip = Rect::from_min_max(pos2(sheet.left() + PAD, split + 14.0), sheet.max - vec2(PAD, 12.0));
        match self.known.clone() {
            Some(known) => arrive(ui, "keyboard", [0, section], |ui| match section {
                KEYS => self.key_options(ui, strip, &known),
                TRAVEL => self.travel_options(ui, sheet, strip, &known),
                ADVANCED => self.advanced_options(ui, strip, &known),
                MACROS => self.macro_options(ui, strip, &known),
                LIGHTS => self.light_options(ui, strip, &known),
                _ => self.setup_options(ui, strip, &known),
            }),
            None => self.missing(ui, strip, plugged),
        }
        arrive(whole_ui, "studio", [usize::from(studio), 0], |ui| {
            if let (true, Some(known)) = (studio, self.known.clone()) {
                self.macro_studio(ui, sheet, &known);
            }
        });
        table
    }

    /// The keys that are chosen in this section.
    fn chosen(&self) -> &[usize] {
        self.advanced.as_ref().map_or(&self.selected, |draft| &draft.keys)
    }

    /// What can be done with the drawing itself, over its lower edge.
    fn controls(&mut self, ui: &mut Ui, area: Rect, board: &mut Board, clickable: bool) {
        let line = Rect::from_min_max(pos2(area.left() + PAD, area.bottom() - 38.0), area.max - vec2(PAD, 8.0));
        let open = board.inside().map(|inside| (inside.opening(), inside.wanted));
        let opening = open.is_some_and(|(opening, _)| opening);
        let mut right = line.right();
        let mut press = |ui: &mut Ui, name: &str| {
            let button = Rect::from_min_max(pos2(right - 124.0, line.top()), pos2(right, line.bottom()));
            right = button.left() - 8.0;
            button_in(ui, button, name, Kind::Plain)
        };
        if press(ui, if opening { "Montar de novo" } else { "Ver por dentro" }) {
            if opening {
                board.put_back();
            } else {
                board.take_apart(self.chosen().first().copied().unwrap_or(SHOWN));
            }
            ui.ctx().request_repaint();
        }
        if board.lifted() && press(ui, "Pousar na mesa") {
            board.land();
            ui.ctx().request_repaint();
        }
        let p = ui.painter();
        let hint = match opening {
            true => OPEN_HINT,
            false if clickable => CLICK_HINT,
            false => HINT,
        };
        let hint = fitted(p, hint, text(12.0), GRAY, right - line.left());
        p.galley(pos2(line.left(), line.center().y - hint.size().y / 2.0), hint, GRAY);

        let Some((true, wanted)) = open else { return };
        let row = Rect::from_center_size(pos2(area.center().x, line.top() - 16.0), vec2(150.0, 20.0));
        p.text(
            row.left_center() - vec2(12.0, 0.0),
            Align2::RIGHT_CENTER,
            "Montado",
            text(12.5),
            DIM,
        );
        p.text(
            row.right_center() + vec2(12.0, 0.0),
            Align2::LEFT_CENTER,
            "Separado",
            text(12.5),
            DIM,
        );
        let response = ui.interact(row, Id::new("apart"), Sense::click_and_drag());
        let track = row.x_range().shrink(7.0);
        let held = response.is_pointer_button_down_on() || response.clicked();
        let new = response.interact_pointer_pos().filter(|_| held);
        let wanted = new.map_or(wanted, |at| ((at.x - track.min) / track.span()).clamp(0.0, 1.0) as f64);
        if new.is_some() {
            board.spread(wanted);
            ui.ctx().request_repaint();
        }
        let (p, accent, y) = (ui.painter(), tint(ui), row.center().y);
        let x = egui::lerp(track.min..=track.max, wanted as f32);
        let bar = |to: f32| Rect::from_min_max(pos2(row.left(), y - 2.0), pos2(to, y + 2.0));
        p.rect_filled(bar(row.right()), 2, BORDER);
        p.rect_filled(bar(x), 2, accent);
        p.circle_filled(pos2(x, y), 7.0 + hover(ui, &response), accent);
    }

    /// Esc closes one thing at a time.
    fn back(&mut self) {
        if self.listening() {
            return;
        }
        if let Some(board) = self.board.as_mut()
            && board.inside().is_some_and(|inside| inside.opening())
        {
            return board.put_back();
        }
        match &mut self.advanced {
            Some(draft) if draft.picking.is_some() => draft.picking = None,
            Some(_) => self.advanced = None,
            None => self.selected.clear(),
        }
    }

    fn missing(&mut self, ui: &mut Ui, strip: Rect, plugged: bool) {
        let (what, how) = match &self.trouble {
            _ if !plugged => ("Teclado desconectado", "Ligue o cabo USB e ele aparece aqui sozinho".into()),
            None => ("Lendo o teclado…", String::new()),
            Some(why) => ("Não consegui ler o teclado", format!("Motivo: {why}")),
        };
        let p = ui.painter();
        let middle = strip.center() - vec2(0.0, 30.0);
        p.text(middle, Align2::CENTER_CENTER, what, semibold(15.0), TEXT);
        p.text(middle + vec2(0.0, 24.0), Align2::CENTER_CENTER, how, text(13.0), DIM);
        let again = Rect::from_center_size(middle + vec2(0.0, 64.0), vec2(150.0, 32.0));
        if self.trouble.is_some() && button_in(ui, again, "Tentar de novo", Kind::Plain) {
            self.trouble = None;
            self.order(STATE, Value::Null, Job::Read);
        }
    }

    /// What is written over a key in this section.
    fn tag(&self, known: &Known, index: usize) -> Option<Tag> {
        let tag = |text: String, mark| Some(Tag { text, mark });
        let now = known.keys.get(index)?;
        match self.section {
            _ if self.watch != Watch::Off => None,
            KEYS if self.keys.with_fn => {
                let now = known.fn_keys.get(index).filter(|action| **action != Action::Empty)?;
                let same = known.fn_default.get(index) == Some(now);
                tag(names::tag(now), if same { Mark::Plain } else { Mark::Changed })
            }
            KEYS if known.default_keys.get(index) != Some(now) => tag(names::tag(now), Mark::Changed),
            TRAVEL => {
                let travel = known.travel.get(index)?;
                tag(travel::number(travel.press), if travel.rapid { Mark::Bolt } else { Mark::Plain })
            }
            ADVANCED if matches!(now, Action::Advanced { .. }) => tag(names::tag(now), Mark::Changed),
            MACROS if matches!(now, Action::Macro { .. }) => tag(names::tag(now), Mark::Changed),
            _ => None,
        }
    }

    /// Colors the keys, lights them, and writes over them.
    fn dress(&self, ui: &Ui, p: &Painter, area: Rect, board: &mut Board, pointed: Option<usize>, accent: Color32) -> Dress {
        let body = self.body.as_ref().expect("made before");
        let known = self.known.as_deref();
        let chosen = self.chosen();
        let open = board.inside().map_or(0.0, |inside| inside.out());
        let mut p = p.with_clip_rect(area);
        p.multiply_opacity(1.0 - open);

        let finish = self.finish();
        let mut dress = Dress {
            finish,
            ..Default::default()
        };
        if let Some(known) = known {
            dress.power = self.lights.level(known);
            let lights = body.caps.iter().map(|cap| self.lights.glow(known, cap).map(as_light));
            dress.lights = lights.collect();
        }
        let size = board.key_size().map_or(0.0, |share| share * area.width());
        for cap in &body.caps {
            let index = cap.index;
            let animate = |name, on: bool| ui.ctx().animate_bool_with_time(Id::new((name, index)), on, 0.12);
            let mut color = |color: Color32, amount: f32, glow: f32, ink: f32| {
                if amount > 0.0 {
                    dress.tints.push(Tint {
                        index,
                        color: as_light(color),
                        amount,
                        glow,
                        ink,
                    });
                }
            };
            let depth = self.live.values.get(&index).copied().unwrap_or(0.0);
            let press = known.and_then(|known| known.travel.get(index)).map(|travel| travel.press);
            let fired = self.watch == Watch::Test && press.is_some_and(|press| depth >= press);
            let pointed = animate("pointed", pointed == Some(index));
            let on = animate("lit", chosen.contains(&index));
            if fired || self.live.calibrated.contains(&index) {
                color(GREEN, 0.6, 0.22, 1.0);
            } else {
                let lighter = if finish == Finish::White { 0.35 } else { 0.07 };
                color(Color32::WHITE, lighter * pointed * (1.0 - on), 0.0, 0.0);
                color(accent, 0.6 * on, 0.22 * on, on);
            }

            let Some(tag) = known.and_then(|known| self.tag(known, index)) else {
                continue;
            };
            dress.tagged.push(index);
            // Over a light key everything is dark. A chosen one already has the accent color.
            let changed = tag.mark == Mark::Changed;
            let bright = on > 0.5 || finish == Finish::White;
            let pen = Pen {
                ink: if changed || bright { ON_ACCENT } else { TEXT },
                pill: (changed && on <= 0.5).then_some(accent),
                bolt: (tag.mark == Mark::Bolt).then_some(if bright { ON_ACCENT } else { accent }),
            };
            let place = |across, along| {
                let [x, y] = board.on_top(index, across, along)?;
                Some(area.lerp_inside(vec2(x, y)))
            };
            let room = size * cap.half as f32 / HALF;
            if cap.long {
                dress.named.push(index);
                if let (Some(left), Some(right)) = (place(-1.0, -0.7), place(1.0, -0.7)) {
                    let plain = Pen {
                        pill: None,
                        bolt: None,
                        ink: if bright { ON_ACCENT } else { TEXT },
                    };
                    write(&p, [left, right], &self.printed(index), plain, size * 0.27, room);
                }
            }
            if let (Some(left), Some(right)) = (place(-1.0, 0.95), place(1.0, 0.95)) {
                write(&p, [left, right], &tag.text, pen, size * 0.27, room);
            }
        }
        dress
    }

    /// The end of the menu: how the last change went.
    pub fn footer(&mut self, ui: &mut Ui, side: Rect) {
        let writing = self.jobs.iter().any(|job| matches!(job, Job::Write(_) | Job::Finish(_)));
        let (about, color) = match self.notice.now(ui) {
            _ if writing => ("Gravando no teclado…", DIM),
            Some(notice) => notice,
            None => return,
        };
        let area = Rect::from_min_max(pos2(side.left() + 18.0, side.top()), side.max - vec2(18.0, 20.0));
        let galley = ui.painter().layout(about.into(), text(12.5), color, area.width());
        ui.painter()
            .galley(pos2(area.left(), area.bottom() - galley.size().y), galley, color);
    }

    /// The question, over everything else in the sheet.
    pub fn answer(&mut self, ui: &mut Ui, sheet: Rect, round: CornerRadius) {
        if let Some(question) = dialog::ask(&mut self.question, ui, sheet, round) {
            match question.then {
                // The editor closes with it, if there is one open.
                Then::Order(path, body, done) if self.studio.is_some() => self.order(path, body, Job::Finish(done)),
                Then::Order(path, body, done) => self.order(path, body, Job::Write(done)),
                Then::Leave => self.studio = None,
                Then::Close => (self.studio, self.close) = (None, true),
            }
        }
    }
}

/// Each size of the letters takes memory, so there are only a few.
fn half_steps(size: f32) -> f32 {
    (size * 2.0).round() / 2.0
}

/// Text in the middle of a line across a key, smaller if it has to be, that turns with it.
fn write(p: &Painter, [left, right]: [Pos2; 2], text: &str, pen: Pen, size: f32, room: f32) {
    let size = half_steps(size.clamp(9.0, 16.0));
    let (middle, angle) = (left.lerp(right, 0.5), (right - left).angle());
    let wide = p.layout_no_wrap(text.into(), semibold(size), pen.ink).size().x;
    // The top is narrower than the key.
    let size = half_steps(size * (room * 0.6 / wide).clamp(0.65, 1.0));
    let galley = fitted(p, text, semibold(size), pen.ink, room * 0.84);
    let along = egui::Vec2::angled(angle);
    // The bolt and the number are in the middle together.
    let at = middle - along * if pen.bolt.is_some() { size * 0.32 } else { 0.0 };
    let wide = galley.size().x;
    if let Some(color) = pen.pill {
        let pill = Rect::from_center_size(at, galley.size() + vec2(size * 0.7, -size * 0.1));
        p.add(RectShape::filled(pill, size * 0.4, color).with_angle(angle));
    }
    let centered = |at: Pos2, galley: std::sync::Arc<egui::Galley>, color| {
        let corner = at - galley.size() / 2.0;
        p.add(TextShape::new(corner, galley, color).with_angle_and_anchor(angle, Align2::CENTER_CENTER));
    };
    centered(at, galley, pen.ink);
    if let Some(color) = pen.bolt {
        let bolt = p.layout_no_wrap("\u{E945}".into(), icon(half_steps(size * 0.62)), color);
        centered(at + along * (wide / 2.0 + size * 0.42), bolt, color);
    }
}

/// The names of the pieces of an open key, each with a line to its piece.
fn part_names(p: &Painter, area: Rect, board: &mut Board) {
    let shown = board.inside().map_or(0.0, |inside| inside.named());
    if shown == 0.0 {
        return;
    }
    let mut p = p.with_clip_rect(area);
    p.multiply_opacity(shown);
    let stroke = Stroke::new(1.0, Color32::from_white_alpha(97));
    for name in &board.names {
        let y = |share: f32| area.top() + share * area.height();
        let (x, top, low) = (area.left() + name.x * area.width(), y(name.top), y(name.low));
        let [above, below] = name.board.map_or([top, low], |board| board.map(y));
        let inside = (low - top) * 0.12;
        let (edge, end, align, gap) = if name.above {
            (above - 16.0 - name.row * 24.0, top + inside, Align2::CENTER_BOTTOM, -2.0)
        } else {
            (below + 16.0, low - inside, Align2::CENTER_TOP, 2.0)
        };
        p.vline(x, egui::Rangef::new(edge.min(end), edge.max(end)), stroke);
        p.text(pos2(x, edge + gap), align, name.text, text(12.5), TEXT);
    }
}

fn as_light(color: Color32) -> [f32; 3] {
    board::light(u32::from_be_bytes([0, color.r(), color.g(), color.b()]))
}

/// The title of the strip: a name and something about it. Gives what is left at the right.
fn title(ui: &mut Ui, name: &str, about: &str, right: f32) -> Rect {
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
    let p = ui.painter();
    let left = area.width() - right;
    let name = fitted(p, name, semibold(16.0), TEXT, left);
    let x = area.left() + name.size().x + 14.0;
    p.galley(pos2(area.left(), area.center().y - name.size().y / 2.0), name, TEXT);
    let about = fitted(p, about, text(13.0), DIM, (area.left() + left - x).max(0.0));
    p.galley(pos2(x, area.center().y - about.size().y / 2.0 + 1.0), about, DIM);
    area.with_min_x(area.right() - right)
}

/// Columns whose widths add up to 1.
fn columns<const N: usize>(strip: Rect, parts: [f32; N]) -> [Rect; N] {
    let gap = (strip.width() * 0.037).min(34.0);
    let room = strip.width() - gap * (N - 1) as f32;
    let mut left = strip.left();
    parts.map(|part| {
        let one = Rect::from_min_size(pos2(left, strip.top()), vec2(room * part, strip.height()));
        left = one.right() + gap;
        one
    })
}

const THIRD: f32 = 1.0 / 3.0;
