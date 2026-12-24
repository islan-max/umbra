//! The picture of a model, drawn with Direct3D 11 into a texture.
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::{Result, s};

use crate::model::Model;
use crate::view::{Camera, Matrix, Vec3, View, look, mul};

/// Side of the shadow map, in pixels. The shader knows it too.
const SHADOW: u32 = 1024;
const SAMPLES: u32 = 4;
/// Where the main light is.
const LAMP: Vec3 = [-9.0, 20.0, 7.0];

macro_rules! shader {
    ($name:literal) => {
        include_bytes!(concat!(env!("OUT_DIR"), "/", $name))
    };
}

/// What changes in a model besides the point of view.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    /// Color of the materials that differ from the file.
    pub colors: &'static [(&'static str, u32)],
    /// Parts tinted with the accent, and how much.
    pub lit: Vec<(usize, f32)>,
    pub accent: [u8; 3],
}

#[repr(C)]
struct FrameData {
    screen: Matrix,
    lamp: Matrix,
    eye: Vec3,
    unused: f32,
    size: [f32; 4],
}

#[repr(C)]
struct PartData {
    world: Matrix,
    color: Vec3,
    roughness: f32,
    glow: Vec3,
    metal: f32,
}

struct Target {
    size: [u32; 2],
    /// Several samples for each pixel, which end up in `flat`.
    smooth: ID3D11Texture2D,
    paint: ID3D11RenderTargetView,
    depth: ID3D11DepthStencilView,
    flat: ID3D11Texture2D,
    picture: ID3D11ShaderResourceView,
}

pub struct Scene {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    layout: ID3D11InputLayout,
    part: (ID3D11VertexShader, ID3D11PixelShader),
    floor: (ID3D11VertexShader, ID3D11PixelShader),
    caster: ID3D11VertexShader,
    solid: ID3D11RasterizerState,
    compare: ID3D11SamplerState,
    shadow: (ID3D11DepthStencilView, ID3D11ShaderResourceView),
    /// Positions, normals and triangles of the whole model.
    data: ID3D11Buffer,
    frame: ID3D11Buffer,
    parts: Vec<ID3D11Buffer>,
    target: Option<Target>,
    drawn: Option<(View, Look)>,
}

/// Runs a call of Direct3D that writes what it made into a place it is given.
fn made<T>(call: impl FnOnce(Option<*mut Option<T>>) -> Result<()>) -> Result<T> {
    let mut out = None;
    call(Some(&mut out))?;
    Ok(out.expect("Direct3D said it was made"))
}

fn constants<T>(device: &ID3D11Device) -> Result<ID3D11Buffer> {
    let about = D3D11_BUFFER_DESC {
        ByteWidth: size_of::<T>() as u32,
        BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
        ..Default::default()
    };
    made(|out| unsafe { device.CreateBuffer(&about, None, out) })
}

fn texture(device: &ID3D11Device, [width, height]: [u32; 2], format: DXGI_FORMAT, samples: u32, bind: i32) -> Result<ID3D11Texture2D> {
    let about = D3D11_TEXTURE2D_DESC {
        Width: width,
        Height: height,
        MipLevels: 1,
        ArraySize: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: samples,
            Quality: 0,
        },
        BindFlags: bind as u32,
        ..Default::default()
    };
    made(|out| unsafe { device.CreateTexture2D(&about, None, out) })
}

/// Screen color to light.
fn linear(color: [u8; 3]) -> Vec3 {
    color.map(|c| {
        let c = c as f32 / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    })
}

fn area([width, height]: [u32; 2]) -> D3D11_VIEWPORT {
    D3D11_VIEWPORT {
        Width: width as f32,
        Height: height as f32,
        MaxDepth: 1.0,
        ..Default::default()
    }
}

impl Target {
    fn new(device: &ID3D11Device, size: [u32; 2]) -> Result<Self> {
        let color = DXGI_FORMAT_R8G8B8A8_UNORM;
        let smooth = texture(device, size, color, SAMPLES, D3D11_BIND_RENDER_TARGET.0)?;
        let depth = texture(device, size, DXGI_FORMAT_D16_UNORM, SAMPLES, D3D11_BIND_DEPTH_STENCIL.0)?;
        let flat = texture(device, size, color, 1, D3D11_BIND_SHADER_RESOURCE.0)?;
        unsafe {
            Ok(Self {
                size,
                paint: made(|out| device.CreateRenderTargetView(&smooth, None, out))?,
                depth: made(|out| device.CreateDepthStencilView(&depth, None, out))?,
                picture: made(|out| device.CreateShaderResourceView(&flat, None, out))?,
                smooth,
                flat,
            })
        }
    }
}

