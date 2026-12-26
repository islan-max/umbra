//! The keyboard in 3D, with its options underneath.
mod advanced;
mod keys;
mod lights;
pub mod link;
mod macros;
mod names;
mod setup;
mod travel;

use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use egui::emath::GuiRounding;
use egui::{Align2, Color32, CornerRadius, CursorIcon, Id, Key, Painter, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2};
use serde_json::{Value, json};
use umbra_gfx::{Camera, Look, Model, Tint, View};
use umbra_keyboard::codec::Action;

use crate::devices::{Device, Order};
use crate::dialog::{self, Notice, Question};
use crate::stage::{self, Orbit, Picture};
use crate::theme::*;
use crate::ui::heading;
use crate::widgets::{Kind, button_in, fitted};
use link::{Answer, Known, LIVE, Live, STATE};

static FILE: &[u8] = include_bytes!("../../models/keyboard.glb");
const COLORS: &[(&str, u32)] = &[
    ("cap", 0x2A2A2E),
    ("case", 0x1B1B1E),
    ("clip", 0x202023),
    ("legend", 0xD6D6DA),
    ("print", 0x8C8C92),
];
/// The distance is relative to the one at which the whole keyboard fits.
const HOME: View = View {
    azimuth: 0.0,
    polar: 0.30,
    distance: 1.0,
    turn: 0.0,
};
/// The model is this much smaller than the keyboard, whose size it has in centimeters.
const SCALE: f32 = 0.62;
/// How far down the letters go so the key covers them.
const COVERED: f32 = 0.3;
/// Half of a common key.
const HALF: f32 = 0.95 * SCALE;

/// In the order of the menu.
const SECTIONS: [(&str, &str); 6] = [
    ("Teclas", "Clique numa tecla para mudar o que ela faz"),
    ("Sensibilidade", "Clique nas teclas que quer ajustar"),
    ("Avançadas", "Funções que só um teclado magnético faz"),
    ("Macros", "Uma sequência que uma tecla só repete"),
    ("Luzes", "Cores e efeitos do teclado"),
    ("Ajustes", "Opções gerais e cópias de segurança"),
];
const KEYS: usize = 0;
const TRAVEL: usize = 1;
const ADVANCED: usize = 2;
const MACROS: usize = 3;
const LIGHTS: usize = 4;

/// The keys of games.
const WASD: [usize; 4] = [17, 30 + 1, 32, 33];

/// One key of the model. `index` is its position in the memory of the keyboard.
struct Cap {
    index: usize,
    key: usize,
    legend: Option<usize>,
    print: Option<usize>,
    /// The piece of the plate under it, that shows its light.
    plate: Option<usize>,
    /// The letters go down to where the program writes.
    long: bool,
    /// The middle of its top, and half of its width.
    top: [f32; 3],
    half: f32,
}

struct Body {
    model: Rc<Model>,
    caps: Vec<Cap>,
}

impl Body {
    fn new() -> Self {
        let model = Rc::new(Model::new(FILE).expect("keyboard.glb"));
        let caps = (0..80).filter_map(|index| {
            let part = |name: &str| model.part(&format!("{name}_{index}"));
            let key = part("key")?;
            let [low, high] = model.corners(key);
            let top = [(low[0] + high[0]) / 2.0, high[1], (low[2] + high[2]) / 2.0];
            let legend = part("legend");
            Some(Cap {
                index,
                key,
                legend,
                print: part("print"),
                plate: part("plate"),
                long: legend.is_some_and(|legend| model.corners(legend)[1][2] > top[2]),
                top,
                half: (high[0] - low[0]) / 2.0,
            })
        });
        Self {
            caps: caps.collect(),
            model,
        }
    }
}

/// What a yes does.
enum Then {
    Order(&'static str, Value, &'static str),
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
    color: Color32,
    /// A small bolt at its side.
    bolt: bool,
}

