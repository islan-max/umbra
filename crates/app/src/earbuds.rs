//! The earbuds page: the case opens when they connect, and closes when they leave.
use std::rc::Rc;

use egui::emath::GuiRounding;
use egui::{Align2, CursorIcon, Id, Painter, Pos2, Rect, Sense, Ui, pos2, vec2};
use umbra_gfx::{Lean, Look, Model, Tint, View};

use crate::devices::{Light, Status};
use crate::stage::{self, Orbit, Picture};
use crate::theme::*;
use crate::ui::heading;

const FILE: &[u8] = include_bytes!("../models/earbuds.glb");

const VIEW: View = View {
    azimuth: 0.36,
    polar: 1.22,
    distance: 20.5,
    turn: 0.0,
};
/// The height of what is under the model.
const BELOW: f32 = 112.0;

/// In the file the lid is open and the earbuds are out. The name of every part begins with what it moves with.
const LID: &str = "lid";
const SIDES: [(&str, &str); 2] = [("left", "left_home"), ("right", "right_home")];
/// From open to closed, in radians.
const SHUT: f32 = 1.9722;
/// How long opening takes, in seconds, and the part of it when the earbuds still wait for the lid.
const TIME: f32 = 1.0;
const WAIT: f32 = 0.35;

/// How far the lid and the earbuds are, from 0 (put away) to 1, in each moment of opening.
fn stages(moment: f32) -> [f32; 2] {
    let rise = ((moment - WAIT) / (1.0 - WAIT)).clamp(0.0, 1.0);
    [1.0 - (1.0 - moment).powi(3), rise * rise * (3.0 - 2.0 * rise)]
}

fn look(model: &Model, moment: f32) -> Look {
    let part = |name: &str| model.part(name).unwrap_or_else(|| panic!("earbuds.glb: {name}"));
    let point = |name: &str| model.point(name).unwrap_or_else(|| panic!("earbuds.glb: {name}"));
    let [lid, out] = stages(moment);
    let pivot = point("hinge");
    let leans = model.parts(LID).map(|part| Lean {
        part,
        pivot,
        by: [SHUT * (1.0 - lid), 0.0, 0.0],
    });
    let sunk = SIDES.iter().flat_map(|(side, home)| {
        let depth = model.place(part(side))[1] - point(home)[1];
        model.parts(side).map(move |part| (part, depth * (1.0 - out)))
    });
    Look {
        tints: vec![Tint {
            part: part("led"),
            color: [GREEN.r(), GREEN.g(), GREEN.b()],
            amount: moment,
        }],
        sunk: sunk.collect(),
        leans: leans.collect(),
        ..Default::default()
    }
}

/// The light and the text beside it, both around `middle`.
fn now(p: &Painter, middle: Pos2, status: &Status) {
    let on = status.light != Light::Off;
    let about = match status.battery {
        Some(level) if on => format!("{}  ·  {level}%", status.text),
        _ => status.text.into(),
    };
    let about = p.layout_no_wrap(about, semibold(20.0), TEXT);
    let left = middle.x - (about.size().x + 18.0) / 2.0;
    p.circle_filled(pos2(left + 5.0, middle.y + 1.0), 5.0, if on { GREEN } else { GRAY });
    p.galley(pos2(left + 18.0, middle.y - about.size().y / 2.0), about, TEXT);
}

pub struct Page {
    /// Read from the file when the page is first seen.
    model: Option<Rc<Model>>,
    orbit: Orbit,
}

impl Default for Page {
    fn default() -> Self {
        Self {
            model: None,
            orbit: Orbit::new(VIEW),
        }
    }
}

impl Page {
    pub fn enter(&mut self) {
        self.orbit.enter(VIEW);
    }

    pub fn draw(&mut self, ui: &mut Ui, sheet: Rect, title: &str, name: &str, status: &Status) -> Picture {
        let scale = ui.ctx().pixels_per_point();
        let area = Rect::from_min_max(sheet.min + vec2(EDGE, 64.0), sheet.max - vec2(EDGE, BELOW)).round_to_pixels(scale);
        let p = ui.painter().with_clip_rect(sheet);
        stage::place(&p, area, 0);
        heading(&p, sheet, title, name);
        let stage = ui.interact(area, Id::new("earbuds"), Sense::click_and_drag());
        self.orbit.follow(ui, &stage, 1.5, VIEW);
        if stage.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        } else if stage.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
        }

        let on = status.light != Light::Off;
        now(&p, pos2(sheet.center().x, sheet.bottom() - 84.0), status);
        if !on {
            let below = pos2(sheet.center().x, sheet.bottom() - 54.0);
            let about = "Tira da caixinha e conecta pelo Bluetooth do Windows";
            p.text(below, Align2::CENTER_CENTER, about, text(13.0), DIM);
        }
        let model = self
            .model
            .get_or_insert_with(|| Rc::new(Model::new(FILE).expect("earbuds.glb")))
            .clone();
        let moment = ui.ctx().animate_bool_with_time(Id::new("case"), on, TIME);
        Picture {
            view: View {
                distance: self.orbit.distance(),
                ..self.orbit.view
            },
            look: look(&model, moment),
            size: [area.width(), area.height()].map(|side| (side * scale).round() as u32),
            model,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lid_goes_first_when_opening_and_last_when_closing() {
        assert_eq!((stages(0.0), stages(1.0)), ([0.0; 2], [1.0; 2]));
        let [lid, out] = stages(WAIT);
        assert!(lid > 0.7 && out == 0.0);
        for step in 1..=100 {
            let (before, after) = (stages((step - 1) as f32 / 100.0), stages(step as f32 / 100.0));
            // The shadow is only made again when the lid moves, so it moves until the end.
            assert!(after[0] > before[0] && after[1] >= before[1]);
            assert!(after[1] <= after[0]);
        }
    }

    #[test]
    fn the_file_has_every_part_that_moves() {
        let model = Model::new(FILE).unwrap();
        let (away, out) = (look(&model, 0.0), look(&model, 1.0));
        assert!(away.leans.len() >= 3 && away.sunk.len() >= 10);
        assert!(away.leans.iter().all(|lean| lean.by == [SHUT, 0.0, 0.0]));
        assert!(out.leans.iter().all(|lean| lean.by == [0.0; 3]));
        assert!(away.sunk.iter().all(|(_, depth)| (2.0..4.0).contains(depth)));
        assert!(out.sunk.iter().all(|(_, depth)| *depth == 0.0));
    }
}