impl Scene {
    pub fn new(device: &ID3D11Device, context: &ID3D11DeviceContext, model: &Model) -> Result<Self> {
        let input = |name, slot| D3D11_INPUT_ELEMENT_DESC {
            SemanticName: name,
            Format: DXGI_FORMAT_R16G16B16A16_SNORM,
            InputSlot: slot,
            InputSlotClass: D3D11_INPUT_PER_VERTEX_DATA,
            ..Default::default()
        };
        let solid = D3D11_RASTERIZER_DESC {
            FillMode: D3D11_FILL_SOLID,
            CullMode: D3D11_CULL_NONE,
            FrontCounterClockwise: true.into(),
            DepthClipEnable: true.into(),
            MultisampleEnable: true.into(),
            ..Default::default()
        };
        let compare = D3D11_SAMPLER_DESC {
            Filter: D3D11_FILTER_COMPARISON_MIN_MAG_LINEAR_MIP_POINT,
            AddressU: D3D11_TEXTURE_ADDRESS_BORDER,
            AddressV: D3D11_TEXTURE_ADDRESS_BORDER,
            AddressW: D3D11_TEXTURE_ADDRESS_BORDER,
            BorderColor: [1.0; 4],
            ComparisonFunc: D3D11_COMPARISON_LESS_EQUAL,
            ..Default::default()
        };
        let data = D3D11_BUFFER_DESC {
            ByteWidth: model.data.len() as u32,
            Usage: D3D11_USAGE_IMMUTABLE,
            BindFlags: (D3D11_BIND_VERTEX_BUFFER.0 | D3D11_BIND_INDEX_BUFFER.0) as u32,
            ..Default::default()
        };
        let bytes = D3D11_SUBRESOURCE_DATA {
            pSysMem: model.data.as_ptr().cast(),
            ..Default::default()
        };
        let bind = D3D11_BIND_DEPTH_STENCIL.0 | D3D11_BIND_SHADER_RESOURCE.0;
        let map = texture(device, [SHADOW; 2], DXGI_FORMAT_R16_TYPELESS, 1, bind)?;
        let write = D3D11_DEPTH_STENCIL_VIEW_DESC {
            Format: DXGI_FORMAT_D16_UNORM,
            ViewDimension: D3D11_DSV_DIMENSION_TEXTURE2D,
            ..Default::default()
        };
        let read = D3D11_SHADER_RESOURCE_VIEW_DESC {
            Format: DXGI_FORMAT_R16_UNORM,
            ViewDimension: D3D_SRV_DIMENSION_TEXTURE2D,
            Anonymous: D3D11_SHADER_RESOURCE_VIEW_DESC_0 {
                Texture2D: D3D11_TEX2D_SRV {
                    MostDetailedMip: 0,
                    MipLevels: 1,
                },
            },
        };
        let vertex = |code: &[u8]| made(|out| unsafe { device.CreateVertexShader(code, None, out) });
        let pixel = |code: &[u8]| made(|out| unsafe { device.CreatePixelShader(code, None, out) });
        let elements = [input(s!("POSITION"), 0), input(s!("NORMAL"), 1)];
        unsafe {
            Ok(Self {
                layout: made(|out| device.CreateInputLayout(&elements, shader!("part.vs"), out))?,
                part: (vertex(shader!("part.vs"))?, pixel(shader!("part.ps"))?),
                floor: (vertex(shader!("floor.vs"))?, pixel(shader!("floor.ps"))?),
                caster: vertex(shader!("caster.vs"))?,
                solid: made(|out| device.CreateRasterizerState(&solid, out))?,
                compare: made(|out| device.CreateSamplerState(&compare, out))?,
                shadow: (
                    made(|out| device.CreateDepthStencilView(&map, Some(&write), out))?,
                    made(|out| device.CreateShaderResourceView(&map, Some(&read), out))?,
                ),
                data: made(|out| device.CreateBuffer(&data, Some(&bytes), out))?,
                frame: constants::<FrameData>(device)?,
                parts: model.parts.iter().map(|_| constants::<PartData>(device)).collect::<Result<_>>()?,
                target: None,
                drawn: None,
                device: device.clone(),
                context: context.clone(),
            })
        }
    }

    /// The picture with this size, in pixels. Nothing is drawn if it would come out the same.
    pub fn picture(&mut self, model: &Model, view: &View, look: &Look, size: [u32; 2]) -> Result<&ID3D11ShaderResourceView> {
        if self.target.as_ref().is_none_or(|target| target.size != size) {
            self.target = None; // gives the memory back before asking for more
            self.target = Some(Target::new(&self.device, size)?);
            self.drawn = None;
        }
        let target = self.target.as_ref().expect("made above");
        let same = |(old, looked): &(View, Look)| old == view && looked == look;
        if !self.drawn.as_ref().is_some_and(same) {
            self.draw(target, model, view, look, size);
            self.drawn = Some((*view, look.clone()));
        }
        Ok(&target.picture)
    }

