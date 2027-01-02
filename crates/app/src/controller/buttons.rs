//! What each button does in the computer: the names around the controller, and the options at the side.
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use egui::emath::GuiRounding;
use egui::{Color32, CornerRadius, CursorIcon, Id, Key, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use serde_json::json;
use umbra_controller::map::{Action, HOLDER, Macro, Map, STICKS, Spot, TOUCH, When};
use umbra_controller::protocol::{BUTTONS, Input};
use umbra_controller::ready::{self, Ready};
use umbra_core::Mode;
use umbra_gfx::{Camera, Model};

use super::{Page, link, parts};
use crate::dialog::{self, Question};
use crate::mouse::edit::title;
use crate::names;
use crate::steps::{self, Holding, Listen, Press, Recorder};
use crate::theme::*;
use crate::widgets::{self as w, CHECK, Kind, OPEN};

/// The names from top to bottom, at the left and at the right of the controller, and then under it.
const LABELS: [(usize, &str); 20] = [
    (10, "L2"),
    (8, "L1"),
    (SHARE, "Share"),
    (0, "Seta cima"),
    (3, "Seta esquerda"),
    (1, "Seta direita"),
    (2, "Seta baixo"),
    (STICKS[0], "Analógico esq."),
    (14, "L3"),
    (11, "R2"),
    (9, "R1"),
    (13, "Options"),
    (7, "Y"),
    (6, "B"),
    (4, "X"),
    (5, "A"),
    (STICKS[1], "Analógico dir."),
    (15, "R3"),
    (TOUCH, "Touchpad"),
    (17, "Clique do touchpad"),
];
const SHARE: usize = 12;
const ROWS: usize = 9;
const LABEL: Vec2 = vec2(136.0, 42.0);
const STEP: f32 = 53.0;
/// From the edges of the sheet: to the first name, and to the end of the last ones.
const HEAD: f32 = 92.0;
const FOOT: f32 = 21.0;
const SIDE: f32 = 18.0;
/// The place the camera was chosen for: the room between the names, and the height of the picture.
const ROOM: [f32; 2] = [376.0, 618.0];
/// How far a stick goes to be chosen.
const FAR: f32 = 0.6;
const STEPS: usize = 2000;

#[derive(Clone, Copy, PartialEq)]
enum Group {
    Keys,
    /// One of `READY`.
    Ready(usize),
    Macro,
    /// Adding a key to the macro.
    Pick,
}

const READY: [(&str, &[Ready]); 3] = [
    ("Mouse", ready::MOUSE),
    ("Mídia e volume", ready::MEDIA),
    ("Atalhos do Windows", ready::WINDOWS),
];

pub struct Editor {
    pub map: Map,
    /// What was already sent to be saved.
    kept: Option<Map>,
    pub spot: usize,
    /// For the next function of a button that has none.
    when: When,
    group: Option<Group>,
    pub listen: Listen,
    holding: Holding,
    recorder: Recorder,
    /// The person is choosing a program for this one.
    asking: Option<usize>,
    question: Option<Question<()>>,
}

impl Default for Editor {
    fn default() -> Self {
        Self {
            map: Map::default(),
            kept: Some(Map::default()),
            spot: SHARE,
            when: When::default(),
            group: None,
            listen: Listen::Off,
            holding: Holding::default(),
            recorder: Recorder::default(),
            asking: None,
            question: None,
        }
    }
}

/// What the hands just started to use.
fn touched(before: &Input, input: &Input) -> Option<usize> {
    let pressed = input.buttons & !before.buttons & !(1 << HOLDER);
    let far = |input: &Input, side: usize| {
        let [x, y] = parts::place(input.sticks[side]);
        x.hypot(y) >= FAR
    };
    let leaned = || {
        (0..2)
            .find(|side| far(input, *side) && !far(before, *side))
            .map(|side| STICKS[side])
    };
    let finger = || (before.fingers == [None; 2] && input.fingers != [None; 2]).then_some(TOUCH);
    (0..BUTTONS.len())
        .find(|button| pressed >> button & 1 == 1)
        .or_else(leaned)
        .or_else(finger)
}

/// The button that has the part of the model.
fn button_of(spot: usize) -> usize {
    match spot {
        18 => 14,
        19 => 15,
        TOUCH => 17,
        button => button,
    }
}

fn name(spot: usize) -> &'static str {
    LABELS.iter().find(|(known, _)| *known == spot).map_or("", |(_, name)| name)
}

