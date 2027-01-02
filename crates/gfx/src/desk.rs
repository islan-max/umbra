//! A keyboard on a dark desk, lit by its own lights too, and one of its keys taken apart in front of it.
use std::ops::Range;
use std::rc::Rc;

use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::{Result, s};

use crate::model::Model;
use crate::scene::{COLOR, COMPARE, Easel, PIECE, SOLID, Target, area, constants, fixed, made, shader, shadow_map};
use crate::view::{Camera, Matrix, Vec3, look_at, mul, sub, unit};

/// Side of the shadow maps, in pixels. The shader knows it too.
const SHADOW: u32 = 2048;
/// The open key is small, so less is enough.
const OPEN_SHADOW: u32 = 1024;
/// What is behind clear plastic where there is nothing: half light, as in the first version of the scene.
const BEHIND: f32 = 0.6726;
/// The light of the room: 9 squares, one under the other.
const ROOM: [usize; 2] = [48, 48 * 9];
/// Where the lights are: the main one and a bluish one behind.
const SUN: Vec3 = [-16.0, 34.0, 10.0];
const RIM: Vec3 = [18.0, 10.0, -26.0];
const BLUISH: Vec3 = [0.591, 0.672, 1.0];
/// The same two for the open key, seen from the camera.
const KEY_SUN: Vec3 = [-7.0, 13.0, 9.0];
const KEY_RIM: Vec3 = [10.0, 4.0, -11.0];
/// The light of the LEDs on the keyboard: pixels for each centimeter, and the size in centimeters.
const LED_SCALE: usize = 16;
const LED_AREA: [usize; 2] = [32, 11];
/// Side of the picture of the relief of the surfaces.
const BUMPS: usize = 256;

/// What changes the way a piece is painted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Plain,
    /// Under the keys: no shadow falls on it.
    Buried,
    /// The outside of the keyboard, which is lit inside.
    Case,
    Cap,
    Cloth,
    /// Fades away where the cloth coordinate says.
    Cord,
    /// Clear plastic.
    Clear,
}

/// How a piece looks.
#[derive(Clone, Copy, Debug)]
pub struct Paint {
    pub kind: Kind,
    pub color: Vec3,
    pub roughness: f32,
    pub metal: f32,
    pub glow: Vec3,
    /// How much of the light of the LEDs it takes.
    pub spill: Vec3,
    /// How much of all the other lights.
    pub shade: f32,
    pub relief: f32,
    /// How high it is over what is under it, in centimeters: thin layers of ink.
    pub lift: f32,
    pub casts: bool,
}

/// A part of a model where it is now. The matrix takes it from the size in the file to the world.
#[derive(Clone, Copy, Debug)]
pub struct Piece {
    /// 0 is the keyboard and 1 is what is inside a key.
    pub model: usize,
    pub part: usize,
    pub place: Matrix,
    pub paint: Paint,
}

/// A point of something that bends.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Point {
    pub at: Vec3,
    pub normal: Vec3,
    pub cloth: [f32; 2],
}

/// Triangles of things that bend.
#[derive(Clone, Debug)]
pub struct Soft {
    pub triangles: Range<u32>,
    pub paint: Paint,
}

/// A lit LED, seen from above.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Led {
    pub at: [f32; 2],
    /// Under a long key the light spreads.
    pub long: bool,
    /// As light, not as screen color.
    pub color: Vec3,
}

/// The LED inside the open key.
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    pub at: Vec3,
    pub way: Vec3,
    pub light: Vec3,
}

/// A key out of the keyboard.
pub struct Open {
    /// From 0 to 1: how much of the keyboard is hidden.
    pub veil: f32,
    pub middle: Vec3,
    pub pieces: Vec<Piece>,
    pub spot: Option<Spot>,
}