pub struct Page {
    /// Read from the file when the page is first seen.
    body: Option<Body>,
    orbit: Orbit,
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
    recorder: Option<macros::Draft>,
    lights: lights::Draft,
    question: Option<Question<Then>>,
    notice: Notice,
    pub orders: Vec<Order>,
}

impl Default for Page {
    fn default() -> Self {
        Self {
            body: None,
            orbit: Orbit::new(HOME),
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
            recorder: None,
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

    pub fn listening(&self) -> bool {
        self.watch != Watch::Off || self.recorder.as_ref().is_some_and(|one| one.recording)
    }

    /// Another program took the keyboard.
    pub fn quiet(&mut self) {
        if let Some(one) = &mut self.recorder {
            one.stop();
        }
    }

    pub fn hear(&mut self, key: u8, down: bool, at: Instant) {
        let (Some(one), Some(known)) = (&mut self.recorder, &self.known) else {
            return;
        };
        if let Some(id) = names::heard(key)
            && !one.hear(known, id, down, at)
        {
            self.notice.say("A memória de macros do teclado encheu.", false);
        }
    }

    /// Closes what was open, and leaves the keyboard in its normal state.
    pub fn rest(&mut self) {
        self.quiet();
        self.watch(Watch::Off);
        (self.advanced, self.recorder) = (None, None);
        self.selected.clear();
    }

    /// The page is about to be seen.
    pub fn open(&mut self) {
        self.rest();
        self.asked = false;
    }

    fn watch(&mut self, watch: Watch) {
        if self.watch == watch {
            return;
        }
        self.watch = watch;
        (self.live, self.moved) = (Live::default(), None);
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
        self.live = live;
    }

    pub fn receive(&mut self, answer: Answer) {
        let job = self.jobs.pop_front();
        match answer.result {
            Ok(known) => {
                if known.is_some() {
                    (self.known, self.trouble) = (known, None);
                }
                match job {
                    Some(Job::Write(done)) => self.notice.say(done, true),
                    Some(Job::Finish(done)) => {
                        (self.advanced, self.recorder) = (None, None);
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
            (self.advanced, self.recorder, self.watch) = (None, None, Watch::Off);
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
    pub fn draw(&mut self, ui: &mut Ui, sheet: Rect, section: usize, plugged: bool, accent: Color32) -> Picture {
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
            self.orbit.leave(ui.input(|input| input.time));
        }
        if self.question.is_none() && ui.input(|input| input.key_pressed(Key::Escape)) {
            self.back();
        }

        let p = ui.painter().with_clip_rect(sheet);
        heading(&p, sheet, SECTIONS[section].0, SECTIONS[section].1);
        let split = (sheet.bottom() - (sheet.height() * 0.42).clamp(250.0, 320.0)).round();
        let scale = ui.ctx().pixels_per_point();
        let area = Rect::from_min_max(sheet.min + vec2(EDGE, 68.0), pos2(sheet.right() - EDGE, split - 1.0)).round_to_pixels(scale);
        let aspect = area.width() / area.height();
        stage::place(&p, area);

        let body = self.body.get_or_insert_with(Body::new);
        let model = body.model.clone();
        let stage = ui.interact(area, Id::new("keyboard"), Sense::click_and_drag());
        self.orbit.follow(ui, &stage, 1.3, HOME);
        let view = View {
            distance: self.orbit.distance() * 22.5f32.max(58.0 / aspect),
            ..self.orbit.view
        };
        let camera = Camera::new(&view, model.middle, aspect);
        let pointed = stage.hover_pos().filter(|_| !stage.dragged()).and_then(|at| {
            let place = (at - area.min) / area.size();
            let part = model.pick(&camera, [place.x, place.y])?;
            let on = |cap: &&Cap| [Some(cap.key), cap.legend, cap.print].contains(&Some(part));
            body.caps.iter().find(on).map(|cap| cap.index)
        });
        let pointed = pointed.filter(|_| self.clickable());
        if stage.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        } else if pointed.is_some() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        } else if stage.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
        }
        if stage.clicked()
            && let Some(index) = pointed
        {
            self.click(index);
        }

        let look = self.look(ui, &p, area, &camera, pointed, accent);
        p.hline(sheet.x_range().shrink(PAD), split, Stroke::new(1.0, LINE));
        let strip = Rect::from_min_max(pos2(sheet.left() + PAD, split + 14.0), sheet.max - vec2(PAD, 12.0));
        match self.known.clone() {
            Some(known) => match section {
                KEYS => self.key_options(ui, strip, &known),
                TRAVEL => self.travel_options(ui, sheet, strip, &known),
                ADVANCED => self.advanced_options(ui, strip, &known),
                MACROS => self.macro_options(ui, strip, &known),
                LIGHTS => self.light_options(ui, strip, &known),
                _ => self.setup_options(ui, strip, &known),
            },
            None => self.missing(ui, strip, plugged),
        }
        Picture {
            view,
            look,
            size: [area.width(), area.height()].map(|side| (side * scale).round() as u32),
            model,
        }
    }

    /// Esc closes one thing at a time.
    fn back(&mut self) {
        if self.listening() {
            return;
        }
        match &mut self.advanced {
            Some(draft) if draft.picking.is_some() => draft.picking = None,
            Some(_) => self.advanced = None,
            None if self.recorder.is_some() => self.recorder = None,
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
    fn tag(&self, known: &Known, index: usize, accent: Color32) -> Option<Tag> {
        let plain = |text: String, color| Tag { text, color, bolt: false };
        let now = known.keys.get(index)?;
        match self.section {
            TRAVEL if self.watch == Watch::Calibration => None,
            KEYS if self.keys.with_fn => {
                let now = known.fn_keys.get(index).filter(|action| **action != Action::Empty)?;
                let same = known.fn_default.get(index) == Some(now);
                Some(plain(names::tag(now), if same { TEXT } else { accent }))
            }
            KEYS if known.default_keys.get(index) != Some(now) => Some(plain(names::tag(now), accent)),
            TRAVEL => {
                let travel = known.travel.get(index)?;
                Some(Tag {
                    text: travel::number(travel.press),
                    color: TEXT,
                    bolt: travel.rapid,
                })
            }
            ADVANCED if matches!(now, Action::Advanced { .. }) => Some(plain(names::tag(now), accent)),
            MACROS if matches!(now, Action::Macro { .. }) => Some(plain(names::tag(now), accent)),
            _ => None,
        }
    }

    /// Colors the keys, moves them, and writes over them.
    fn look(&self, ui: &Ui, p: &Painter, area: Rect, camera: &Camera, pointed: Option<usize>, accent: Color32) -> Look {
        let body = self.body.as_ref().expect("made before");
        let known = self.known.as_deref();
        let chosen = self.advanced.as_ref().map_or(&self.selected, |draft| &draft.keys);
        // The writing does not turn with the keyboard, so it leaves when that would look wrong.
        let View { azimuth, polar, .. } = self.orbit.view;
        let away = azimuth.sin().abs().max(if azimuth.cos() < 0.0 { 1.0 } else { 0.0 });
        let written = ((0.75 - away) / 0.25).min((1.15 - polar) / 0.2).clamp(0.0, 1.0);
        let mut p = p.with_clip_rect(area);
        p.multiply_opacity(written);

        let mut look = Look {
            colors: COLORS,
            ..Default::default()
        };
        let mut tint = |part: Option<usize>, color: Color32, amount: f32| {
            if let (Some(part), true) = (part, amount > 0.0) {
                let color = [color.r(), color.g(), color.b()];
                look.tints.push(Tint { part, color, amount });
            }
        };
        for cap in &body.caps {
            let on = chosen.contains(&cap.index);
            let goal = match pointed {
                _ if on => 0.55,
                Some(index) if index == cap.index => 0.16,
                _ => 0.0,
            };
            let lit = ui.ctx().animate_value_with_time(Id::new(("lit", cap.index)), goal, 0.12);
            let depth = self.live.values.get(&cap.index).copied().unwrap_or(0.0);
            let press = known
                .and_then(|known| known.travel.get(cap.index))
                .map_or(f64::MAX, |travel| travel.press);
            let calibrated = self.live.calibrated.contains(&cap.index);
            let fired = self.watch == Watch::Test && depth >= press;
            match (calibrated, fired) {
                (true, _) => tint(Some(cap.key), GREEN, 0.5),
                (_, true) => tint(Some(cap.key), accent, 0.55),
                _ => tint(Some(cap.key), accent, lit),
            }
            let light = on || calibrated || fired;
            if let Some(color) = known
                .filter(|_| self.section == LIGHTS)
                .and_then(|known| self.lights.glow(known, cap))
            {
                tint(cap.legend, color, 1.0);
                tint(cap.print, color, 0.7);
                tint(cap.plate, color, 0.9);
            }

            let tag = known.and_then(|known| self.tag(known, cap.index, accent));
            let named = light || cap.long && tag.is_some();
            let sunk = depth as f32 / 10.0 * SCALE;
            let covered = |covered: bool| sunk + if covered && written > 0.5 { COVERED } else { 0.0 };
            for (part, depth) in [
                (Some(cap.key), sunk),
                (cap.legend, covered(named)),
                (cap.print, covered(light || tag.is_some())),
            ] {
                if let (Some(part), true) = (part, depth > 0.0) {
                    look.sunk.push((part, depth));
                }
            }

            if written == 0.0 || !(light || tag.is_some()) {
                continue;
            }
            let place = |x: f32| {
                let [x, y] = camera.project([cap.top[0] + x, cap.top[1] - sunk, cap.top[2]]);
                area.lerp_inside(vec2(x, y))
            };
            let middle = place(0.0);
            let unit = place(HALF).x - place(-HALF).x;
            let size = (unit * 0.27).clamp(9.0, 16.0);
            let room = unit * cap.half / HALF;
            if named {
                let color = if light { ON_ACCENT } else { TEXT };
                write(&p, middle - vec2(0.0, unit * 0.2), &self.printed(cap.index), size, color, room);
            }
            if let Some(tag) = tag {
                let color = if light { ON_ACCENT } else { tag.color };
                // The bolt and the number are in the middle together.
                let at = middle + vec2(if tag.bolt { -size * 0.32 } else { 0.0 }, unit * 0.2);
                let wide = write(&p, at, &tag.text, size, color, room);
                if tag.bolt {
                    let at = at + vec2(wide / 2.0 + size * 0.42, 0.0);
                    let color = if light { color } else { accent };
                    p.text(at, Align2::CENTER_CENTER, "\u{E945}", icon(half_steps(size * 0.62)), color);
                }
            }
        }
        look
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
            let Then::Order(path, body, done) = question.then;
            self.order(path, body, Job::Write(done));
        }
    }
}

/// Each size of the letters takes memory, so there are only a few.
fn half_steps(size: f32) -> f32 {
    (size * 2.0).round() / 2.0
}

/// Text in the middle of a key, smaller if it has to be. Gives its width.
fn write(p: &Painter, at: Pos2, text: &str, size: f32, color: Color32, room: f32) -> f32 {
    let size = half_steps(size);
    let wide = p.layout_no_wrap(text.into(), semibold(size), color).size().x;
    // The top is narrower than the key.
    let size = half_steps(size * (room * 0.57 / wide).clamp(0.65, 1.0));
    let galley = fitted(p, text, semibold(size), color, room * 0.88);
    let size = galley.size();
    p.galley(at - size / 2.0, galley, color);
    size.x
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