impl Editor {
    pub fn load(&mut self, map: Map) {
        (self.map, self.kept) = (map.clone(), Some(map));
    }

    /// It was not saved, so it has to go again.
    pub fn lost(&mut self) {
        self.kept = None;
    }

    pub fn quiet(&mut self) {
        self.listen = Listen::Off;
        self.holding = Holding::default();
    }

    pub fn rest(&mut self) {
        self.quiet();
        (self.group, self.question) = (None, None);
    }

    fn select(&mut self, spot: usize) {
        if self.spot != spot {
            self.rest();
            self.spot = spot;
        }
    }

    /// The controller in the hands chooses too.
    pub fn follow(&mut self, before: &Input, input: &Input) {
        if self.listen == Listen::Off && self.question.is_none() && self.asking.is_none() {
            touched(before, input).into_iter().for_each(|spot| self.select(spot));
        }
    }

    /// What has to be saved now, if there is something.
    pub fn changed(&mut self) -> Option<&Map> {
        if self.kept.as_ref() == Some(&self.map) {
            return None;
        }
        self.kept = Some(self.map.clone());
        Some(&self.map)
    }

    fn when(&self) -> When {
        self.map.of(self.spot).map_or(self.when, |spot| spot.when)
    }

    fn put(&mut self, spot: usize, action: Action) {
        let when = self.map.of(spot).map_or(self.when, |spot| spot.when);
        self.map.set(spot, Some(Spot { when, action }));
    }

    pub fn chose(&mut self, program: Option<std::path::PathBuf>) {
        if let (Some(spot), Some(path)) = (self.asking.take(), program) {
            self.put(spot, Action::Open { path });
        }
    }

    pub fn hear(&mut self, press: Press) {
        match self.listen {
            Listen::Combination => {
                if let Some((mods, key)) = self.holding.hear(&press) {
                    self.put(self.spot, Action::Key { mods, key });
                    self.quiet();
                }
            }
            Listen::Macro => self.record(press),
            Listen::Off => {}
        }
    }

    fn record(&mut self, press: Press) {
        let Some(one) = macro_at(&mut self.map, self.spot) else { return };
        self.recorder.pace(&mut one.events, press.at);
        if one.events.len() < STEPS {
            one.events.push(steps::step(press.key, press.down));
        } else {
            self.quiet();
        }
    }

    pub fn does(&self, spot: usize) -> String {
        match self.map.of(spot).map(|spot| &spot.action) {
            None => "Normal".into(),
            Some(Action::Key { mods, key }) => names::combination(*mods, *key),
            Some(Action::Ready { id }) => ready::find(id).map_or("Normal", |(_, name, _)| name).into(),
            Some(Action::Open { path }) => path.file_stem().unwrap_or_default().to_string_lossy().into(),
            Some(Action::Macro { id }) => match self.map.macro_of(id) {
                Some(one) => format!("Macro: {}", one.name),
                None => "Macro".into(),
            },
            Some(Action::Off) => "Desligar o controle".into(),
            Some(Action::Pointer { .. }) => "Mover o mouse".into(),
            Some(Action::Scroll { .. }) => "Rolar a página".into(),
            Some(Action::Arrows) => "Setas do teclado".into(),
            Some(Action::Letters) => "W A S D".into(),
        }
    }

    /// Says if the person has to choose a program.
    fn options(&mut self, ui: &mut Ui) -> bool {
        match self.group {
            None => return self.functions(ui),
            Some(Group::Keys) => self.keys(ui),
            Some(Group::Ready(list)) => {
                for (id, name, _) in READY[list].1 {
                    let on = matches!(self.map.of(self.spot), Some(Spot { action: Action::Ready { id: now }, .. }) if now == id);
                    if w::row(ui, name, "", if on { CHECK } else { "" }) {
                        self.put(self.spot, Action::Ready { id: (*id).into() });
                    }
                }
            }
            Some(Group::Macro) => self.macros(ui),
            Some(Group::Pick) => {
                let Some(key) = steps::any_key(ui) else { return false };
                self.group = Some(Group::Macro);
                if let Some(one) = macro_at(&mut self.map, self.spot).filter(|one| one.events.len() + 2 <= STEPS) {
                    one.events.extend([true, false].map(|down| steps::step(key, down)));
                }
            }
        }
        false
    }