/// Everything in one picture.
pub struct Shot {
    pub camera: Camera,
    /// World to keyboard.
    pub board: Matrix,
    /// Equal shapes together are drawn at once.
    pub pieces: Vec<Piece>,
    pub points: Vec<Point>,
    pub soft: Vec<Soft>,
    pub leds: Rc<Vec<Led>>,
    pub power: f32,
    /// How fast the light of the LEDs fades up the side of a key, and how much of it a key takes.
    pub reach: f32,
    pub cap_light: f32,
    /// The dark under the keyboard: how much, its size and how far it turned.
    pub contact: [f32; 3],
    pub open: Option<Open>,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Frame {
    screen: Matrix,
    lamp: Matrix,
    board: Matrix,
    /// A direction or a place, and a number that fits in the gap.
    eye: (Vec3, f32),
    key_at: (Vec3, f32),
    key_light: (Vec3, f32),
    rim_at: (Vec3, f32),
    rim_light: (Vec3, f32),
    fill_at: (Vec3, f32),
    fill_light: (Vec3, f32),
    spot_at: (Vec3, f32),
    spot_way: (Vec3, f32),
    spot_light: (Vec3, f32),
}

#[repr(C)]
struct Tile {
    size: [f32; 2],
    corner: [f32; 2],
}

/// How the shaders take a piece.
#[repr(C)]
#[derive(Clone, Copy)]
struct Look {
    place: [Vec3; 4],
    color: [f32; 4],
    glow: [f32; 4],
    spill: [f32; 4],
    about: [f32; 4],
}

impl Look {
    fn new(place: &Matrix, size: f32, paint: &Paint) -> Self {
        let kind = match paint.kind {
            Kind::Plain | Kind::Clear => 0.0,
            Kind::Buried => 1.0,
            Kind::Case => 2.0,
            Kind::Cap => 3.0,
            Kind::Cloth => 4.0,
            Kind::Cord => 5.0,
        };
        let with = |[x, y, z]: Vec3, w| [x, y, z, w];
        Self {
            place: place.map(|[x, y, z, _]| [x, y, z]),
            color: with(paint.color, paint.roughness),
            glow: with(paint.glow, paint.metal),
            spill: with(paint.spill, paint.shade),
            about: [kind, size, paint.relief, paint.lift],
        }
    }
}

/// Equal shapes, one after the other.
struct Run {
    model: usize,
    part: usize,
    looks: Range<u32>,
    clear: bool,
}

/// Everything that the shaders read about the pieces.
struct Looks {
    data: Vec<Look>,
    /// What throws a shadow: of the keyboard, and of the open key.
    casters: [Vec<Run>; 2],
    /// What is seen in each tile of the picture.
    board: Vec<Vec<Run>>,
    open: Vec<Vec<Run>>,
    /// Where the things that bend begin.
    soft: u32,
}

impl Looks {
    fn new(models: [Option<&Model>; 2], shot: &Shot, size: [u32; 2]) -> Self {
        let open = shot.open.as_ref().map_or(&[][..], |open| &open.pieces);
        let mut data = Vec::with_capacity((shot.pieces.len() + open.len()) * 2);
        let casters = [&shot.pieces, open].map(|pieces| runs(models, pieces.iter().filter(|piece| piece.paint.casts), &mut data));
        let [board, open] = [&shot.pieces, open].map(|pieces| {
            let seen = |piece| bounds(models, piece, &shot.camera.screen, size);
            let seen: Vec<_> = pieces.iter().map(seen).collect();
            let one = |corner: [u32; 2]| {
                // Ink stands out a little, and clear plastic shows what is around it.
                let edge = |piece: &Piece| if piece.paint.kind == Kind::Clear { 48.0 } else { 4.0 };
                let here = pieces.iter().zip(&seen).filter(|(piece, area)| touches(area, corner, edge(piece)));
                runs(models, here.map(|(piece, _)| piece), &mut data)
            };
            corners(size).map(one).collect()
        });
        let soft = data.len() as u32;
        let still = crate::view::moved([0.0; 3]);
        data.extend(shot.soft.iter().map(|soft| Look::new(&still, 1.0, &soft.paint)));
        Self {
            data,
            casters,
            board,
            open,
            soft,
        }
    }
}

/// Joins equal shapes, and leaves how they look at the end of `data`.
fn runs<'a>(models: [Option<&Model>; 2], pieces: impl Iterator<Item = &'a Piece>, data: &mut Vec<Look>) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    for piece in pieces {
        let Some(model) = models[piece.model] else { continue };
        let (at, clear) = (data.len() as u32, piece.paint.kind == Kind::Clear);
        data.push(Look::new(&piece.place, model.size(piece.part), &piece.paint));
        match runs.last_mut() {
            Some(run) if run.model == piece.model && model.shape_id(run.part) == model.shape_id(piece.part) && run.clear == clear => {
                run.looks.end = at + 1;
            }
            _ => runs.push(Run {
                model: piece.model,
                part: piece.part,
                looks: at..at + 1,
                clear,
            }),
        }
    }
    runs
}

/// Where each tile of the picture starts.
fn corners([width, height]: [u32; 2]) -> impl Iterator<Item = [u32; 2]> {
    let rows = (0..height).step_by(PIECE[1] as usize);
    rows.flat_map(move |y| (0..width).step_by(PIECE[0] as usize).map(move |x| [x, y]))
}

