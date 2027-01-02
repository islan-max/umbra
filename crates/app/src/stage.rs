//! The 3D model on the screen: a picture that egui shows among everything else.
use std::rc::Rc;
use std::time::Duration;

use crate::widgets::still;
use egui::epaint::{ClippedShape, RectShape};
use egui::{Color32, CornerRadius, Painter, Rect, Response, Shape, TextureId, Ui, pos2, vec2};
use egui_directx11::Renderer;
use umbra_gfx::desk::{Desk, Shot};
use umbra_gfx::{Look, Model, Scene, View};
use windows::Win32::Graphics::Direct3D11::{ID3D11Device, ID3D11DeviceContext, ID3D11ShaderResourceView};
use windows::core::Result;

/// Stands for the picture until it is drawn.
const PENDING: TextureId = TextureId::User(u64::MAX);

pub struct Picture {
    pub model: Rc<Model>,
    pub view: View,
    pub look: Look,
    /// In pixels.
    pub size: [u32; 2],
}

/// The keyboard on its desk, and a key out of it.
pub struct Table {
    pub keyboard: Rc<Model>,
    /// What is inside a key, while one is open.
    pub inner: Option<Rc<Model>>,
    /// Of the things that bend.
    pub triangles: Rc<[u16]>,
    pub shot: Rc<Shot>,
    /// In pixels.
    pub size: [u32; 2],
}

/// What is in 3D on the screen.
pub enum Shown {
    Model(Picture),
    Desk(Table),
}

impl Shown {
    fn model(&self) -> &Rc<Model> {
        match self {
            Self::Model(picture) => &picture.model,
            Self::Desk(table) => &table.keyboard,
        }
    }
}

/// The camera around a model: the person turns it, and it knows how to go back.
pub struct Orbit {
    pub view: View,
    /// When it started going to another view, and from where.
    trip: Option<(f64, View)>,
    /// The first picture takes a while, and the trip only starts after it: how many are left.
    wait: u8,
    zoom: f32,
}

impl Orbit {
    pub fn new(view: View) -> Self {
        Self {
            view,
            trip: None,
            wait: 0,
            zoom: 1.0,
        }
    }

    /// The page opens: the camera comes to `to` from further away, while the model turns.
    pub fn enter(&mut self, to: View) {
        self.view = View {
            azimuth: to.azimuth - 0.7,
            polar: (to.polar + 0.1).min(1.5),
            distance: to.distance * 1.22,
            turn: 0.0,
        };
        (self.trip, self.wait, self.zoom) = (Some((0.0, self.view)), 2, 1.0);
    }

    pub fn leave(&mut self, now: f64) {
        self.trip = Some((now, self.view));
    }

    /// Dragging turns, the wheel brings closer, and without that it gets nearer to where it was going.
    pub fn follow(&mut self, ui: &Ui, stage: &Response, lowest: f32, to: View) {
        if stage.dragged() && stage.drag_delta() != vec2(0.0, 0.0) {
            self.trip = None;
            self.view.azimuth -= stage.drag_delta().x * 0.008;
            self.view.polar = (self.view.polar - stage.drag_delta().y * 0.008).clamp(0.08, lowest);
        }
        if stage.contains_pointer() {
            let wheel = ui.input(|input| input.smooth_scroll_delta.y);
            self.zoom = (self.zoom * (-wheel * 0.0015).exp()).clamp(0.6, 1.4);
        }
        let Some((start, from)) = &mut self.trip else { return };
        let now = ui.input(|input| input.time);
        if self.wait > 0 {
            (self.wait, *start) = (self.wait - 1, now);
        }
        let from = *from;
        let time = if still(ui) { 1.0 } else { ((now - *start) / 0.75).min(1.0) as f32 };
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

    pub fn distance(&self) -> f32 {
        self.view.distance * self.zoom
    }
}

/// Leaves the place of the picture. `area` has to match the pixels of the screen.
pub fn place(p: &Painter, area: Rect, corners: impl Into<CornerRadius>) {
    let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    p.add(RectShape::filled(area, corners, Color32::WHITE).with_texture(PENDING, whole));
}

enum Drawer {
    Model(Scene),
    Desk(Desk),
}

pub struct Stage {
    model: Rc<Model>,
    drawer: Drawer,
    shown: Option<(ID3D11ShaderResourceView, TextureId)>,
}

/// Asks for the next picture after `pace`. egui takes the time of one picture out of what it is asked to wait.
pub fn again(ui: &Ui, pace: Duration) {
    let early = Duration::from_secs_f32(ui.input(|input| input.predicted_dt));
    ui.ctx().request_repaint_after(pace + early);
}

impl Stage {
    pub fn new(device: &ID3D11Device, context: &ID3D11DeviceContext, picture: &Shown) -> Result<Self> {
        Ok(Self {
            model: picture.model().clone(),
            drawer: match picture {
                Shown::Model(picture) => Drawer::Model(Scene::new(device, context, &picture.model)?),
                Shown::Desk(table) => Drawer::Desk(Desk::new(device, context, &table.keyboard, &table.triangles)?),
            },
            shown: None,
        })
    }

    pub fn shows(&self, picture: &Shown) -> bool {
        Rc::ptr_eq(&self.model, picture.model())
    }

    /// Draws the picture, if it changed, and puts it in its place.
    pub fn draw(&mut self, picture: &Shown, renderer: &mut Renderer, shapes: &mut [ClippedShape]) -> Result<()> {
        let pending = |shape: &ClippedShape| matches!(&shape.shape, Shape::Rect(RectShape { brush: Some(brush), .. }) if brush.fill_texture_id == PENDING);
        if !shapes.iter().any(pending) {
            return Ok(()); // something covers all of it
        }
        let texture = match (&mut self.drawer, picture) {
            (Drawer::Model(scene), Shown::Model(one)) => scene.picture(&self.model, &one.view, &one.look, one.size)?,
            (Drawer::Desk(desk), Shown::Desk(table)) => {
                desk.picture([Some(&self.model), table.inner.as_deref()], &table.shot, table.size)?
            }
            _ => return Ok(()), // `shows` said that the model is another one
        };
        let id = match &self.shown {
            Some((known, id)) if known == texture => *id,
            old => {
                if let Some((_, id)) = old {
                    renderer.unregister_user_texture(*id);
                }
                let id = renderer.register_user_texture(texture.clone());
                self.shown = Some((texture.clone(), id));
                id
            }
        };
        for shape in shapes {
            if let Shape::Rect(RectShape { brush: Some(brush), .. }) = &mut shape.shape
                && brush.fill_texture_id == PENDING
            {
                std::sync::Arc::make_mut(brush).fill_texture_id = id;
            }
        }
        Ok(())
    }

    pub fn close(self, renderer: &mut Renderer) {
        if let Some((_, id)) = self.shown {
            renderer.unregister_user_texture(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_next_picture_comes_after_the_time_that_was_asked() {
        let ctx = egui::Context::default();
        let wait = |pace| {
            let output = ctx.run_ui(Default::default(), |ui| again(ui, pace));
            output.viewport_output[&egui::ViewportId::ROOT].repaint_delay
        };
        wait(Duration::ZERO); // the first one always asks for another
        wait(Duration::ZERO);
        let pace = Duration::from_millis(33);
        let given = wait(pace);
        assert!(given >= pace && given < pace * 2, "{given:?}");
    }
}