    fn functions(&mut self, ui: &mut Ui) -> bool {
        let spot = self.spot;
        let mut when = self.when();
        w::group(ui, "Quando funciona");
        let held = if ui.available_width() < 230.0 {
            "Com o do meio"
        } else {
            "Segurando o do meio"
        };
        if let Some(i) = w::segments(ui, &["Sempre", held], |i| (i == 0) == (when == When::Always)) {
            when = [When::Always, When::Held][i];
            self.when = when;
            if let Some(now) = self.map.of(spot).cloned() {
                self.map.set(spot, Some(Spot { when, ..now }));
            }
        }
        w::group(ui, "O que faz");
        let now = self.map.of(spot).map(|spot| spot.action.clone());
        let mark = |on: bool| if on { CHECK } else { "" };
        if w::row(ui, "Normal", "", mark(now.is_none())) {
            self.map.set(spot, None);
        }
        let mut program = false;
        if spot >= STICKS[0] {
            let speed = match now {
                Some(Action::Pointer { speed } | Action::Scroll { speed }) => speed,
                _ => 50,
            };
            let all = [
                ("Mover o mouse", Action::Pointer { speed }),
                ("Rolar a página", Action::Scroll { speed }),
                ("Setas do teclado", Action::Arrows),
                ("W A S D", Action::Letters),
            ];
            let count = if spot == TOUCH { 2 } else { all.len() };
            for (name, action) in all.into_iter().take(count) {
                if w::row(ui, name, "", mark(now.as_ref() == Some(&action))) {
                    self.put(spot, action);
                }
            }
            if let Some(Action::Pointer { .. } | Action::Scroll { .. }) = now
                && let Some(at) = w::slider(ui, "Velocidade", &format!("{speed}%"), speed as f32 / 100.0)
            {
                let speed = (at * 100.0).round() as u8;
                let pointer = matches!(now, Some(Action::Pointer { .. }));
                self.put(
                    spot,
                    if pointer {
                        Action::Pointer { speed }
                    } else {
                        Action::Scroll { speed }
                    },
                );
            }
            if spot == TOUCH && matches!(now, Some(Action::Pointer { .. })) {
                w::note(ui, "Com dois dedos ele rola a página.");
            }
        } else {
            let does = self.does(spot);
            let mut open = |ui: &mut Ui, name: &str, group: Group, inside: bool| {
                if w::row(ui, name, if inside { &does } else { "" }, OPEN) {
                    self.group = Some(group);
                }
            };
            open(ui, "Tecla ou combinação", Group::Keys, matches!(now, Some(Action::Key { .. })));
            for (list, (name, all)) in READY.iter().enumerate() {
                let inside = matches!(&now, Some(Action::Ready { id }) if all.iter().any(|(known, ..)| known == id));
                open(ui, name, Group::Ready(list), inside);
            }
            let opens = matches!(now, Some(Action::Open { .. }));
            program = w::row(ui, "Abrir um programa", if opens { &does } else { "" }, OPEN) && self.asking.is_none();
            if program {
                self.asking = Some(spot);
            }
            let plays = matches!(now, Some(Action::Macro { .. }));
            if w::row(ui, "Macro", if plays { does.trim_start_matches("Macro: ") } else { "" }, OPEN) {
                self.group = Some(Group::Macro);
            }
            if w::row(ui, "Desligar o controle", "", mark(now == Some(Action::Off))) {
                self.put(spot, Action::Off);
            }
        }
        ui.add_space(10.0);
        if now.is_some() && w::buttons(ui, [("Voltar ao normal", Kind::Plain)]).is_some() {
            self.map.set(spot, None);
        }
        w::note(ui, "Vale com o Umbra aberto, até minimizado. Nesta tela fica em pausa.");
        program
    }

    fn keys(&mut self, ui: &mut Ui) {
        let now = match self.map.of(self.spot).map(|spot| &spot.action) {
            Some(Action::Key { mods, key }) => (*mods, *key),
            _ => (0, 0),
        };
        let listening = self.listen == Listen::Combination;
        let (clicked, set) = steps::keys(ui, listening, now);
        if clicked {
            self.quiet();
            self.listen = if listening { Listen::Off } else { Listen::Combination };
        }
        if let Some((mods, key)) = set {
            self.put(self.spot, Action::Key { mods, key });
        }
    }

