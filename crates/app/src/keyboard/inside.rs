//! One key taken apart: it leaves the keyboard, comes to the front and opens in layers.
use umbra_gfx::desk::{Kind, Open, Paint, Piece, Spot};
use umbra_gfx::view::{Matrix, mul, transform};
use umbra_gfx::{Camera, Model};

use super::board::{Cap, Finish, painted, small, stand};
use super::physics::{At, Frame, STEP, Spring, add, cross, dot, unit};

/// From the keycap down: piece, name, the space after it, and if the name goes above the pile.
const LAYERS: [(&str, &str, f64, bool); 12] = [
    ("cap", "Tecla", 0.5, true),
    ("lid", "Tampa do switch", 0.45, false),
    ("stem", "Haste", 0.35, true),
    ("magnet", "Ímã", 0.35, false),
    ("spring", "Mola", 0.35, true),
    ("base", "Base do switch", 0.9, false),
    ("plate", "Chapa", 1.1, true),
    ("plate_foam", "Espuma da chapa", 1.5, false),
    ("pcb", "Placa", 0.7, true),
    ("led", "LED", 0.0, false),
    ("sensor", "Sensor magnético", 1.1, true),
    ("foam", "Espuma do fundo", 0.0, true),
];
const CAP: usize = 0;
const COIL: usize = 4;
const BOARD: usize = 8;
const LED: usize = 9;
const SENSOR: usize = 10;
const FOAM: usize = 11;
/// Where the spring stands inside the base, and its length with the switch closed.
const SEAT: f64 = -1.0;
const FITTED: f64 = 0.92;
/// Where the pile points on the screen: the keycap is up, to the left and closer.
const AXIS: At = [-0.74, 0.2, 0.64];
const HOUSING: [f32; 3] = [0.896, 0.546, 0.479];

/// A rotation (quaternion).
type Turn = [f64; 4];

fn around(axis: At, angle: f64) -> Turn {
    let (sin, cos) = (angle / 2.0).sin_cos();
    [axis[0] * sin, axis[1] * sin, axis[2] * sin, cos]
}

/// `b` and then `a`.
fn both(a: Turn, b: Turn) -> Turn {
    let (v, w) = ([a[0], a[1], a[2]], [b[0], b[1], b[2]]);
    let c = add(add(cross(v, w), w, a[3]), v, b[3]);
    [c[0], c[1], c[2], a[3] * b[3] - dot(v, w)]
}

fn turned(q: Turn, v: At) -> At {
    let axis = [q[0], q[1], q[2]];
    let side = cross(axis, v).map(|x| x * 2.0);
    add(add(v, side, q[3]), cross(axis, side), 1.0)
}

/// The rotation that takes the axes of the world to these.
fn to_axes([x, y, z]: [At; 3]) -> Turn {
    let trace = x[0] + y[1] + z[2];
    let q = if trace > 0.0 {
        [y[2] - z[1], z[0] - x[2], x[1] - y[0], trace + 1.0]
    } else if x[0] > y[1] && x[0] > z[2] {
        [1.0 + x[0] - y[1] - z[2], y[0] + x[1], z[0] + x[2], y[2] - z[1]]
    } else if y[1] > z[2] {
        [y[0] + x[1], 1.0 + y[1] - x[0] - z[2], z[1] + y[2], z[0] - x[2]]
    } else {
        [z[0] + x[2], z[1] + y[2], 1.0 + z[2] - x[0] - y[1], x[1] - y[0]]
    };
    let size = q.iter().map(|x| x * x).sum::<f64>().sqrt();
    q.map(|x| x / size)
}

/// Part of the way from one rotation to another.
fn between(a: Turn, b: Turn, amount: f64) -> Turn {
    let near: f64 = (0..4).map(|k| a[k] * b[k]).sum();
    let (b, near) = if near < 0.0 { (b.map(|x| -x), -near) } else { (b, near) };
    let angle = near.min(1.0).acos();
    let (one, other) = if angle < 1e-4 {
        (1.0 - amount, amount)
    } else {
        (((1.0 - amount) * angle).sin() / angle.sin(), (amount * angle).sin() / angle.sin())
    };
    let q: Turn = std::array::from_fn(|k| a[k] * one + b[k] * other);
    let size = q.iter().map(|x| x * x).sum::<f64>().sqrt();
    q.map(|x| x / size)
}

