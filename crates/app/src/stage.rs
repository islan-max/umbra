//! The 3D model on the screen: a picture that egui shows among everything else.
use std::rc::Rc;

use egui::epaint::ClippedShape;
use egui::{Color32, Mesh, Painter, Rect, Response, Shape, TextureId, Ui, pos2, vec2};
use egui_directx11::Renderer;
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

/// The camera around a model: the person turns it, and it knows how to go back.
pub struct Orbit {
    pub view: View,
    /// When it started going to another view, and from where.
    trip: Option<(f64, View)>,
    zoom: f32,
}

impl Orbit {
    pub fn new(view: View) -> Self {
        Self {
            view,
            trip: None,
            zoom: 1.0,
        }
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
        let Some((start, from)) = self.trip else { return };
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

    pub fn distance(&self) -> f32 {
        self.view.distance * self.zoom
    }
}

/// Leaves the place of the picture. `area` has to match the pixels of the screen.
pub fn place(p: &Painter, area: Rect) {
    let mut mesh = Mesh::with_texture(PENDING);
    mesh.add_rect_with_uv(area, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    p.add(Shape::mesh(mesh));
}

pub struct Stage {
    model: Rc<Model>,
    scene: Scene,
    shown: Option<(ID3D11ShaderResourceView, TextureId)>,
}

impl Stage {
    pub fn new(device: &ID3D11Device, context: &ID3D11DeviceContext, picture: &Picture) -> Result<Self> {
        Ok(Self {
            model: picture.model.clone(),
            scene: Scene::new(device, context, &picture.model)?,
            shown: None,
        })
    }

    pub fn shows(&self, picture: &Picture) -> bool {
        Rc::ptr_eq(&self.model, &picture.model)
    }

    /// Draws the picture, if it changed, and puts it in its place.
    pub fn draw(&mut self, picture: &Picture, renderer: &mut Renderer, shapes: &mut [ClippedShape]) -> Result<()> {
        let texture = self.scene.picture(&self.model, &picture.view, &picture.look, picture.size)?;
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
            if let Shape::Mesh(mesh) = &mut shape.shape
                && mesh.texture_id == PENDING
            {
                std::sync::Arc::make_mut(mesh).texture_id = id;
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
