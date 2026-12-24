//! The mouse in 3D, with what each button does.
use std::rc::Rc;

use egui::emath::GuiRounding;
use egui::text::{LayoutJob, TextWrapping};
use egui::{Color32, CursorIcon, Id, Painter, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, pos2, vec2};
use umbra_gfx::{Camera, Look, Model, View};

use crate::devices::Mouse;
use crate::stage::{self, Picture};
use crate::theme::*;
use crate::ui::{heading, hover};

static FILE: &[u8] = include_bytes!("../../../web/mouse/mouse.glb");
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
const SIDE: View = view(-1.12, 1.02, 38.0);
const UNDER: View = view(-0.25, 0.42, 41.0);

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
/// Buttons with the label on the left and on the right, from top to bottom.
const SIDES: [[usize; 3]; 2] = [[0, 3, 4], [1, 2, 5]];
const ROWS: [f32; 3] = [0.20, 0.50, 0.78];
/// How far the labels are from each other, for each point of height: the mouse grows with it.
const SPREAD: f32 = 1.4;

pub struct Page {
    /// Read from the file when the page is first seen.
    model: Option<Rc<Model>>,
    view: View,
    /// When the camera started going to another view, and from where.
    trip: Option<(f64, View)>,
    zoom: f32,
    selected: Option<usize>,
}

impl Default for Page {
    fn default() -> Self {
        Self {
            model: None,
            view: HOME,
            trip: None,
            zoom: 1.0,
            selected: None,
        }
    }
}

fn line(text: &str, font: egui::FontId, color: Color32) -> LayoutJob {
    LayoutJob {
        wrap: TextWrapping::truncate_at_width(LABEL.x - 24.0),
        ..LayoutJob::simple_singleline(text.into(), font, color)
    }
}

impl Page {
    #[cfg(test)]
    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    fn select(&mut self, button: Option<usize>, now: f64) {
        self.selected = button;
        self.trip = Some((now, self.view));
    }

    /// Moves the camera a bit closer to where it is going.
    fn travel(&mut self, ui: &Ui) {
        let Some((start, from)) = self.trip else { return };
        let to = self.selected.map_or(HOME, |button| BUTTONS[button].2);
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

    pub fn draw(&mut self, ui: &mut Ui, sheet: Rect, mouse: &Mouse, accent: Color32) -> Picture {
        let p = ui.painter().clone();
        heading(&p, sheet, "Botões", "Arraste para girar, role para aproximar");
        let model = self
            .model
            .get_or_insert_with(|| Rc::new(Model::new(FILE).expect("mouse.glb")))
            .clone();
        let scale = ui.ctx().pixels_per_point();
        let area = Rect::from_min_max(sheet.min + vec2(EDGE, 70.0), sheet.max - vec2(EDGE, EDGE)).round_to_pixels(scale);
        let aspect = area.width() / area.height();
        let now = ui.input(|input| input.time);

        let stage = ui.interact(area, Id::new("mouse"), Sense::click_and_drag());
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
        let dots: [(Pos2, bool); 6] = std::array::from_fn(|button| {
            let point = model.point(&format!("anchor_{button}")).expect("anchor");
            let [x, y] = camera.project(point);
            (area.lerp_inside(vec2(x, y)), model.covers(&camera, point, parts[button]))
        });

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
        }
        if stage.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        } else if pointed.is_some() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        } else if stage.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
        }

        stage::place(&p, area);
        for (side, buttons) in SIDES.into_iter().enumerate() {
            let reach = (area.width().min(area.height() * SPREAD) - LABEL.x) / 2.0 - EDGE;
            let x = area.center().x + if side == 0 { -reach } else { reach };
            for (button, row) in buttons.into_iter().zip(ROWS) {
                let card = Rect::from_center_size(pos2(x, area.top() + area.height() * row), LABEL).round_to_pixels(scale);
                let label = ui.interact(card, Id::new(("button", button)), Sense::click());
                if label.contains_pointer() {
                    pointed = Some(button);
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                if label.clicked() {
                    self.select(Some(button), now);
                }
                let hot = hover(ui, &label);
                let edge = if side == 0 { card.right_center() } else { card.left_center() };
                wire(&p, edge, dots[button], self.selected == Some(button), accent);
                let on = self.selected == Some(button);
                let border = if on { accent } else { BORDER };
                p.rect(
                    card,
                    10,
                    CARD.lerp_to_gamma(CARD_HOVER, if on { 1.0 } else { hot }),
                    Stroke::new(1.0, border),
                    StrokeKind::Inside,
                );
                let name = p.layout_job(line(BUTTONS[button].0, text(11.5), DIM));
                p.galley(card.min + vec2(12.0, 14.0 - name.size().y / 2.0), name, DIM);
                let action = p.layout_job(line(&mouse.actions[button], semibold(13.5), TEXT));
                p.galley(card.min + vec2(12.0, 31.0 - action.size().y / 2.0), action, TEXT);
            }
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
                colors: if mouse.black { BLACK } else { WHITE },
                lit: lit.collect(),
                accent: [accent.r(), accent.g(), accent.b()],
            },
            size: [area.width(), area.height()].map(|side| (side * scale).round() as u32),
            model,
        }
    }
}

/// The line from a label to its button, dashed when the button is on the other side.
fn wire(p: &Painter, from: Pos2, (to, hidden): (Pos2, bool), on: bool, accent: Color32) {
    let fade = if hidden { 0.35 } else { 1.0 };
    let color = if on { accent } else { Color32::from_white_alpha(66) }.gamma_multiply(fade);
    let elbow = from + vec2(18.0 * (to.x - from.x).signum(), 0.0);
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