fn ease(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

struct Layer {
    /// 0 is the keyboard, where the keycap comes from, and 1 is what is inside a key.
    model: usize,
    parts: Vec<usize>,
    low: At,
    high: At,
    /// Its height when closed, and how far it goes.
    rest: f64,
    apart: f64,
}

impl Layer {
    fn corners(&self) -> impl Iterator<Item = At> {
        (0..8).map(|c| std::array::from_fn(|k| if c >> k & 1 == 1 { self.high[k] } else { self.low[k] }))
    }

    fn tall(&self) -> f64 {
        self.high[1] - self.low[1]
    }
}

/// The name of a layer and the line to it, from 0 to 1 in the picture.
pub struct Name {
    pub text: &'static str,
    pub above: bool,
    pub x: f32,
    pub top: f32,
    pub low: f32,
    /// Small pieces are named from outside the board: where its edges are.
    pub board: Option<[f32; 2]>,
    /// Further from the pile than the others.
    pub row: f32,
}

pub struct Inside {
    /// The one that is open, and where it was.
    pub key: usize,
    home: At,
    layers: Vec<Layer>,
    opening: bool,
    /// How far apart the person wants the pieces.
    pub wanted: f64,
    clock: f64,
    distance: Option<f64>,
    fly: Spring,
    spread: Spring,
    coil: Spring,
    turn: (Spring, f64),
    tip: (Spring, f64),
}

impl Inside {
    /// `inner` is what is inside a key and `cap` comes from the keyboard.
    pub fn new(cap: &Cap, keyboard: &Model, inner: &Model) -> Self {
        let home = cap.home;
        let mut layers: Vec<Layer> = LAYERS
            .iter()
            .enumerate()
            .map(|(i, (name, ..))| {
                let parts: Vec<_> = if i == CAP {
                    cap.parts().collect()
                } else {
                    // A piece of many materials comes in many parts.
                    let more = format!("{name}#");
                    inner.part(name).into_iter().chain(inner.parts(&more)).collect()
                };
                let (model, from) = if i == CAP { (keyboard, home) } else { (inner, [0.0; 3]) };
                let (mut low, mut high) = ([f64::MAX; 3], [f64::MIN; 3]);
                for part in &parts {
                    let [a, b] = model.corners(*part);
                    for k in 0..3 {
                        low[k] = low[k].min(a[k] as f64 - from[k]);
                        high[k] = high[k].max(b[k] as f64 - from[k]);
                    }
                }
                Layer {
                    model: (i != CAP) as usize,
                    parts,
                    low,
                    high,
                    rest: if i == COIL { SEAT } else { 0.0 },
                    apart: 0.0,
                }
            })
            .collect();
        let mut y = 0.0;
        for i in 0..layers.len() {
            let above = i.checked_sub(1).map_or((0.0, 0.0), |up| (layers[up].apart, layers[up].low[1]));
            let layer = &mut layers[i];
            layer.apart = if i == SENSOR { above.0 } else { y - layer.high[1] - layer.rest };
            let bottom = layer.low[1] + layer.rest + layer.apart;
            y = match i {
                SENSOR => bottom.min(above.1 + above.0),
                LED => y,
                _ => bottom,
            } - LAYERS[i].2;
            if i == CAP {
                y -= (layer.high[0] - 1.0).max(0.0) * 0.5; // a wide keycap would hide the next pieces
            }
        }
        for layer in &mut layers {
            layer.apart -= y / 2.0; // it turns around its middle
        }
        Self {
            key: cap.index,
            home,
            layers,
            opening: true,
            wanted: 1.0,
            clock: 0.0,
            distance: None,
            fly: Spring::default(),
            spread: Spring::default(),
            coil: Spring { at: FITTED, speed: 0.0 },
            turn: Default::default(),
            tip: Default::default(),
        }
    }

    pub fn opening(&self) -> bool {
        self.opening
    }

    pub fn close(&mut self) {
        self.opening = false;
    }

    pub fn spread(&mut self, wanted: f64) {
        self.wanted = wanted;
        self.clock = self.clock.max(3.0);
    }

    pub fn drag(&mut self, x: f64, y: f64) {
        self.turn.1 += x * 0.009;
        self.tip.1 = (self.tip.1 + y * 0.007).clamp(-1.5, 1.5);
        self.clock = 0.0;
    }

    /// The picture has another shape.
    pub fn resize(&mut self) {
        self.distance = None;
    }

    /// The key is back in its place.
    pub fn closed(&self) -> bool {
        !self.opening && self.fly.at < 0.004
    }

    /// One small step. Says if something still moves.
    pub fn step(&mut self) -> bool {
        self.clock += STEP;
        let out = self.opening || self.spread.at > 0.12;
        self.fly.follow(out as u8 as f64, 5.2, 1.0);
        let apart = if self.opening && self.fly.at > 0.45 { self.wanted } else { 0.0 };
        self.spread.follow(apart, if self.opening { 3.6 } else { 6.0 }, 1.0);
        let sway = if self.opening && self.clock < 40.0 {
            (self.clock / 3.0).min(1.0)
        } else {
            0.0
        };
        let (turn, tip) = (&mut self.turn, &mut self.tip);
        turn.0.follow(turn.1 + sway * (self.clock * 0.55).sin() * 0.22, 9.0, 0.9);
        tip.0.follow(tip.1 + sway * (self.clock * 0.4).sin() * 0.05, 9.0, 0.9);
        let free = self.layers[COIL].tall();
        self.coil.follow(FITTED + (free - FITTED) * self.gone(COIL), 26.0, 0.09); // a real spring: it rings
        self.coil.at = self.coil.at.clamp(FITTED * 0.8, free * 1.2);
        let all = [self.fly, self.spread, self.coil, self.turn.0, self.tip.0];
        sway > 0.0 || all.iter().any(|one| one.speed.abs() > 2e-3) || (self.fly.at - self.opening as u8 as f64).abs() > 2e-3
    }

    /// How far a layer is on its way. The keycap leaves first.
    fn gone(&self, layer: usize) -> f64 {
        let late = 0.6;
        ease(self.spread.at * (1.0 + late) - late * layer as f64 / (LAYERS.len() - 1) as f64)
    }

    /// How the pile is turned, seen from the camera.
    fn attitude(&self) -> Turn {
        let axis = unit(AXIS);
        let front = unit(add([0.0, -1.0, 0.0], axis, axis[1])); // the legend as upright as it can be
        let front = to_axes([cross(axis, front), axis, front]);
        let tip = around([1.0, 0.0, 0.0], self.tip.0.at);
        both(both(tip, front), around([0.0, 1.0, 0.0], self.turn.0.at))
    }

    /// How far from the camera the open pile fills the picture, with its names.
    fn fit(&self, tall: f64, aspect: f64, from: f64) -> f64 {
        let all = self.attitude();
        let places = self.layers.iter().flat_map(|layer| {
            let up = [0.0, layer.rest + layer.apart, 0.0];
            layer.corners().map(move |corner| turned(all, add(corner, up, 1.0)))
        });
        let places: Vec<_> = places.collect();
        let mut distance = from;
        for _ in 0..8 {
            let (mut wide, mut high): (f64, f64) = (0.0, 0.0);
            for [x, y, z] in &places {
                let deep = (distance - z).max(1.0) * tall;
                wide = wide.max(x.abs() / deep / aspect);
                high = high.max(y.abs() / deep);
            }
            distance = (distance * (1.0 + ((wide / 0.94).max(high / 0.8) - 1.0) * 0.8)).clamp(9.0, 40.0);
        }
        distance
    }

    /// Where everything is now. `zoom` is the one of the camera, and `light` is the one under the key.
    pub fn open(
        &mut self,
        (keyboard, inner): (&Model, &Model),
        board: &Frame,
        camera: &Camera,
        (zoom, aspect): (f32, f32),
        light: [f32; 3],
        finish: Finish,
    ) -> (Open, Vec<Name>) {
        let far = self.fit(Camera::tall(zoom) as f64, aspect as f64, self.distance.unwrap_or(16.0));
        let distance = self.distance.map_or(far, |now| now + (far - now) * 0.12); // follows it as it turns
        self.distance = Some(distance);

        let big = |v: [f32; 3]| v.map(f64::from);
        let eye = camera.axes.map(big);
        let t = ease(self.fly.at);
        let (from, to) = (board.point(self.home), add(big(camera.eye), eye[2], -distance));
        let mut middle: At = std::array::from_fn(|k| from[k] + (to[k] - from[k]) * t);
        middle[1] += (std::f64::consts::PI * t).sin() * 1.2; // straight up out of its place first
        let turn = between(to_axes(board.axes), both(to_axes(eye), self.attitude()), t);
        let pile = Frame {
            axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|axis| turned(turn, axis)),
            at: middle,
        };

        let lit = light.iter().sum::<f32>() > 0.0;
        let (mut pieces, mut boxes, mut spot) = (Vec::new(), Vec::new(), None);
        for (i, layer) in self.layers.iter().enumerate() {
            let gone = self.gone(i);
            let (mut up, mut stretch) = (layer.rest + layer.apart * gone, 1.0);
            if i == COIL {
                stretch = self.coil.at / layer.tall();
                up += gone * (layer.tall() - self.coil.at) / 2.0; // rings around its middle
            }
            let from = if i == CAP { self.home } else { [0.0; 3] };
            let place = placed(&pile, stretch, [-from[0], up - from[1] * stretch, -from[2]]);
            let model = if i == CAP { keyboard } else { inner };
            for part in &layer.parts {
                let paint = match model.material(*part).0 {
                    "housing" => Paint {
                        kind: Kind::Clear,
                        color: HOUSING,
                        roughness: 0.36,
                        ..plain(model, *part)
                    },
                    "lens" if lit => Paint {
                        glow: light.map(|c| c * 3.0),
                        ..plain(model, *part)
                    },
                    "legend" => Paint {
                        glow: light.map(|c| c * finish.letters()),
                        ..painted(model, *part, finish, Some(self.key))
                    },
                    "cap" | "print" => painted(model, *part, finish, Some(self.key)),
                    _ => plain(model, *part),
                };
                pieces.push(Piece {
                    model: layer.model,
                    part: *part,
                    place: mul(stand(model, *part), place),
                    paint,
                });
            }
            if i == LED && lit {
                let at = |[x, y, z]: [f32; 3]| -> [f32; 3] {
                    let [x, y, z, _] = transform([x, y, z], &place);
                    [x, y, z]
                };
                let (at, to) = (at([0.0, -1.16, 0.508]), at([0.0, 0.0, 0.4]));
                spot = Some(Spot {
                    at,
                    way: umbra_gfx::view::unit(umbra_gfx::view::sub(to, at)),
                    light: light.map(|c| c * 5.0),
                });
            }
            let corners: Vec<_> = layer
                .corners()
                .map(|corner| {
                    let [x, y, z, _] = transform(small(add(corner, from, 1.0)), &place);
                    camera.project([x, y, z])
                })
                .collect();
            let x = corners.iter().map(|[x, _]| x / 8.0).sum::<f32>();
            let top = corners.iter().map(|[_, y]| *y).fold(f32::MAX, f32::min);
            let low = corners.iter().map(|[_, y]| *y).fold(f32::MIN, f32::max);
            boxes.push((x, top, low));
        }
        let names = boxes.iter().enumerate().map(|(i, (x, top, low))| Name {
            text: LAYERS[i].1,
            above: LAYERS[i].3,
            x: x + if i == FOAM { (low - top) * 0.3 / aspect } else { 0.0 }, // clear of the line of the sensor
            top: *top,
            low: *low,
            board: [LED, SENSOR].contains(&i).then(|| [boxes[BOARD].1, boxes[BOARD].2]),
            row: (i == SENSOR) as u8 as f32,
        });
        let open = Open {
            veil: t as f32,
            middle: small(middle),
            pieces,
            spot,
        };
        (open, names.collect())
    }

    /// How far it is from its place in the keyboard, from 0 to 1.
    pub fn out(&self) -> f32 {
        ease(self.fly.at) as f32
    }

    /// How much the names show.
    pub fn named(&self) -> f32 {
        if self.opening {
            ((self.spread.at - 0.55) / 0.35).clamp(0.0, 1.0) as f32
        } else {
            0.0
        }
    }
}

