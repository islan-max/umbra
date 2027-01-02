//! Colors and effects.
use egui::{Align2, Color32, CursorIcon, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use serde_json::{Value, json};
use umbra_keyboard::codec::LIGHT_MODES;

use super::board::Cap;
use super::effects::{self, Motion};
use super::link::{Known, Settings};
use super::{Page, WASD, columns, title};
use crate::theme::*;
use crate::widgets::*;

const GRADIENT: u8 = 16;
const BY_KEY: u8 = 17;
const OFF: u8 = 18;
const SWATCHES: [&str; 8] = [
    "#ff0000", "#ff6400", "#ffff00", "#00ff00", "#00ffff", "#0000ff", "#ff00ff", "#ffffff",
];
/// The ones inside the keyboard.
const GRADIENTS: [[&str; 2]; 4] = [
    ["#ec4899", "#ef4444"],
    ["#facc15", "#22c55e"],
    ["#22d3ee", "#3b82f6"],
    ["#86efac", "#fb923c"],
];
/// Half of the width of the keyboard, in centimeters.
const SIDE: f32 = 16.0;

/// What is on the screen, that is ahead of the keyboard until it answers.
#[derive(Default)]
pub struct Draft {
    pub now: Settings,
    /// The option that did not get to the keyboard because the person is still holding it.
    held: Option<&'static str>,
    brush: Option<String>,
    /// Keys painted since the last answer.
    painted: Vec<(usize, String)>,
    motion: Motion,
}

impl Draft {
    pub fn follow(&mut self, known: &Known) {
        if self.held.is_none() && self.now != known.settings {
            self.now.clone_from(&known.settings);
        }
        self.painted.clear();
    }

    pub fn painting(&self) -> bool {
        self.now.mode == BY_KEY
    }

    fn brush(&self) -> &str {
        self.brush.as_deref().unwrap_or(SWATCHES[0])
    }

    /// The effect goes on. Says if there is more to see.
    pub fn advance(&mut self, now: f64, known: &Known) -> bool {
        let speed = self.now.speed as f32 / known.info.speed_max.max(1) as f32;
        self.motion.advance(now, self.now.mode, speed.clamp(0.0, 1.0)) && self.now.brightness > 0
    }

    /// A key went down.
    pub fn press(&mut self, cap: &Cap) {
        if effects::waits_for_keys(self.now.mode) {
            self.motion.press([cap.home[0] as f32, cap.home[2] as f32]);
        }
    }

    /// The light under a key.
    pub fn glow(&self, known: &Known, cap: &Cap) -> Option<Color32> {
        let now = &self.now;
        if now.mode == OFF || now.brightness == 0 {
            return None;
        }
        let across = (cap.home[0] as f32 / SIDE + 1.0) / 2.0;
        let one = |text: &str| color(text);
        Some(match now.mode {
            BY_KEY => {
                let painted = self.painted.iter().rev().find(|(key, _)| *key == cap.index);
                one(painted.map(|(_, color)| color).or(known.colors.get(cap.index))?)
            }
            GRADIENT => {
                let [from, to] = GRADIENTS[now.gradient as usize % 4];
                one(from).lerp_to_gamma(one(to), across.clamp(0.0, 1.0))
            }
            mode => {
                let light = self
                    .motion
                    .light(mode, [cap.home[0] as f32, cap.home[2] as f32], now.direction != 0);
                let many = now.multicolor || !has(mode, "color");
                // Waves of light are for one color: with all of them, the colors are the wave.
                let full = many && effects::always_lit(mode);
                let power = if full { 1.0 } else { light.power };
                if power < 0.01 {
                    return None;
                }
                let color = match many {
                    true => egui::ecolor::Hsva::new(light.hue.rem_euclid(1.0), 0.85, 1.0, 1.0).into(),
                    false => one(&now.color),
                };
                // The scene darkens what is not full, so half of the light has to go there as more than half.
                Color32::BLACK.lerp_to_gamma(color, power.powf(0.45))
            }
        })
    }

    /// How strong the lights are, from 0 to 1.
    pub fn level(&self, known: &Known) -> f32 {
        (self.now.brightness as f32 / known.info.light_max.max(1) as f32).clamp(0.0, 1.0)
    }
}

fn has(mode: u8, control: &str) -> bool {
    LIGHT_MODES
        .get(mode as usize)
        .is_some_and(|(.., controls)| controls.contains(&control))
}

/// Round colors to click, in one line. Gives the one that was clicked.
fn swatches(ui: &mut Ui, count: usize, wide: f32, on: impl Fn(usize) -> bool, fill: impl Fn(&Ui, usize, Rect)) -> Option<usize> {
    let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::hover());
    let gap = ((line.width() - wide * count as f32) / (count - 1) as f32).min(12.0);
    let mut clicked = None;
    for i in 0..count {
        let at = pos2(line.left() + (wide + gap) * i as f32, line.center().y - 13.0);
        let area = Rect::from_min_size(at, vec2(wide, 26.0));
        let id = ui.next_auto_id();
        ui.skip_ahead_auto_ids(1);
        let response = ui.interact(area, id, Sense::click());
        if response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        fill(ui, i, area.shrink(4.0));
        let ring = GRAY.gamma_multiply(hover(ui, &response));
        let ring = if on(i) { TEXT } else { ring };
        ui.painter().rect_stroke(area, 13, Stroke::new(2.0, ring), StrokeKind::Inside);
        if response.clicked() {
            clicked = Some(i);
        }
    }
    clicked
}