    fn macros(&mut self, ui: &mut Ui) {
        let chosen = match self.map.of(self.spot).map(|spot| &spot.action) {
            Some(Action::Macro { id }) => id.clone(),
            _ => String::new(),
        };
        let mut open = None;
        for one in &self.map.macros {
            if w::row(ui, &one.name, "", if one.id == chosen { CHECK } else { "" }) {
                open = Some(one.id.clone());
            }
        }
        if w::row(ui, "Nova macro", "", "\u{E710}") {
            let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
            let id = format!("m{:x}", now.as_millis());
            self.map.macros.push(Macro {
                id: id.clone(),
                name: format!("Macro {}", self.map.macros.len() + 1),
                mode: Mode::Times,
                repeat: 1,
                events: Vec::new(),
            });
            open = Some(id);
        }
        if let Some(id) = open {
            self.quiet();
            self.put(self.spot, Action::Macro { id });
        }
        let Some(one) = macro_at(&mut self.map, self.spot) else { return };

        ui.add_space(18.0);
        let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
        w::field_in(ui, w::part(line, 0.0, line.width() - 92.0), &mut one.name, 30);
        if w::button_in(ui, w::part(line, line.width() - 84.0, 84.0), "Excluir", Kind::Danger) {
            let text = format!("Excluir a macro \"{}\"?", one.name);
            self.question = Some(Question::new(text, "Excluir", ()));
        }
        w::group(ui, "Como repete");
        steps::repeats(ui, &steps::SPOT, &mut one.mode, &mut one.repeat);
        let recording = self.listen == Listen::Macro;
        let (turn, clicks) = self.recorder.controls(ui, &mut one.events, recording);
        steps::list(ui, &mut one.events, 25000);
        if w::row(ui, "Adicionar um toque", "", OPEN) {
            self.quiet();
            self.group = Some(Group::Pick);
        }
        if turn {
            self.quiet();
            self.listen = if recording { Listen::Off } else { Listen::Macro };
        }
        clicks.into_iter().for_each(|click| self.hear(click));
    }

    /// The question, over everything else in the sheet.
    pub fn ask(&mut self, ui: &mut Ui, sheet: Rect, round: CornerRadius) {
        if dialog::ask(&mut self.question, ui, sheet, round).is_none() {
            return;
        }
        let Some(id) = macro_at(&mut self.map, self.spot).map(|one| one.id.clone()) else {
            return;
        };
        self.quiet();
        self.map.macros.retain(|one| one.id != id);
        self.map.spots.retain(|_, spot| spot.action != Action::Macro { id: id.clone() });
    }
}

/// The macro that a button plays.
fn macro_at(map: &mut Map, spot: usize) -> Option<&mut Macro> {
    let Action::Macro { id } = map.of(spot)?.action.clone() else {
        return None;
    };
    map.macros.iter_mut().find(|one| one.id == id)
}

/// Where the options start.
fn split(sheet: Rect) -> f32 {
    sheet.right() - (sheet.width() * 0.34).clamp(250.0, 300.0)
}

pub fn scene(sheet: Rect) -> Rect {
    Rect::from_min_max(sheet.min + vec2(0.0, 66.0), pos2(split(sheet), sheet.bottom() - EDGE))
}

fn label_size(sheet: Rect) -> (Vec2, f32) {
    let step = ((sheet.height() - HEAD - 3.0 * FOOT - 6.0) / ROWS as f32).min(STEP);
    let wide = ((split(sheet) - sheet.left()) * 0.25).min(LABEL.x);
    (vec2(wide, LABEL.y.min(step - 5.0)), step)
}

/// How much further the camera goes, so the controller always has the room between the names.
pub fn fit(sheet: Rect) -> f32 {
    let area = scene(sheet);
    let room = area.width() - 2.0 * (SIDE + label_size(sheet).0.x);
    (area.height() / ROOM[1] * ROOM[0] / room).max(0.9)
}

fn labels(sheet: Rect) -> [Rect; LABELS.len()] {
    let (size, step) = label_size(sheet);
    let split = split(sheet);
    std::array::from_fn(|at| {
        if at >= 2 * ROWS {
            let size = vec2(LABEL.x, size.y);
            let x = (size.x / 2.0 + 4.0) * if at == 2 * ROWS { -1.0 } else { 1.0 };
            let middle = pos2((sheet.left() + split) / 2.0 + x, sheet.bottom() - 2.0 * FOOT);
            return Rect::from_center_size(middle, size);
        }
        let x = if at < ROWS { sheet.left() + SIDE } else { split - SIDE - size.x };
        Rect::from_min_size(pos2(x, sheet.top() + HEAD + step * (at % ROWS) as f32), size)
    })
}

