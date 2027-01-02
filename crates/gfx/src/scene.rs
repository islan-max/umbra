//! The picture of a model, drawn with Direct3D 11 into a texture.
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::{Result, s};

use crate::model::Model;
use crate::view::{Camera, Matrix, Vec3, View, look_at, mul, turned};

/// Side of the shadow map, in pixels. The shader knows it too.
const SHADOW: u32 = 1024;
const SAMPLES: u32 = 4;
/// The picture is drawn in pieces, so the memory for its smooth edges does not grow with the window.
pub(crate) const PIECE: [u32; 2] = [1024, 512];
pub(crate) const COLOR: DXGI_FORMAT = DXGI_FORMAT_R8G8B8A8_UNORM;
/// Where the main light is.
const LAMP: Vec3 = [-9.0, 20.0, 7.0];
/// What it lights: everything within 10 cm of the middle, from 4 to 44 cm away from it.
const WIDE: Matrix = [
    [0.1, 0.0, 0.0, 0.0],
    [0.0, 0.1, 0.0, 0.0],
    [0.0, 0.0, -0.025, 0.0],
    [0.0, 0.0, -0.1, 1.0],
];

macro_rules! shader {
    ($name:literal) => {
        include_bytes!(concat!(env!("OUT_DIR"), "/", $name))
    };
}

pub(crate) use shader;

/// A part that takes another color, and glows with it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tint {
    pub part: usize,
    pub color: [u8; 3],
    /// From 0 to 1.
    pub amount: f32,
}

/// A part turned around a point of the model.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lean {
    pub part: usize,
    pub pivot: Vec3,
    /// The axis, as long as the angle in radians.
    pub by: Vec3,
}

/// What changes in a model besides the point of view.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    /// Color of the materials that differ from the file.
    pub colors: &'static [(&'static str, u32)],
    pub tints: Vec<Tint>,
    /// Parts below their place, and how much.
    pub sunk: Vec<(usize, f32)>,
    pub leans: Vec<Lean>,
    /// The whole model turned around its middle, as in `Lean`.
    pub tilt: Vec3,
}

#[repr(C)]
struct FrameData {
    screen: Matrix,
    lamp: Matrix,
    eye: Vec3,
    unused: f32,
    size: [f32; 2],
    corner: [f32; 2],
}

#[repr(C)]
struct PartData {
    world: Matrix,
    color: Vec3,
    roughness: f32,
    glow: Vec3,
    metal: f32,
    place: Vec3,
    skin: f32,
}

/// Where each piece is drawn: several samples for each pixel, which end up in `flat`.
pub(crate) struct Easel {
    pub smooth: ID3D11Texture2D,
    pub paint: ID3D11RenderTargetView,
    pub depth: ID3D11DepthStencilView,
    pub flat: ID3D11Texture2D,
}

pub(crate) struct Target {
    pub size: [u32; 2],
    pub texture: ID3D11Texture2D,
    pub picture: ID3D11ShaderResourceView,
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
    easel: Easel,
    target: Option<Target>,
    drawn: Option<(View, Look)>,
}

/// Runs a call of Direct3D that writes what it made into a place it is given.
pub(crate) fn made<T>(call: impl FnOnce(Option<*mut Option<T>>) -> Result<()>) -> Result<T> {
    let mut out = None;
    call(Some(&mut out))?;
    Ok(out.expect("Direct3D said it was made"))
}

pub(crate) fn constants<T>(device: &ID3D11Device) -> Result<ID3D11Buffer> {
    let about = D3D11_BUFFER_DESC {
        ByteWidth: size_of::<T>() as u32,
        BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
        ..Default::default()
    };
    made(|out| unsafe { device.CreateBuffer(&about, None, out) })
}

/// Points and triangles that never change.
pub(crate) fn fixed<T>(device: &ID3D11Device, data: &[T]) -> Result<ID3D11Buffer> {
    let about = D3D11_BUFFER_DESC {
        ByteWidth: size_of_val(data) as u32,
        Usage: D3D11_USAGE_IMMUTABLE,
        BindFlags: (D3D11_BIND_VERTEX_BUFFER.0 | D3D11_BIND_INDEX_BUFFER.0) as u32,
        ..Default::default()
    };
    let bytes = D3D11_SUBRESOURCE_DATA {
        pSysMem: data.as_ptr().cast(),
        ..Default::default()
    };
    made(|out| unsafe { device.CreateBuffer(&about, Some(&bytes), out) })
}