/// Colors ready to use, and all the others. Says when the person made up their mind.
fn colors(ui: &mut Ui, chosen: &mut String) -> bool {
    let now = chosen.clone();
    let clicked = swatches(
        ui,
        SWATCHES.len(),
        26.0,
        |i| now == SWATCHES[i],
        |ui, i, area| {
            ui.painter().rect_filled(area, 9, color(SWATCHES[i]));
        },
    );
    if let Some(i) = clicked {
        *chosen = SWATCHES[i].into();
        return true;
    }
    palette(ui, chosen)
}

impl Page {
    pub(super) fn set(&mut self, name: &'static str, value: impl Into<Value>) {
        self.save("api/settings", json!({ "changes": { name: value.into() } }));
    }

    pub(super) fn paint(&mut self, keys: Vec<usize>) {
        let color = self.lights.brush().to_owned();
        self.lights.painted.extend(keys.iter().map(|key| (*key, color.clone())));
        self.save("api/colors", json!({ "keys": keys, "color": color }));
    }

    /// A level that goes to the keyboard when the person lets go of it.
    fn level(&mut self, ui: &mut Ui, label: &str, name: &'static str, top: i64) {
        let now = &mut self.lights.now;
        let value = if name == "speed" { &mut now.speed } else { &mut now.brightness };
        let at = *value as f32 / top.max(1) as f32;
        if let Some(new) = slider(ui, label, &format!("{value} de {top}"), at.clamp(0.0, 1.0)) {
            *value = (new * top as f32).round() as i64;
            self.lights.held = Some(name);
        } else if self.lights.held == Some(name) {
            self.lights.held = None;
            let value = *value;
            self.set(name, value);
        }
    }

    pub(super) fn light_options(&mut self, ui: &mut Ui, strip: Rect, known: &Known) {
        let mode = self.lights.now.mode;
        let Some((_, name, about, _)) = LIGHT_MODES.get(mode as usize) else {
            return;
        };
        let [first, second, third] = columns(strip, [0.40, 0.29, 0.31]);
        block(ui, first, "modes", |ui| {
            title(ui, name, about, 0.0);
            ui.add_space(8.0);
            if let Some(i) = chips(ui, LIGHT_MODES.iter().map(|(_, name, ..)| *name), |i| i == mode as usize) {
                self.lights.now.mode = i as u8;
                self.set("mode", i);
            }
        });
        if mode == OFF {
            return;
        }
        block(ui, second, ("levels", mode), |ui| {
            self.level(ui, "Brilho", "brightness", known.info.light_max);
            if has(mode, "speed") {
                self.level(ui, "Velocidade", "speed", known.info.speed_max);
            }
            if effects::waits_for_keys(mode) {
                note(ui, "Este só acende com as teclas: digite no teclado para ver aqui também.");
            }
            if has(mode, "direction") {
                group(ui, "Direção");
                let now = self.lights.now.direction;
                if let Some(i) = segments(ui, &["Um lado", "Outro lado"], |i| i == now as usize) {
                    self.lights.now.direction = i as u8;
                    self.set("direction", i);
                }
            }
        });
        block(ui, third, ("colors", mode), |ui| {
            if has(mode, "color") {
                let mut many = self.lights.now.multicolor;
                switch(ui, "Todas as cores", "Desligado, usa uma cor só", &mut many);
                if many != self.lights.now.multicolor {
                    self.lights.now.multicolor = many;
                    self.set("multicolor", many);
                }
                if !many {
                    self.one_color(ui);
                }
            }
            if mode == GRADIENT {
                group(ui, "Cores do degradê");
                let now = self.lights.now.gradient as usize;
                let fill = |ui: &Ui, i: usize, area: Rect| {
                    let [from, to] = GRADIENTS[i].map(color);
                    let inside = area.shrink2(vec2(9.0, 0.0));
                    let p = ui.painter();
                    p.rect_filled(area.with_max_x(inside.right()), 9, from);
                    p.rect_filled(area.with_min_x(inside.left()), 9, to);
                    gradient(p, inside, [from, to, from, to]);
                };
                if let Some(i) = swatches(ui, GRADIENTS.len(), 60.0, |i| i == now, fill) {
                    self.lights.now.gradient = i as u8;
                    self.set("gradient", i);
                }
            }
            if mode == BY_KEY {
                self.brushes(ui);
            }
        });
    }

    fn one_color(&mut self, ui: &mut Ui) {
        let before = self.lights.now.color.clone();
        if colors(ui, &mut self.lights.now.color) {
            self.lights.held = None;
            let color = self.lights.now.color.clone();
            self.set("color", color);
        } else if self.lights.now.color != before {
            self.lights.held = Some("color");
        }
    }

    fn brushes(&mut self, ui: &mut Ui) {
        let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
        let about = "Escolha a cor e clique nas teclas";
        ui.painter().text(line.left_center(), Align2::LEFT_CENTER, about, text(13.0), DIM);
        let mut brush = self.lights.brush().to_owned();
        colors(ui, &mut brush);
        self.lights.brush = Some(brush);
        match buttons(ui, [("Pintar todas", Kind::Plain), ("Pintar WASD", Kind::Plain)]) {
            Some(0) => self.paint(self.all_keys()),
            Some(_) => self.paint(WASD.to_vec()),
            None => {}
        }
    }
}
