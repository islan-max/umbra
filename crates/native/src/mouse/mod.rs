//! The mouse in 3D, with what each button does, and its options at the side.
mod buttons;
pub mod edit;
mod labels;
mod macros;
mod profiles;
mod sensor;
pub mod settings;

use std::rc::Rc;

use egui::emath::GuiRounding;
use egui::{
    Color32, CursorIcon, Frame, Id, Key, Margin, Painter, Pos2, Rect, ScrollArea, Sense, Shape, Stroke, StrokeKind, Ui, UiBuilder, pos2,
    vec2,
};
use umbra_gfx::{Camera, Look, Model, View};

use crate::devices::News;
use crate::names;
use crate::stage::{self, Picture};
use crate::theme::*;
use crate::ui::heading;
use crate::widgets::{fitted, hover};
use edit::{Edit, Group};
pub use sensor::Meter;

static FILE: &[u8] = include_bytes!("../../../../web/mouse/mouse.glb");
const WHITE: &[(&str, u32)] = &[("shell", 0xB9BAC0), ("base", 0x17171A), ("logo", 0x46474E)];
const BLACK: &[(&str, u32)] = &[("shell", 0x1C1C1F), ("base", 0x111113), ("logo", 0x8E8F96)];

const fn view(azimuth: f32, polar: f32, distance: f32) -> View {
    View {
        azimuth,
        polar,
        distance,
        turn: 0.0,
    }
}
const HOME: View = view(-0.66, 0.70, 41.0);
const TOP_VIEW: View = view(0.0, 0.34, 41.0);
/// From the side the mouse is wide, and has to fit between the labels with the options open.
const SIDE: View = view(-1.12, 1.02, 48.0);
const UNDER: View = view(-0.25, 0.42, 41.0);

/// Title, what it is about, and from where the mouse is seen. In the order of the menu.
const SECTIONS: [(&str, &str, View); 6] = [
    ("Botões", "Arraste para girar, role para aproximar", HOME),
    ("DPI", "Sensibilidade do sensor", view(-2.45, 1.08, 41.0)),
    ("Desempenho", "Velocidade de resposta e correções do sensor", view(0.0, 0.08, 41.0)),
    (
        "Energia",
        "Quando o mouse deve descansar para poupar bateria",
        view(-1.57, 1.36, 41.0),
    ),
    ("Macros", "Uma sequência de teclas e cliques num botão só", view(-0.85, 0.85, 41.0)),
    ("Perfis", "Um jeito de usar para cada jogo ou tarefa", view(0.75, 0.95, 41.0)),
];
const RESPONSE: usize = 2;
pub const MACROS: usize = 4;

/// The options at the right: the functions of a button, and everything else.
const COLUMN: f32 = 300.0;
const WIDE_COLUMN: f32 = 344.0;

/// Name, part of the model and from where it is best seen.
pub const BUTTONS: [(&str, &str, View); 6] = [
    ("Clique esquerdo", "button_left", TOP_VIEW),
    ("Clique direito", "button_right", TOP_VIEW),
    ("Clique do scroll", "wheel", TOP_VIEW),
    ("Lateral da frente", "button_side_front", SIDE),
    ("Lateral de trás", "button_side_back", SIDE),
    ("Botão DPI", "button_dpi", UNDER),
];
const UNDERNEATH: usize = 5;

const LABEL: egui::Vec2 = vec2(148.0, 46.0);
/// From the label, the line goes this much to the side before going to the button.
const STUB: f32 = 18.0;
/// The buttons at the left of the mouse from top to bottom, and then the others.
const TAB_ORDER: [usize; 6] = [0, 3, 4, 1, 2, 5];
/// The least width for the labels at both sides and the mouse between them.
const ROOM: f32 = 2.0 * LABEL.x + 250.0;
const ROWS: [f32; 3] = [0.20, 0.50, 0.78];
/// How far the labels are from each other, for each point of height: the mouse grows with it.
const SPREAD: f32 = 1.4;

/// Where each button is in the picture, and whether something covers it. Finding it takes a while.
struct Dots {
    view: View,
    aspect: f32,
    places: [([f32; 2], bool); 6],
}

pub struct Page {
    /// Read from the file when the page is first seen.
    model: Option<Rc<Model>>,
    view: View,
    /// When the camera started going to another view, and from where.
    trip: Option<(f64, View)>,
    zoom: f32,
    dots: Option<Dots>,
    places: labels::Places,
    selected: Option<usize>,
    /// The section in the last picture.
    section: usize,
    pub edit: Edit,
}

impl Default for Page {
    fn default() -> Self {
        Self {
            model: None,
            view: HOME,
            trip: None,
            zoom: 1.0,
            dots: None,
            places: labels::USUAL,
            selected: None,
            section: 0,
            edit: Edit::default(),
        }
    }
}