/// Out of the keyboard, without the light from under the keys.
fn plain(model: &Model, part: usize) -> Paint {
    Paint {
        kind: Kind::Plain,
        spill: [0.0; 3],
        shade: 1.0,
        relief: 0.0,
        casts: true,
        ..painted(model, part, Finish::default(), None)
    }
}

/// Takes a piece to its place in the pile, stretched up and moved first.
fn placed(pile: &Frame, stretch: f64, by: At) -> Matrix {
    let [x, y, z] = pile.axes.map(small);
    let y = y.map(|k| k * stretch as f32);
    let at = small(pile.point(by));
    let row = |[x, y, z]: [f32; 3], w| [x, y, z, w];
    [row(x, 0.0), row(y, 0.0), row(z, 0.0), row(at, 1.0)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotations_go_to_the_axes_and_between_them() {
        let near = |a: At, b: At| assert!((0..3).all(|k| (a[k] - b[k]).abs() < 1e-9), "{a:?} {b:?}");
        let axes = [[0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]];
        let quarter = to_axes(axes);
        near(turned(quarter, [1.0, 0.0, 0.0]), axes[0]);
        near(turned(quarter, [0.0, 0.0, 1.0]), axes[2]);
        let half = between([0.0, 0.0, 0.0, 1.0], quarter, 0.5);
        near(turned(both(half, half), [1.0, 2.0, 3.0]), turned(quarter, [1.0, 2.0, 3.0]));
        for axis in [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] {
            let over = around(axis, 3.0);
            let found = to_axes([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|one| turned(over, one)));
            near(turned(found, [1.0, 2.0, 3.0]), turned(over, [1.0, 2.0, 3.0]));
        }
    }
}
