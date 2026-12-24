//! The 3D model on the screen: a picture that egui shows among everything else.
use std::rc::Rc;

use egui::epaint::ClippedShape;
use egui::{Color32, Mesh, Painter, Rect, Shape, TextureId, pos2};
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