impl Page {
    #[cfg(test)]
    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    fn select(&mut self, button: Option<usize>, now: f64) {
        self.edit.rest();
        self.selected = button;
        self.trip = Some((now, self.view));
        if button.is_some() {
            self.edit.go = Some(0);
        }
    }

    /// Moves the camera a bit closer to where it is going.
    fn travel(&mut self, ui: &Ui) {
        let Some((start, from)) = self.trip else { return };
        let to = self.selected.map_or(SECTIONS[self.section].2, |button| BUTTONS[button].2);
        let time = ((ui.input(|input| input.time) - start) / 0.75).min(1.0) as f32;
        let done = 1.0 - (1.0 - time).powi(3);
        let whole = std::f32::consts::TAU;
        let around = (to.azimuth - from.azimuth + whole / 2.0).rem_euclid(whole) - whole / 2.0; // the shortest way
        self.view = View {
            azimuth: from.azimuth + around * done,
            polar: from.polar + (to.polar - from.polar) * done,
            distance: from.distance + (to.distance - from.distance) * done,
            turn: 0.0,
        };
        if time < 1.0 {
            ui.ctx().request_repaint();
        } else {
            self.trip = None;
        }
    }

    /// `section` is the one open in the menu, which the page can change.
    pub fn draw(&mut self, ui: &mut Ui, sheet: Rect, section: &mut usize, news: &News, accent: Color32) -> Picture {
        let now = ui.input(|input| input.time);
        self.edit.follow(news);
        self.edit.hear(self.selected);
        if let Some(section_to_open) = self.edit.go.take() {
            *section = section_to_open;
        }
        if *section != self.section {
            self.section = *section;
            if *section != 0 {
                self.edit.rest();
                self.selected = None;
            }
            self.trip = Some((now, self.view));
        }

        // Esc closes one thing at a time.
        let escape = self.section == 0 && self.edit.question.is_none() && ui.input(|input| input.key_pressed(Key::Escape));
        if escape && self.edit.group.is_some() {
            self.edit.rest();
        } else if escape && self.selected.is_some() {
            self.select(None, now);
        }

        let model = self
            .model
            .get_or_insert_with(|| Rc::new(Model::new(FILE).expect("mouse.glb")))
            .clone();
        let scale = ui.ctx().pixels_per_point();
        let whole = Rect::from_min_max(sheet.min + vec2(EDGE, 70.0), sheet.max - vec2(EDGE, EDGE)).round_to_pixels(scale);
        let aspect = whole.width() / whole.height();

        // The options come from the right and the mouse moves over, always in the same size.
        let open = self.edit.loaded && (self.section != 0 || self.selected.is_some());
        let ease = |time: f32| 1.0 - (1.0 - time).powi(3);
        let open = ui.ctx().animate_bool_with_time_and_easing(Id::new("open"), open, 0.4, ease);
        let width = if self.section == 0 { COLUMN } else { WIDE_COLUMN };
        let width = ui.ctx().animate_value_with_time(Id::new("width"), width, 0.15);
        let column = Rect::from_min_max(pos2(sheet.right() - width * open, sheet.top()), sheet.max);
        let column = Rect::from_min_size(column.min, vec2(width, sheet.height())).round_to_pixels(scale);
        let area = whole.translate(vec2(((column.left() - sheet.right()) / 2.0 * scale).round() / scale, 0.0));
        let free = Rect::from_min_max(whole.min, pos2(whole.right().min(column.left()), whole.bottom()));

        let p = ui
            .painter()
            .with_clip_rect(Rect::from_min_max(sheet.min, pos2(column.left(), sheet.bottom())));
        heading(&p, sheet, SECTIONS[self.section].0, SECTIONS[self.section].1);
        let stage = ui.interact(free, Id::new("mouse"), Sense::click_and_drag());
        if stage.dragged() && stage.drag_delta() != vec2(0.0, 0.0) {
            self.trip = None;
            self.view.azimuth -= stage.drag_delta().x * 0.008;
            self.view.polar = (self.view.polar - stage.drag_delta().y * 0.008).clamp(0.08, 1.5);
        }
        if stage.contains_pointer() {
            let wheel = ui.input(|input| input.smooth_scroll_delta.y);
            self.zoom = (self.zoom * (-wheel * 0.0015).exp()).clamp(0.6, 1.4);
        }
        self.travel(ui);
        let over = ui
            .ctx()
            .animate_bool_with_time_and_easing(Id::new("turn"), self.selected == Some(UNDERNEATH), 0.6, |t| t * t * (3.0 - 2.0 * t));
        let view = View {
            distance: self.view.distance * self.zoom,
            turn: over,
            ..self.view
        };
        let camera = Camera::new(&view, model.middle, aspect);
        let parts = BUTTONS.map(|(_, part, _)| model.part(part).expect(part));
        if self.dots.as_ref().is_none_or(|dots| (dots.view, dots.aspect) != (view, aspect)) {
            let places = std::array::from_fn(|button| {
                let point = model.point(&format!("anchor_{button}")).expect("anchor");
                (camera.project(point), model.covers(&camera, point, parts[button]))
            });
            self.dots = Some(Dots { view, aspect, places });
        }
        let dots = self.dots.as_ref().expect("found above").places;
        let dots = dots.map(|([x, y], hidden)| (area.lerp_inside(vec2(x, y)), hidden));

        // What is under the pointer: the dot of a button, or the button itself.
        let mut pointed = None;
        if let Some(at) = stage.hover_pos().filter(|_| !stage.dragged()) {
            let near = |&(dot, hidden): &(Pos2, bool)| !hidden && dot.distance(at) < 9.0;
            pointed = dots.iter().position(near).or_else(|| {
                let place = (at - area.min) / area.size();
                let part = model.pick(&camera, [place.x, place.y])?;
                parts.iter().position(|known| *known == part)
            });
        }
        if stage.clicked() && (pointed.is_some() || self.selected.is_some()) {
            self.select(pointed, now);
            *section = 0;
        }
        if stage.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        } else if pointed.is_some() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        } else if stage.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
        }

        stage::place(&p, area);
        let labeled = self.section == 0 && free.width() >= ROOM;
        let labels = ui.ctx().animate_bool_with_time(Id::new("labels"), labeled, 0.2);
        if labeled || labels > 0.0 {
            let mut p = p.clone();
            p.multiply_opacity(labels);
            if let Some(button) = self.labels(ui, &p, free, &dots, accent) {
                pointed = Some(button);
            }
        }
        if open > 0.0 {
            self.options(ui, sheet, column, news);
        }

        let lit = (0..BUTTONS.len()).filter_map(|button| {
            let goal = match button {
                _ if self.selected == Some(button) => 0.75,
                _ if pointed == Some(button) => 0.3,
                _ => 0.0,
            };
            let lit = ui.ctx().animate_value_with_time(Id::new(("lit", button)), goal, 0.12);
            (lit > 0.0).then_some((parts[button], lit))
        });
        Picture {
            view,
            look: Look {
                colors: if news.mouse.black { BLACK } else { WHITE },
                lit: lit.collect(),
                accent: [accent.r(), accent.g(), accent.b()],
            },
            size: [area.width(), area.height()].map(|side| (side * scale).round() as u32),
            model,
        }
    }

    /// The names around the mouse. Gives the one under the pointer.
    fn labels(&mut self, ui: &mut Ui, p: &Painter, area: Rect, dots: &[(Pos2, bool); 6], accent: Color32) -> Option<usize> {
        let mut pointed = None;
        let now = ui.input(|input| input.time);
        let scale = ui.ctx().pixels_per_point();
        self.places = labels::arrange(self.places, &starts(area), &dots.map(|(dot, _)| dot));
        for button in TAB_ORDER {
            let (side, row) = (self.places[button] / 3, ROWS[self.places[button] % 3]);
            // It slides to another row, and to the other side it fades: crossing over the mouse would be confusing.
            let row = ui.ctx().animate_value_with_time(Id::new(("row", button, side)), row, 0.2);
            let passed = ui.ctx().animate_value_with_time(Id::new(("side", button)), side as f32, 0.25);
            let mut p = p.clone();
            p.multiply_opacity(1.0 - (passed - side as f32).abs());

            let card = Rect::from_center_size(place(area, side, row), LABEL).round_to_pixels(scale);
            let label = ui.interact(card, Id::new(("button", button)), Sense::click());
            if label.contains_pointer() {
                pointed = Some(button);
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if label.clicked() {
                self.select(Some(button), now);
            }
            let hot = hover(ui, &label);
            let on = self.selected == Some(button);
            wire(&p, card.center(), side, dots[button], on, accent);
            let fill = CARD.lerp_to_gamma(CARD_HOVER, if on { 1.0 } else { hot });
            let border = Stroke::new(1.0, if on { accent } else { BORDER });
            p.rect(card, 10, fill, border, StrokeKind::Inside);
            let action = names::button(&self.edit.draft.buttons[button], &self.edit.draft);
            for (text, font, color, y) in [(BUTTONS[button].0, text(11.5), DIM, 14.0), (&action, semibold(13.5), TEXT, 31.0)] {
                let line = fitted(&p, text, font, color, LABEL.x - 24.0);
                p.galley(card.min + vec2(12.0, y - line.size().y / 2.0), line, color);
            }
        }
        pointed
    }

    fn options(&mut self, ui: &mut Ui, sheet: Rect, column: Rect, news: &News) {
        let mut ui = ui.new_child(UiBuilder::new().max_rect(column).id_salt("options"));
        ui.set_clip_rect(sheet);
        // While it closes, the button is no longer known.
        let back = self.edit.group.is_some() || self.edit.picking;
        let profile = news.mouse.profiles.get(news.mouse.active).map_or("", |name| name.as_str());
        let profile = format!("Em uso: {profile}");
        let (name, about) = match (self.section, self.selected) {
            (0, Some(button)) => self.edit.button_title(button),
            (0, None) => ("", ""),
            (1, _) => ("Níveis", "O botão DPI passa pelos que estão ligados"),
            (2, _) => ("Resposta e sensor", "Um modo pronto muda o descanso também"),
            (3, _) => ("Bateria e descanso", "Quanto antes ele dorme, mais ela dura"),
            (4, _) if back => ("Adicionar um toque", "Entra no fim da macro"),
            (4, _) => ("Suas macros", "Ficam gravadas no próprio mouse"),
            _ => ("Seus perfis", profile.as_str()),
        };
        ui.painter().vline(
            column.left(),
            (column.top() + PAD)..=(column.bottom() - PAD),
            Stroke::new(1.0, LINE),
        );
        edit::title(&ui, column, name, about, back);
        let head = Rect::from_min_size(column.min + vec2(PAD - 8.0, 14.0), vec2(column.width() - 2.0 * PAD, 32.0));
        if back {
            let head = ui.interact(head, Id::new("back"), Sense::click());
            if head.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if head.clicked() {
                self.edit.rest();
            }
        }

        let place = Rect::from_min_max(
            pos2(column.left() + PAD - 8.0, column.top() + 78.0),
            pos2(column.right() - PAD + 8.0, sheet.bottom() - 14.0),
        );
        let list = match self.edit.group {
            None => 0,
            Some(Group::Keys) => 1,
            Some(Group::Macros) => 2,
            Some(Group::Functions(group)) => 3 + group,
        };
        let mut ui = ui.new_child(UiBuilder::new().max_rect(place).id_salt("list"));
        ScrollArea::vertical()
            .id_salt((self.section, self.selected, list, self.edit.picking))
            .auto_shrink(false)
            .show(&mut ui, |ui| {
                Frame::new()
                    .inner_margin(Margin::symmetric(8, 0))
                    .show(ui, |ui| match (self.section, self.selected) {
                        (0, Some(button)) => self.edit.button_options(ui, button),
                        (0, None) => {}
                        (1, _) => self.edit.dpi_options(ui),
                        (RESPONSE, _) => self.edit.response_options(ui),
                        (3, _) => self.edit.power_options(ui, news),
                        (MACROS, _) => self.edit.macro_options(ui),
                        _ => self.edit.profile_options(ui, news),
                    });
            });
    }
}