/// The smallest and the largest pixel of a piece. Everywhere, if it is not all in front of the camera.
fn bounds(models: [Option<&Model>; 2], piece: &Piece, screen: &Matrix, size: [u32; 2]) -> [[f32; 2]; 2] {
    let (mut low, mut high) = ([f32::MAX; 2], [f32::MIN; 2]);
    let Some(model) = models[piece.model] else {
        return [low, high];
    };
    let (ends, home, scale) = (model.corners(piece.part), model.place(piece.part), model.size(piece.part));
    let all = crate::view::mul(piece.place, *screen);
    for corner in 0..8 {
        let at = std::array::from_fn(|k| (ends[corner >> k & 1][k] - home[k]) / scale);
        let [x, y, _, w] = crate::view::transform(at, &all);
        if w < 0.1 {
            return [[f32::MIN; 2], [f32::MAX; 2]];
        }
        for (k, share) in [0.5 + x / w * 0.5, 0.5 - y / w * 0.5].into_iter().enumerate() {
            let pixel = share * size[k] as f32;
            (low[k], high[k]) = (low[k].min(pixel), high[k].max(pixel));
        }
    }
    [low, high]
}

fn touches([low, high]: &[[f32; 2]; 2], corner: [u32; 2], edge: f32) -> bool {
    (0..2).all(|k| high[k] + edge >= corner[k] as f32 && low[k] - edge <= (corner[k] + PIECE[k]) as f32)
}

/// Nothing that throws a shadow moved.
fn same_shadow(a: &Shot, b: &Shot) -> bool {
    let pieces = |(a, b): (&Piece, &Piece)| a.part == b.part && a.place == b.place;
    a.pieces.len() == b.pieces.len()
        && a.pieces.iter().zip(&b.pieces).all(pieces)
        && a.points.iter().map(|point| point.at).eq(b.points.iter().map(|point| point.at))
}

struct Shaders {
    part: ID3D11VertexShader,
    soft: ID3D11VertexShader,
    caster: ID3D11VertexShader,
    soft_caster: ID3D11VertexShader,
    ground: ID3D11VertexShader,
    whole: ID3D11VertexShader,
    paint: ID3D11PixelShader,
    paint_clear: ID3D11PixelShader,
    paint_ground: ID3D11PixelShader,
    paint_veil: ID3D11PixelShader,
}

/// A buffer that is written again for each picture, and how much fits in it.
type Changing = Option<(ID3D11Buffer, usize)>;
type Shadow = (ID3D11DepthStencilView, ID3D11ShaderResourceView);

pub struct Desk {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    shaders: Shaders,
    part_layout: ID3D11InputLayout,
    soft_layout: ID3D11InputLayout,
    solid: ID3D11RasterizerState,
    /// For what is not the first thing drawn in a place.
    over: ID3D11BlendState,
    free: ID3D11DepthStencilState,
    samplers: [Option<ID3D11SamplerState>; 3],
    frame: ID3D11Buffer,
    open_frame: ID3D11Buffer,
    tile: ID3D11Buffer,
    /// Positions, normals and triangles of each model.
    data: [Option<ID3D11Buffer>; 2],
    triangles: ID3D11Buffer,
    points: Changing,
    looks: Changing,
    shadow: Shadow,
    bumps: ID3D11ShaderResourceView,
    room: [ID3D11ShaderResourceView; 2],
    leds: Option<(Rc<Vec<Led>>, ID3D11ShaderResourceView)>,
    easel: Easel,
    target: Option<Target>,
    /// Only while a key is open: its shadow, and the picture without the clear pieces.
    open: Option<(Shadow, Target)>,
    drawn: Option<Rc<Shot>>,
}

/// A light as wide as these borders: left, right, bottom, top, near and far.
fn lamp(from: Vec3, to: Vec3, [l, r, b, t, n, f]: [f32; 6]) -> Matrix {
    let wide = [
        [2.0 / (r - l), 0.0, 0.0, 0.0],
        [0.0, 2.0 / (t - b), 0.0, 0.0],
        [0.0, 0.0, -1.0 / (f - n), 0.0],
        [-(r + l) / (r - l), -(t + b) / (t - b), -n / (f - n), 1.0],
    ];
    mul(look_at(from, sub(from, to)), wide)
}

/// A picture that never changes, with all its smaller sizes.
fn still(
    device: &ID3D11Device,
    side: [usize; 2],
    format: DXGI_FORMAT,
    texel: usize,
    levels: &[impl AsRef<[u8]>],
) -> Result<ID3D11ShaderResourceView> {
    let about = D3D11_TEXTURE2D_DESC {
        Width: side[0] as u32,
        Height: side[1] as u32,
        MipLevels: levels.len() as u32,
        ArraySize: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
        ..Default::default()
    };
    let data: Vec<_> = levels
        .iter()
        .enumerate()
        .map(|(level, data)| D3D11_SUBRESOURCE_DATA {
            pSysMem: data.as_ref().as_ptr().cast(),
            SysMemPitch: ((side[0] >> level) * texel) as u32,
            ..Default::default()
        })
        .collect();
    let map = made(|out| unsafe { device.CreateTexture2D(&about, Some(data.as_ptr()), out) })?;
    made(|out| unsafe { device.CreateShaderResourceView(&map, None, out) })
}