pub(crate) fn texture(
    device: &ID3D11Device,
    [width, height]: [u32; 2],
    format: DXGI_FORMAT,
    samples: u32,
    bind: i32,
) -> Result<ID3D11Texture2D> {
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

/// A picture of how far everything is from the light: to write and to read.
pub(crate) fn shadow_map(device: &ID3D11Device, side: u32) -> Result<(ID3D11DepthStencilView, ID3D11ShaderResourceView)> {
    let bind = D3D11_BIND_DEPTH_STENCIL.0 | D3D11_BIND_SHADER_RESOURCE.0;
    let map = texture(device, [side; 2], DXGI_FORMAT_R16_TYPELESS, 1, bind)?;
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
    Ok((
        made(|out| unsafe { device.CreateDepthStencilView(&map, Some(&write), out) })?,
        made(|out| unsafe { device.CreateShaderResourceView(&map, Some(&read), out) })?,
    ))
}

/// Both sides of every triangle.
pub(crate) const SOLID: D3D11_RASTERIZER_DESC = D3D11_RASTERIZER_DESC {
    FillMode: D3D11_FILL_SOLID,
    CullMode: D3D11_CULL_NONE,
    FrontCounterClockwise: windows::core::BOOL(1),
    DepthBias: 0,
    DepthBiasClamp: 0.0,
    SlopeScaledDepthBias: 0.0,
    DepthClipEnable: windows::core::BOOL(1),
    ScissorEnable: windows::core::BOOL(0),
    MultisampleEnable: windows::core::BOOL(1),
    AntialiasedLineEnable: windows::core::BOOL(0),
};

/// How the shadow map is compared: everything out of it is lit.
pub(crate) const COMPARE: D3D11_SAMPLER_DESC = D3D11_SAMPLER_DESC {
    Filter: D3D11_FILTER_COMPARISON_MIN_MAG_LINEAR_MIP_POINT,
    AddressU: D3D11_TEXTURE_ADDRESS_BORDER,
    AddressV: D3D11_TEXTURE_ADDRESS_BORDER,
    AddressW: D3D11_TEXTURE_ADDRESS_BORDER,
    MipLODBias: 0.0,
    MaxAnisotropy: 0,
    ComparisonFunc: D3D11_COMPARISON_LESS_EQUAL,
    BorderColor: [1.0; 4],
    MinLOD: 0.0,
    MaxLOD: 0.0,
};

/// Screen color to light.
pub(crate) fn linear(color: [u8; 3]) -> Vec3 {
    color.map(|c| {
        let c = c as f32 / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    })
}

pub(crate) fn area([width, height]: [u32; 2], [x, y]: [u32; 2]) -> D3D11_VIEWPORT {
    D3D11_VIEWPORT {
        TopLeftX: -(x as f32),
        TopLeftY: -(y as f32),
        Width: width as f32,
        Height: height as f32,
        MaxDepth: 1.0,
        ..Default::default()
    }
}

impl Easel {
    pub fn new(device: &ID3D11Device, depth: DXGI_FORMAT) -> Result<Self> {
        let smooth = texture(device, PIECE, COLOR, SAMPLES, D3D11_BIND_RENDER_TARGET.0)?;
        let depth = texture(device, PIECE, depth, SAMPLES, D3D11_BIND_DEPTH_STENCIL.0)?;
        unsafe {
            Ok(Self {
                paint: made(|out| device.CreateRenderTargetView(&smooth, None, out))?,
                depth: made(|out| device.CreateDepthStencilView(&depth, None, out))?,
                flat: texture(device, PIECE, COLOR, 1, D3D11_BIND_SHADER_RESOURCE.0)?,
                smooth,
            })
        }
    }
}

impl Target {
    pub fn new(device: &ID3D11Device, size: [u32; 2]) -> Result<Self> {
        let texture = texture(device, size, COLOR, 1, D3D11_BIND_SHADER_RESOURCE.0)?;
        Ok(Self {
            size,
            picture: made(|out| unsafe { device.CreateShaderResourceView(&texture, None, out) })?,
            texture,
        })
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
        let vertex = |code: &[u8]| made(|out| unsafe { device.CreateVertexShader(code, None, out) });
        let pixel = |code: &[u8]| made(|out| unsafe { device.CreatePixelShader(code, None, out) });
        let elements = [input(s!("POSITION"), 0), input(s!("NORMAL"), 1)];
        unsafe {
            Ok(Self {
                layout: made(|out| device.CreateInputLayout(&elements, shader!("part.vs"), out))?,
                part: (vertex(shader!("part.vs"))?, pixel(shader!("part.ps"))?),
                floor: (vertex(shader!("floor.vs"))?, pixel(shader!("floor.ps"))?),
                caster: vertex(shader!("caster.vs"))?,
                solid: made(|out| device.CreateRasterizerState(&SOLID, out))?,
                compare: made(|out| device.CreateSamplerState(&COMPARE, out))?,
                shadow: shadow_map(device, SHADOW)?,
                data: fixed(device, model.data)?,
                frame: constants::<FrameData>(device)?,
                parts: model.parts.iter().map(|_| constants::<PartData>(device)).collect::<Result<_>>()?,
                easel: Easel::new(device, DXGI_FORMAT_D16_UNORM)?,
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
        let [width, height] = size;
        let camera = Camera::new(view, model.middle, width as f32 / height as f32);
        let mut frame = FrameData {
            screen: camera.screen,
            lamp: mul(look_at(LAMP, LAMP), WIDE),
            eye: camera.eye,
            unused: 0.0,
            size: size.map(|side| side as f32),
            corner: [0.0; 2],
        };
        let turned = self
            .drawn
            .as_ref()
            .is_none_or(|(old, looked)| old.turn != view.turn || looked.tilt != look.tilt || looked.leans != look.leans);
        unsafe {
            context.ClearState();
            self.write(&self.frame, &frame);
            self.fill(&camera, model, look);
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
                context.RSSetViewports(Some(&[area([SHADOW; 2], [0; 2])]));
                context.VSSetShader(&self.caster, None);
                self.shapes(model);
            }

            let easel = &self.easel;
            context.OMSetRenderTargets(Some(&[Some(easel.paint.clone())]), &easel.depth);
            context.PSSetShaderResources(0, Some(&[Some(self.shadow.1.clone())]));
            context.PSSetSamplers(0, Some(&[Some(self.compare.clone())]));
            for y in (0..height).step_by(PIECE[1] as usize) {
                for x in (0..width).step_by(PIECE[0] as usize) {
                    frame.corner = [x as f32, y as f32];
                    self.write(&self.frame, &frame);
                    context.ClearRenderTargetView(&easel.paint, &[0.0; 4]);
                    context.ClearDepthStencilView(&easel.depth, D3D11_CLEAR_DEPTH.0, 1.0, 0);
                    context.RSSetViewports(Some(&[area(size, [x, y])]));
                    context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
                    context.VSSetShader(&self.part.0, None);
                    context.PSSetShader(&self.part.1, None);
                    self.shapes(model);
                    context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
                    context.VSSetShader(&self.floor.0, None);
                    context.PSSetShader(&self.floor.1, None);
                    context.Draw(4, 0);
                    context.ResolveSubresource(&easel.flat, 0, &easel.smooth, 0, COLOR);
                    let piece = D3D11_BOX {
                        right: PIECE[0].min(width - x),
                        bottom: PIECE[1].min(height - y),
                        back: 1,
                        ..Default::default()
                    };
                    context.CopySubresourceRegion(&target.texture, 0, x, y, 0, &easel.flat, 0, Some(&piece));
                }
            }
            context.ClearState();
        }
    }

    fn write<T>(&self, buffer: &ID3D11Buffer, data: &T) {
        unsafe { self.context.UpdateSubresource(buffer, 0, None, (&raw const *data).cast(), 0, 0) };
    }

    /// Tells the shaders about every part.
    fn fill(&self, camera: &Camera, model: &Model, about: &Look) {
        let whole = mul(turned(about.tilt, [0.0, model.middle, 0.0]), camera.world);
        for (index, (part, buffer)) in model.parts.iter().zip(&self.parts).enumerate() {
            let material = &part.material;
            let [r, g, b, _] = material.surface.base_color_factor;
            let color = match about.colors.iter().find(|(name, _)| *name == material.name) {
                Some((_, hex)) => linear([(hex >> 16) as u8, (hex >> 8) as u8, *hex as u8]),
                None => [r, g, b],
            };
            let tint = about.tints.iter().find(|tint| tint.part == index);
            let (tint, amount) = tint.map_or(([0.0; 3], 0.0), |tint| (linear(tint.color), tint.amount));
            let sunk = about.sunk.iter().find(|(part, _)| *part == index).map_or(0.0, |(_, depth)| *depth);
            let [x, y, z] = part.place;
            let place = [
                [part.scale, 0.0, 0.0, 0.0],
                [0.0, part.scale, 0.0, 0.0],
                [0.0, 0.0, part.scale, 0.0],
                [x, y - sunk, z, 1.0],
            ];
            let place = match about.leans.iter().find(|lean| lean.part == index) {
                Some(lean) => mul(place, turned(lean.by, lean.pivot)),
                None => place,
            };
            let data = PartData {
                world: mul(place, whole),
                color: std::array::from_fn(|i| color[i] + (tint[i] - color[i]) * amount),
                roughness: material.surface.roughness_factor,
                glow: std::array::from_fn(|i| material.emissive_factor[i] + tint[i] * amount * 0.5),
                metal: material.surface.metallic_factor,
                place: part.place,
                skin: material.extras.skin,
            };
            self.write(buffer, &data);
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