/// The middle of a label. `side` is 0 at the left and 1 at the right.
fn place(area: Rect, side: usize, row: f32) -> Pos2 {
    let reach = (area.width().min(area.height() * SPREAD) - LABEL.x) / 2.0 - EDGE;
    let x = if side == 0 { -reach } else { reach };
    pos2(area.center().x + x, area.top() + area.height() * row)
}

/// From the middle of a label to where its line starts and where it leaves for the button.
fn line_of(label: Pos2, side: usize) -> [Pos2; 2] {
    let inward = if side == 0 { 1.0 } else { -1.0 };
    [LABEL.x / 2.0, LABEL.x / 2.0 + STUB].map(|x| label + vec2(x * inward, 0.0))
}

fn starts(area: Rect) -> [Pos2; 6] {
    std::array::from_fn(|at| line_of(place(area, at / 3, ROWS[at % 3]), at / 3)[1])
}

/// The line from a label to its button, dashed when the button is on the other side.
fn wire(p: &Painter, label: Pos2, side: usize, (to, hidden): (Pos2, bool), on: bool, accent: Color32) {
    let fade = if hidden { 0.35 } else { 1.0 };
    let color = if on { accent } else { Color32::from_white_alpha(66) }.gamma_multiply(fade);
    let [from, elbow] = line_of(label, side);
    let stroke = Stroke::new(if on { 1.5 } else { 1.0 }, color);
    // A dark edge, so it shows over the white mouse too.
    let shade = |width: f32| Stroke::new(width, Color32::from_black_alpha(90).gamma_multiply(fade));
    if hidden {
        p.extend(Shape::dashed_line(&[from, elbow, to], stroke, 3.0, 4.0));
    } else {
        p.line(vec![from, elbow, to], shade(stroke.width + 2.0));
        p.line(vec![from, elbow, to], stroke);
    }
    let dot = if on { accent } else { Color32::WHITE };
    p.circle(to, 6.5, dot.gamma_multiply(0.22 * fade), shade(1.0));
    p.circle_filled(to, 3.5, dot.gamma_multiply(fade));
}