/// Heights that repeat without a seam: the fine grain of the plastic and the weave of the fabric.
fn bumps() -> Vec<Vec<u8>> {
    let mut seed = 0x9E37_79B9u32;
    let noise: Vec<f32> = (0..BUMPS * BUMPS)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as f32 / u32::MAX as f32
        })
        .collect();
    let at = |x: usize, y: usize| noise[y % BUMPS * BUMPS + x % BUMPS];
    let mut first = Vec::with_capacity(BUMPS * BUMPS * 2);
    for y in 0..BUMPS {
        for x in 0..BUMPS {
            let mut grain = 0.0;
            for (j, tall) in [0.25, 0.5, 0.25].into_iter().enumerate() {
                for (i, wide) in [0.25, 0.5, 0.25].into_iter().enumerate() {
                    grain += at(x + i + BUMPS - 1, y + j + BUMPS - 1) * tall * wide;
                }
            }
            let [u, v] = [x, y].map(|k| (k as f32 / 8.0 * std::f32::consts::PI).sin()); // 16 threads across
            let thread = if u * v > 0.0 { u.abs() } else { v.abs() };
            first.push((grain * 255.0) as u8);
            first.push(((0.35 + 0.65 * thread) * 235.0 + at(x, y) * 20.0).min(255.0) as u8);
        }
    }
    let mut levels = vec![first];
    let mut side = BUMPS;
    while side > 1 {
        let big = &levels[levels.len() - 1];
        let half = side / 2;
        let mix = |x: usize, y: usize, k: usize| {
            let one = |dx, dy| big[((y * 2 + dy) * side + x * 2 + dx) * 2 + k] as u32;
            ((one(0, 0) + one(1, 0) + one(0, 1) + one(1, 1) + 2) / 4) as u8
        };
        let small = (0..half * half * 2).map(|i| mix(i / 2 % half, i / 2 / half, i % 2)).collect();
        levels.push(small);
        side = half;
    }
    levels
}