    fn draw(&self, target: &Target, model: &Model, view: &View, look: &Look, size: [u32; 2]) {
        let context = &self.context;
        let [width, height] = size.map(|side| side as f32);
        let camera = Camera::new(view, model.middle, width / height);
        let turned = self.drawn.as_ref().is_none_or(|(old, _)| old.turn != view.turn);
        unsafe {
            context.ClearState();
            self.fill(&camera, model, look, [width, height]);
            context.IASetInputLayout(&self.layout);
            context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            context.IASetIndexBuffer(&self.data, DXGI_FORMAT_R16_UINT, 0);
            context.RSSetState(&self.solid);
            context.VSSetConstantBuffers(0, Some(&[Some(self.frame.clone())]));
            context.PSSetConstantBuffers(0, Some(&[Some(self.frame.clone())]));

            // The light does not follow the camera, so its shadow stays until the model moves.
            if turned {
                context.ClearDepthStencilView(&self.shadow.0, D3D11_CLEAR_DEPTH.0, 1.0, 0);
                context.OMSetRenderTargets(None, &self.shadow.0);
                context.RSSetViewports(Some(&[area([SHADOW; 2])]));
                context.VSSetShader(&self.caster, None);
                self.shapes(model);
            }

            context.ClearRenderTargetView(&target.paint, &[0.0; 4]);
            context.ClearDepthStencilView(&target.depth, D3D11_CLEAR_DEPTH.0, 1.0, 0);
            context.OMSetRenderTargets(Some(&[Some(target.paint.clone())]), &target.depth);
            context.RSSetViewports(Some(&[area(size)]));
            context.VSSetShader(&self.part.0, None);
            context.PSSetShader(&self.part.1, None);
            context.PSSetShaderResources(0, Some(&[Some(self.shadow.1.clone())]));
            context.PSSetSamplers(0, Some(&[Some(self.compare.clone())]));
            self.shapes(model);

            context.IASetInputLayout(None);
            context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            context.VSSetShader(&self.floor.0, None);
            context.PSSetShader(&self.floor.1, None);
            context.Draw(4, 0);

            context.ResolveSubresource(&target.flat, 0, &target.smooth, 0, DXGI_FORMAT_R8G8B8A8_UNORM);
            context.ClearState();
        }
    }

    /// Tells the shaders about the camera and every part.
    fn fill(&self, camera: &Camera, model: &Model, about: &Look, [width, height]: [f32; 2]) {
        let write = |buffer: &ID3D11Buffer, data: *const _| unsafe { self.context.UpdateSubresource(buffer, 0, None, data, 0, 0) };
        // Everything within 10 cm of the middle, from 4 to 44 cm away from the lamp.
        let wide = [
            [0.1, 0.0, 0.0, 0.0],
            [0.0, 0.1, 0.0, 0.0],
            [0.0, 0.0, -0.025, 0.0],
            [0.0, 0.0, -0.1, 1.0],
        ];
        let frame = FrameData {
            screen: camera.screen,
            lamp: mul(look(LAMP, LAMP), wide),
            eye: camera.eye,
            unused: 0.0,
            size: [width, height, 0.0, 0.0],
        };
        write(&self.frame, (&raw const frame).cast());
        let accent = linear(about.accent);
        for (index, (part, buffer)) in model.parts.iter().zip(&self.parts).enumerate() {
            let material = &part.material;
            let [r, g, b, _] = material.surface.base_color_factor;
            let color = match about.colors.iter().find(|(name, _)| *name == material.name) {
                Some((_, hex)) => linear([(hex >> 16) as u8, (hex >> 8) as u8, *hex as u8]),
                None => [r, g, b],
            };
            let lit = about.lit.iter().find(|(part, _)| *part == index).map_or(0.0, |(_, lit)| *lit);
            let [x, y, z] = part.place;
            let place = [
                [part.scale, 0.0, 0.0, 0.0],
                [0.0, part.scale, 0.0, 0.0],
                [0.0, 0.0, part.scale, 0.0],
                [x, y, z, 1.0],
            ];
            let data = PartData {
                world: mul(place, camera.world),
                color: std::array::from_fn(|i| color[i] + (accent[i] - color[i]) * lit),
                roughness: material.surface.roughness_factor,
                glow: std::array::from_fn(|i| material.emissive_factor[i] + accent[i] * lit * 0.5),
                metal: material.surface.metallic_factor,
            };
            write(buffer, (&raw const data).cast());
        }
    }

    fn shapes(&self, model: &Model) {
        let data = [Some(self.data.clone()), Some(self.data.clone())];
        for (part, buffer) in model.parts.iter().zip(&self.parts) {
            let starts = [part.positions as u32, part.normals as u32];
            unsafe {
                self.context
                    .IASetVertexBuffers(0, 2, Some(data.as_ptr()), Some([8, 8].as_ptr()), Some(starts.as_ptr()));
                self.context.VSSetConstantBuffers(1, Some(&[Some(buffer.clone())]));
                self.context.PSSetConstantBuffers(1, Some(&[Some(buffer.clone())]));
                self.context.DrawIndexed(part.count as u32, part.indices as u32 / 2, 0);
            }
        }
    }
}