impl Page {
    /// Gives how much each button of the model is marked.
    pub(super) fn buttons(
        &mut self,
        ui: &mut Ui,
        sheet: Rect,
        (stage, area): (&Response, Rect),
        (model, camera): (&Model, &Camera),
        accent: Color32,
    ) -> [f32; BUTTONS.len()] {
        if ui.input(|input| input.key_pressed(Key::Escape)) && self.editor.question.is_none() {
            self.editor.rest();
        }
        let p = ui.painter().with_clip_rect(sheet);
        let mut pointed = None;
        if let Some(at) = stage.hover_pos().filter(|_| !stage.dragged()) {
            let place = (at - area.min) / area.size();
            let part = model.pick(camera, [place.x, place.y]);
            pointed = part.and_then(|part| parts::button(model, part)).filter(|button| *button != HOLDER);
        }
        if let Some(button) = pointed {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            if stage.clicked() {
                self.editor.select(button);
            }
        }
        let scale = ui.ctx().pixels_per_point();
        for (at, (area_of, (spot, name))) in labels(sheet).into_iter().zip(LABELS).enumerate() {
            let card = area_of.round_to_pixels(scale);
            let label = ui.interact(card, Id::new(("spot", spot)), Sense::click());
            if label.hovered() {
                pointed = Some(button_of(spot));
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if label.clicked() {
                self.editor.select(spot);
            }
            let on = self.editor.spot == spot;
            let changed = self.editor.map.of(spot).is_some();
            if on && at < 2 * ROWS {
                let to = camera.project(parts::top(model, button_of(spot)));
                let to = area.lerp_inside(vec2(to[0], to[1]));
                let from = if at < ROWS { card.right_center() } else { card.left_center() };
                p.line_segment([from, to], Stroke::new(1.5, accent));
                p.circle_filled(to, 3.0, accent);
            }
            let hot = w::hover(ui, &label);
            let fill = if on {
                CARD.lerp_to_gamma(accent, 0.18)
            } else {
                CARD.lerp_to_gamma(CARD_HOVER, hot)
            };
            let border = if on { accent } else { BORDER.lerp_to_gamma(GRAY, hot) };
            p.rect(card, 9, fill, Stroke::new(1.0, border), StrokeKind::Inside);
            let color = if changed { accent } else { DIM };
            for (words, font, color, y) in [
                (name, semibold(12.5), TEXT, -8.0),
                (&self.editor.does(spot), text(12.0), color, 9.0),
            ] {
                let line = w::fitted(&p, words, font, color, card.width() - 18.0);
                p.galley(card.left_center() + vec2(11.0, y - line.size().y / 2.0), line, color);
            }
        }
        self.side(ui, sheet);

        std::array::from_fn(|button| {
            let of = |spot: usize| button_of(spot) == button;
            let wide = button == button_of(TOUCH);
            let to = if of(self.editor.spot) {
                if wide { 0.4 } else { 1.0 }
            } else if pointed == Some(button) {
                if wide { 0.2 } else { 0.45 }
            } else if !wide && LABELS.iter().any(|(spot, _)| of(*spot) && self.editor.map.of(*spot).is_some()) {
                0.28
            } else {
                0.0
            };
            ui.ctx().animate_value_with_time(Id::new(("mark", button)), to, 0.12)
        })
    }

    fn side(&mut self, ui: &mut Ui, sheet: Rect) {
        let split = split(sheet);
        let column = Rect::from_min_max(pos2(split - 2.0, sheet.top()), sheet.max);
        ui.painter().vline(split, sheet.y_range().shrink(PAD), Stroke::new(1.0, LINE));
        let editor = &mut self.editor;
        let (spot, now) = (name(editor.spot), format!("Hoje: {}", editor.does(editor.spot)));
        let (head, about) = match editor.group {
            None => (spot, now.as_str()),
            Some(Group::Keys) => ("Tecla ou combinação", spot),
            Some(Group::Ready(list)) => (READY[list].0, spot),
            Some(Group::Macro) => ("Macro", spot),
            Some(Group::Pick) => ("Adicionar um toque", "Entra no fim da macro"),
        };
        let depth = match editor.group {
            None => 0,
            Some(Group::Pick) => 2,
            Some(_) => 1,
        };
        let place = [depth, editor.spot]; // how deep, and then which button
        let program = w::arrive(ui, "controller", place, |ui| {
            title(ui, column, head, about, editor.group.is_some());
            if let Some(group) = editor.group {
                let area = Rect::from_min_size(column.min + vec2(PAD - 8.0, 14.0), vec2(column.width() - 2.0 * PAD, 32.0));
                let back = ui.interact(area, Id::new("back"), Sense::click());
                if back.hovered() {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                if back.clicked() {
                    editor.rest();
                    editor.group = (group == Group::Pick).then_some(Group::Macro);
                }
            }
            let place = Rect::from_min_max(
                pos2(column.left() + PAD, column.top() + 68.0),
                pos2(column.right() - PAD, sheet.bottom() - 10.0),
            );
            let list = match editor.group {
                None => 0,
                Some(Group::Keys) => 1,
                Some(Group::Macro) => 2,
                Some(Group::Pick) => 3,
                Some(Group::Ready(list)) => 4 + list,
            };
            let mut program = false;
            w::block(ui, place, ("spot", editor.spot, list), |ui| program = editor.options(ui));
            program
        });
        if program {
            self.order(link::PROGRAM, serde_json::Value::Null);
        }
    }

    /// Saves what changed, once it is ready.
    pub(super) fn keep(&mut self) {
        if let Some(map) = self.editor.changed() {
            let map = json!(map);
            self.saving += 1;
            self.order(link::MAP, map);
        }
    }

    pub fn listening(&self) -> bool {
        self.editor.listen != Listen::Off
    }

    pub fn press(&mut self, key: u8, down: bool, at: Instant) {
        self.editor.hear(Press { key, down, at });
    }

    pub fn quiet(&mut self) {
        self.editor.quiet();
    }

    pub fn ask(&mut self, ui: &mut Ui, sheet: Rect, round: CornerRadius) {
        self.editor.ask(ui, sheet, round);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_hands_touch_is_chosen() {
        let rest = Input {
            sticks: [[128; 2]; 2],
            ..Default::default()
        };
        let of = |input: Input| touched(&rest, &input);
        assert_eq!(of(rest), None);
        assert_eq!(of(Input { buttons: 1 << 5, ..rest }), Some(5));
        assert_eq!(
            of(Input {
                buttons: 1 << HOLDER,
                ..rest
            }),
            None
        );
        assert_eq!(
            of(Input {
                sticks: [[128; 2], [128, 0]],
                ..rest
            }),
            Some(STICKS[1])
        );
        assert_eq!(
            of(Input {
                fingers: [Some([9, 9]), None],
                ..rest
            }),
            Some(TOUCH)
        );
        let both = Input {
            buttons: 1 << 17,
            fingers: [Some([9, 9]), None],
            ..rest
        };
        assert_eq!(touched(&both, &both), None);
        assert_eq!(of(both), Some(17));
    }

    #[test]
    fn every_place_has_a_name_that_fits_in_any_window() {
        let mut spots: Vec<_> = LABELS.iter().map(|(spot, _)| *spot).chain([HOLDER]).collect();
        spots.sort();
        assert!(spots.into_iter().eq(0..umbra_controller::map::SPOTS));
        for size in [vec2(704.0, 552.0), vec2(984.0, 692.0), vec2(1724.0, 1000.0)] {
            let sheet = Rect::from_min_size(pos2(8.0, 40.0), size);
            let all = labels(sheet);
            for (i, one) in all.iter().enumerate() {
                assert!(sheet.contains_rect(*one) && one.right() < split(sheet), "{size} {i}");
                assert!(all[..i].iter().all(|other| !other.intersects(*one)), "{size} {i}");
            }
        }
    }

    #[test]
    fn a_function_keeps_its_when_and_a_deleted_macro_goes_from_all() {
        let mut editor = Editor::default();
        editor.put(5, Action::Off);
        editor.map.set(
            5,
            Some(Spot {
                when: When::Always,
                action: Action::Off,
            }),
        );
        editor.put(5, Action::Key { mods: 0, key: 4 });
        assert_eq!((editor.map.of(5).unwrap().when, editor.does(5)), (When::Always, "A".into()));
        assert!(editor.changed().is_some() && editor.changed().is_none());

        editor.spot = 5;
        editor.listen = Listen::Combination;
        let at = Instant::now();
        for key in [0xE0, 6] {
            editor.hear(Press { key, down: true, at });
        }
        assert_eq!((editor.does(5).as_str(), editor.listen), ("Ctrl + C", Listen::Off));

        editor.asking = Some(4);
        editor.chose(Some(r"C:\Jogos\Meu jogo.lnk".into()));
        assert_eq!(editor.does(4), "Meu jogo");
        editor.asking = Some(4);
        editor.chose(None);
        assert_eq!((editor.does(4), editor.asking), ("Meu jogo".into(), None));
    }
}