/// Light to screen color.
fn encoded(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

/// The light of the LEDs over the keyboard: a soft circle for each one, added up.
fn spread(leds: &[Led]) -> Vec<u8> {
    let [wide, deep] = LED_AREA.map(|side| side * LED_SCALE);
    let mut light = vec![[0.0f32; 3]; wide * deep];
    let scale = LED_SCALE as f32;
    let far = 1.85 * scale;
    for led in leds {
        let color = led.color.map(encoded);
        let copies: &[(f32, f32)] = match led.long {
            true => &[(0.0, 1.0), (-1.9, 0.8), (1.9, 0.8), (-3.9, 0.55), (3.9, 0.55)],
            false => &[(0.0, 1.0)],
        };
        for (dx, power) in copies {
            let x = (led.at[0] + dx) * scale + wide as f32 / 2.0;
            let y = led.at[1] * scale + deep as f32 / 2.0;
            let span =
                |middle: f32, far: f32, end: usize| (middle - far).max(0.0) as usize..((middle + far).ceil().max(0.0) as usize).min(end);
            for row in span(y, far, deep) {
                let up = (row as f32 + 0.5 - y).powi(2);
                let columns = span(x, (far * far - up).max(0.0).sqrt(), wide);
                let first = columns.start as f32 + 0.5 - x;
                for (i, sums) in light[row * wide..][columns].iter_mut().enumerate() {
                    let away = ((first + i as f32).powi(2) + up).sqrt() / far;
                    // Bright in the middle, and then down to nothing.
                    let strength = (1.0 - 0.38 / 0.45 * away).min(0.62 / 0.55 * (1.0 - away)).max(0.0) * power;
                    for (sum, color) in sums.iter_mut().zip(color) {
                        *sum += color * strength;
                    }
                }
            }
        }
    }
    let mut bytes = vec![255; light.len() * 4];
    for (texel, sums) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(&light) {
        for (byte, sum) in texel.iter_mut().zip(sums) {
            *byte = (sum * 255.0 + 0.5) as u8; // stops at 255
        }
    }
    bytes
}

impl Desk {
    /// `triangles` are the ones of everything that bends.
    pub fn new(device: &ID3D11Device, context: &ID3D11DeviceContext, model: &Model, triangles: &[u16]) -> Result<Self> {
        let input = |name, index, format, slot, each| D3D11_INPUT_ELEMENT_DESC {
            SemanticName: name,
            SemanticIndex: index,
            Format: format,
            InputSlot: slot,
            AlignedByteOffset: D3D11_APPEND_ALIGNED_ELEMENT,
            InputSlotClass: if each {
                D3D11_INPUT_PER_INSTANCE_DATA
            } else {
                D3D11_INPUT_PER_VERTEX_DATA
            },
            InstanceDataStepRate: each as u32,
        };
        let (small, three, two) = (
            DXGI_FORMAT_R16G16B16A16_SNORM,
            DXGI_FORMAT_R32G32B32_FLOAT,
            DXGI_FORMAT_R32G32_FLOAT,
        );
        let look = |first: &[D3D11_INPUT_ELEMENT_DESC]| {
            let places = (0..4).map(|i| input(s!("PLACE"), i, three, 2, true));
            let looks = (0..4).map(|i| input(s!("LOOK"), i, DXGI_FORMAT_R32G32B32A32_FLOAT, 2, true));
            first.iter().copied().chain(places).chain(looks).collect::<Vec<_>>()
        };
        let part = look(&[input(s!("POSITION"), 0, small, 0, false), input(s!("NORMAL"), 0, small, 1, false)]);
        let soft = look(&[
            input(s!("POSITION"), 0, three, 0, false),
            input(s!("NORMAL"), 0, three, 0, false),
            input(s!("CLOTH"), 0, two, 0, false),
        ]);
        let mut over = D3D11_BLEND_DESC::default();
        over.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
            BlendEnable: true.into(),
            SrcBlend: D3D11_BLEND_ONE,
            DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
            BlendOp: D3D11_BLEND_OP_ADD,
            SrcBlendAlpha: D3D11_BLEND_ONE,
            DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA,
            BlendOpAlpha: D3D11_BLEND_OP_ADD,
            RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
        };
        let sampler = |address, filter| D3D11_SAMPLER_DESC {
            Filter: filter,
            AddressU: address,
            AddressV: address,
            AddressW: address,
            MaxAnisotropy: 8,
            ComparisonFunc: D3D11_COMPARISON_NEVER,
            MaxLOD: f32::MAX,
            ..Default::default()
        };
        let (lights, shares) = (include_bytes!("room.bin"), ROOM[0] * ROOM[1] * 2);
        let vertex = |code: &[u8]| made(|out| unsafe { device.CreateVertexShader(code, None, out) });
        let pixel = |code: &[u8]| made(|out| unsafe { device.CreatePixelShader(code, None, out) });
        let sample = |about: D3D11_SAMPLER_DESC| made(|out| unsafe { device.CreateSamplerState(&about, out) });
        unsafe {
            Ok(Self {
                shaders: Shaders {
                    part: vertex(shader!("desk_part.vs"))?,
                    soft: vertex(shader!("desk_soft.vs"))?,
                    caster: vertex(shader!("desk_caster.vs"))?,
                    soft_caster: vertex(shader!("desk_soft_caster.vs"))?,
                    ground: vertex(shader!("desk_ground.vs"))?,
                    whole: vertex(shader!("desk_whole.vs"))?,
                    paint: pixel(shader!("desk_part.ps"))?,
                    paint_clear: pixel(shader!("desk_clear.ps"))?,
                    paint_ground: pixel(shader!("desk_ground.ps"))?,
                    paint_veil: pixel(shader!("desk_veil.ps"))?,
                },
                part_layout: made(|out| device.CreateInputLayout(&part, shader!("desk_part.vs"), out))?,
                soft_layout: made(|out| device.CreateInputLayout(&soft, shader!("desk_soft.vs"), out))?,
                solid: made(|out| device.CreateRasterizerState(&SOLID, out))?,
                over: made(|out| device.CreateBlendState(&over, out))?,
                free: made(|out| device.CreateDepthStencilState(&D3D11_DEPTH_STENCIL_DESC::default(), out))?,
                samplers: [
                    Some(sample(COMPARE)?),
                    Some(sample(sampler(D3D11_TEXTURE_ADDRESS_CLAMP, D3D11_FILTER_MIN_MAG_MIP_LINEAR))?),
                    Some(sample(sampler(D3D11_TEXTURE_ADDRESS_WRAP, D3D11_FILTER_ANISOTROPIC))?),
                ],
                frame: constants::<Frame>(device)?,
                open_frame: constants::<Frame>(device)?,
                tile: constants::<Tile>(device)?,
                data: [Some(fixed(device, model.data)?), None],
                triangles: fixed(device, triangles)?,
                points: None,
                looks: None,
                shadow: shadow_map(device, SHADOW)?,
                bumps: still(device, [BUMPS; 2], DXGI_FORMAT_R8G8_UNORM, 2, &bumps())?,
                room: [
                    still(device, ROOM, DXGI_FORMAT_R16_FLOAT, 2, &[&lights[..shares]])?,
                    still(device, [16; 2], DXGI_FORMAT_R16G16_FLOAT, 4, &[&lights[shares..]])?,
                ],
                leds: None,
                easel: Easel::new(device, DXGI_FORMAT_D24_UNORM_S8_UINT)?,
                target: None,
                open: None,
                drawn: None,
                device: device.clone(),
                context: context.clone(),
            })
        }
    }

    pub fn sizes(&self) -> [usize; 2] {
        [&self.looks, &self.points].map(|one| one.as_ref().map_or(0, |one| one.1))
    } // TEMP

    /// The picture with this size, in pixels. Nothing is drawn if it would come out the same.
    pub fn picture(&mut self, models: [Option<&Model>; 2], shot: &Rc<Shot>, size: [u32; 2]) -> Result<&ID3D11ShaderResourceView> {
        if self.target.as_ref().is_none_or(|target| target.size != size) {
            (self.target, self.open) = (None, None); // gives the memory back before asking for more
            self.target = Some(Target::new(&self.device, size)?);
            self.drawn = None;
        }
        if self.drawn.as_ref().is_none_or(|drawn| !Rc::ptr_eq(drawn, shot)) {
            self.prepare(models, shot, size)?;
            let looks = Looks::new(models, shot, size);
            self.looks = changing(&self.device, &self.context, self.looks.take(), &looks.data)?;
            self.points = changing(&self.device, &self.context, self.points.take(), &shot.points)?;
            self.draw(models, shot, &looks, size);
            self.drawn = Some(shot.clone());
        }
        Ok(&self.target.as_ref().expect("made above").picture)
    }

    /// Makes what this picture needs and was not needed before, and gives back what it does not.
    fn prepare(&mut self, models: [Option<&Model>; 2], shot: &Shot, size: [u32; 2]) -> Result<()> {
        if self.leds.as_ref().is_none_or(|(known, _)| *known != shot.leds) {
            let side = LED_AREA.map(|side| side * LED_SCALE);
            let light = spread(&shot.leds);
            let view = match self.leds.take() {
                Some((_, view)) => unsafe {
                    let map = view.GetResource()?;
                    self.context
                        .UpdateSubresource(&map, 0, None, light.as_ptr().cast(), side[0] as u32 * 4, 0);
                    view
                },
                None => still(&self.device, side, DXGI_FORMAT_R8G8B8A8_UNORM_SRGB, 4, &[light])?,
            };
            self.leds = Some((shot.leds.clone(), view));
        }
        if shot.open.is_none() {
            (self.open, self.data[1]) = (None, None);
            return Ok(());
        }
        if let (None, Some(model)) = (&self.data[1], models[1]) {
            self.data[1] = Some(fixed(&self.device, model.data)?);
        }
        if self.open.is_none() {
            self.open = Some((shadow_map(&self.device, OPEN_SHADOW)?, Target::new(&self.device, size)?));
        }
        Ok(())
    }

    fn draw(&self, models: [Option<&Model>; 2], shot: &Shot, looks: &Looks, size: [u32; 2]) {
        let (context, shaders) = (&self.context, &self.shaders);
        let target = self.target.as_ref().expect("made before");
        let camera = &shot.camera;
        let none = ([0.0; 3], 0.0);
        let sun = Frame {
            screen: camera.screen,
            lamp: lamp(SUN, [0.0; 3], [-32.0, 20.0, -19.0, 17.0, 5.0, 80.0]),
            board: shot.board,
            eye: (camera.eye, 0.5),
            key_at: (unit(SUN), shot.reach),
            key_light: ([1.9; 3], shot.cap_light),
            rim_at: (unit(RIM), shot.power),
            rim_light: (BLUISH.map(|c| c * 1.25), shot.contact[0]),
            fill_at: (unit(camera.eye), shot.contact[1]),
            fill_light: ([0.55; 3], shot.contact[2]),
            spot_at: none,
            spot_way: none,
            spot_light: none,
        };
        unsafe {
            context.ClearState();
            self.write(&self.frame, &sun);
            context.RSSetState(&self.solid);
            context.PSSetSamplers(0, Some(&self.samplers));

            if self.drawn.as_ref().is_none_or(|drawn| !same_shadow(drawn, shot)) {
                self.cast(&self.frame, &self.shadow.0, SHADOW);
                self.shapes(models, &looks.casters[0], |_| true);
                self.bends(shot, looks, &shaders.soft_caster, |soft| soft.paint.casts);
            }
            if let (Some(open), Some((shadow, _))) = (&shot.open, &self.open) {
                let from = |at: Vec3| -> Vec3 { std::array::from_fn(|k| (0..3).map(|axis| camera.axes[axis][k] * at[axis]).sum::<f32>()) };
                let (key, rim) = (from(KEY_SUN), from(KEY_RIM));
                let above = std::array::from_fn(|k| open.middle[k] + key[k]);
                let spot = open.spot.unwrap_or(Spot {
                    at: [0.0; 3],
                    way: [0.0, 1.0, 0.0],
                    light: [0.0; 3],
                });
                let frame = Frame {
                    lamp: lamp(above, open.middle, [-8.0, 8.0, -8.0, 8.0, 1.0, 40.0]),
                    eye: (camera.eye, 0.55),
                    key_at: (unit(key), 0.0),
                    key_light: ([2.6; 3], 0.0),
                    rim_at: (unit(rim), 0.0),
                    rim_light: (BLUISH.map(|c| c * 1.6), 0.0),
                    fill_light: none,
                    spot_at: (spot.at, open.veil),
                    spot_way: (spot.way, 0.0),
                    spot_light: (spot.light, 0.0),
                    ..sun
                };
                self.write(&self.open_frame, &frame);
                self.cast(&self.open_frame, &shadow.0, OPEN_SHADOW);
                self.shapes(models, &looks.casters[1], |_| true);
            }

            // What is seen through the clear pieces: the others, over light grey.
            if let Some((shadow, behind)) = &self.open {
                let needed = |tile: usize| looks.open[tile].iter().any(|run| run.clear);
                self.tiles(size, behind, needed, |tile| {
                    context.ClearRenderTargetView(&self.easel.paint, &[BEHIND; 4]);
                    self.scene(&self.open_frame, &shadow.1);
                    self.pile(models, &looks.open[tile]);
                });
            }
            self.tiles(
                size,
                target,
                |_| true,
                |tile| {
                    self.scene(&self.frame, &self.shadow.1);
                    context.VSSetShader(&shaders.part, None);
                    context.PSSetShader(&shaders.paint, None);
                    self.shapes(models, &looks.board[tile], |_| true);
                    self.bends(shot, looks, &shaders.soft, |soft| soft.paint.kind != Kind::Cord);
                    context.OMSetBlendState(&self.over, None, u32::MAX);
                    self.corners(&shaders.ground, &shaders.paint_ground, 4);
                    context.PSSetShader(&shaders.paint, None);
                    self.bends(shot, looks, &shaders.soft, |soft| soft.paint.kind == Kind::Cord);
                    if let Some((shadow, behind)) = &self.open {
                        self.scene(&self.open_frame, &shadow.1);
                        context.OMSetDepthStencilState(&self.free, 0);
                        self.corners(&shaders.whole, &shaders.paint_veil, 3);
                        self.pile(models, &looks.open[tile]);
                        context.PSSetShaderResources(3, Some(&[Some(behind.picture.clone())]));
                        context.PSSetShader(&shaders.paint_clear, None);
                        self.shapes(models, &looks.open[tile], |run| run.clear);
                    }
                },
            );
            context.ClearState();
        }
    }

    /// The solid pieces of the open key, in front of everything.
    unsafe fn pile(&self, models: [Option<&Model>; 2], runs: &[Run]) {
        unsafe {
            self.context.OMSetBlendState(None, None, u32::MAX);
            self.context.OMSetDepthStencilState(None, 0);
            self.context.ClearDepthStencilView(&self.easel.depth, D3D11_CLEAR_DEPTH.0, 1.0, 0);
            self.context.VSSetShader(&self.shaders.part, None);
            self.context.PSSetShader(&self.shaders.paint, None);
        }
        self.shapes(models, runs, |run| !run.clear);
    }

    /// The next shapes go to a shadow map.
    unsafe fn cast(&self, frame: &ID3D11Buffer, map: &ID3D11DepthStencilView, side: u32) {
        let context = &self.context;
        unsafe {
            context.VSSetConstantBuffers(0, Some(&[Some(frame.clone())]));
            context.ClearDepthStencilView(map, D3D11_CLEAR_DEPTH.0, 1.0, 0);
            context.OMSetRenderTargets(None, map);
            context.RSSetViewports(Some(&[area([side; 2], [0; 2])]));
            context.VSSetShader(&self.shaders.caster, None);
            context.PSSetShader(None, None);
        }
    }

    /// The lights and the shadow of what comes next.
    unsafe fn scene(&self, frame: &ID3D11Buffer, shadow: &ID3D11ShaderResourceView) {
        let (_, leds) = self.leds.as_ref().expect("made before");
        let buffers = [Some(frame.clone()), Some(self.tile.clone())];
        unsafe {
            self.context.VSSetConstantBuffers(0, Some(&buffers));
            self.context.PSSetConstantBuffers(0, Some(&buffers));
            let seen = [Some(shadow.clone()), Some(leds.clone()), Some(self.bumps.clone())];
            self.context.PSSetShaderResources(0, Some(&seen));
            self.context
                .PSSetShaderResources(4, Some(&self.room.each_ref().map(|one| Some(one.clone()))));
        }
    }

    /// Paints the picture piece by piece, leaving as they are the ones nobody needs.
    unsafe fn tiles(&self, size: [u32; 2], target: &Target, needed: impl Fn(usize) -> bool, paint: impl Fn(usize)) {
        let (context, easel) = (&self.context, &self.easel);
        let [width, height] = size;
        for (index, [x, y]) in corners(size).enumerate().filter(|(index, _)| needed(*index)) {
            let tile = Tile {
                size: size.map(|side| side as f32),
                corner: [x as f32, y as f32],
            };
            unsafe {
                self.write(&self.tile, &tile);
                context.OMSetRenderTargets(Some(&[Some(easel.paint.clone())]), &easel.depth);
                context.OMSetBlendState(None, None, u32::MAX);
                context.OMSetDepthStencilState(None, 0);
                context.ClearRenderTargetView(&easel.paint, &[0.0; 4]);
                context.ClearDepthStencilView(&easel.depth, D3D11_CLEAR_DEPTH.0, 1.0, 0);
                context.RSSetViewports(Some(&[area(size, [x, y])]));
                paint(index);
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
    }

    /// Something whose corners the shader knows.
    unsafe fn corners(&self, vertex: &ID3D11VertexShader, pixel: &ID3D11PixelShader, count: u32) {
        let context = &self.context;
        unsafe {
            context.IASetInputLayout(None);
            context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            context.VSSetShader(vertex, None);
            context.PSSetShader(pixel, None);
            context.Draw(count, 0);
        }
    }

    fn write<T>(&self, buffer: &ID3D11Buffer, data: &T) {
        unsafe { self.context.UpdateSubresource(buffer, 0, None, (&raw const *data).cast(), 0, 0) };
    }

    fn shapes(&self, models: [Option<&Model>; 2], runs: &[Run], wanted: impl Fn(&Run) -> bool) {
        let context = &self.context;
        let looks = self.looks.as_ref().map(|(buffer, _)| buffer.clone());
        let mut bound = None;
        unsafe {
            context.IASetInputLayout(&self.part_layout);
            context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            for run in runs.iter().filter(|run| wanted(run)) {
                let (Some(model), Some(data)) = (models[run.model], &self.data[run.model]) else {
                    continue;
                };
                if bound != Some(run.model) {
                    context.IASetIndexBuffer(data, DXGI_FORMAT_R16_UINT, 0);
                    bound = Some(run.model);
                }
                let part = &model.parts[run.part];
                let buffers = [Some(data.clone()), Some(data.clone()), looks.clone()];
                let starts = [part.positions as u32, part.normals as u32, 0];
                let strides = [8, 8, size_of::<Look>() as u32];
                context.IASetVertexBuffers(0, 3, Some(buffers.as_ptr()), Some(strides.as_ptr()), Some(starts.as_ptr()));
                let count = run.looks.end - run.looks.start;
                context.DrawIndexedInstanced(part.count as u32, count, part.indices as u32 / 2, 0, run.looks.start);
            }
        }
    }

    /// The strap and the cable.
    fn bends(&self, shot: &Shot, looks: &Looks, shader: &ID3D11VertexShader, wanted: impl Fn(&Soft) -> bool) {
        let context = &self.context;
        let buffer = |one: &Changing| one.as_ref().map(|(buffer, _)| buffer.clone());
        let buffers = [buffer(&self.points), None, buffer(&self.looks)];
        let strides = [size_of::<Point>() as u32, 0, size_of::<Look>() as u32];
        unsafe {
            context.IASetInputLayout(&self.soft_layout);
            context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            context.IASetIndexBuffer(&self.triangles, DXGI_FORMAT_R16_UINT, 0);
            context.IASetVertexBuffers(0, 3, Some(buffers.as_ptr()), Some(strides.as_ptr()), Some([0; 3].as_ptr()));
            context.VSSetShader(shader, None);
            for (index, soft) in shot.soft.iter().enumerate().filter(|(_, soft)| wanted(soft)) {
                let count = soft.triangles.end - soft.triangles.start;
                context.DrawIndexedInstanced(count, 1, soft.triangles.start, 0, looks.soft + index as u32);
            }
        }
    }
}

/// Writes over the old buffer, or makes a bigger one.
fn changing<T>(device: &ID3D11Device, context: &ID3D11DeviceContext, old: Changing, data: &[T]) -> Result<Changing> {
    let size = size_of_val(data);
    if size == 0 {
        return Ok(old);
    }
    let (buffer, room) = match old {
        Some(one) if one.1 >= size => one,
        _ => {
            let about = D3D11_BUFFER_DESC {
                ByteWidth: size as u32,
                BindFlags: D3D11_BIND_VERTEX_BUFFER.0 as u32,
                ..Default::default()
            };
            (made(|out| unsafe { device.CreateBuffer(&about, None, out) })?, size)
        }
    };
    let whole = D3D11_BOX {
        right: size as u32,
        bottom: 1,
        back: 1,
        ..Default::default()
    };
    unsafe { context.UpdateSubresource(&buffer, 0, Some(&whole), data.as_ptr().cast(), 0, 0) };
    Ok(Some((buffer, room)))
}
