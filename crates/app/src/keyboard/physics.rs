//! How the keys, the fabric strap and the cable move. In centimeters and seconds.
//! The strap and the cable are points held by distances (XPBD with small steps).
use std::f64::consts::PI;

pub type At = [f64; 3];

const GRAVITY: f64 = 981.0;
pub const STEP: f64 = 1.0 / 720.0;

pub fn dot(a: At, b: At) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: At, b: At) -> At {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

pub fn sub(a: At, b: At) -> At {
    std::array::from_fn(|k| a[k] - b[k])
}

/// `a` and some of `b`.
pub fn add(a: At, b: At, amount: f64) -> At {
    std::array::from_fn(|k| a[k] + b[k] * amount)
}

pub fn size(a: At) -> f64 {
    dot(a, a).sqrt()
}

pub fn unit(a: At) -> At {
    let size = size(a).max(1e-9);
    a.map(|x| x / size)
}

/// The place of the keyboard in the world: where its axes point and where its origin is.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub axes: [At; 3],
    pub at: At,
}

impl Frame {
    pub fn way(&self, [x, y, z]: At) -> At {
        let [a, b, c] = self.axes;
        std::array::from_fn(|k| a[k] * x + b[k] * y + c[k] * z)
    }

    pub fn point(&self, at: At) -> At {
        add(self.at, self.way(at), 1.0)
    }

    pub fn local(&self, at: At) -> At {
        let from = sub(at, self.at);
        self.axes.map(|axis| dot(axis, from))
    }
}

/// Something that comes back to where it should be.
#[derive(Clone, Copy, Debug, Default)]
pub struct Spring {
    pub at: f64,
    pub speed: f64,
}

impl Spring {
    pub fn follow(&mut self, to: f64, quickness: f64, damping: f64) {
        self.speed += (quickness * quickness * (to - self.at) - 2.0 * damping * quickness * self.speed) * STEP;
        self.at += self.speed * STEP;
    }
}

struct Link {
    ends: [usize; 2],
    length: f64,
    softness: f64,
}

/// Points joined by distances.
pub struct Soft {
    pub at: Vec<At>,
    before: Vec<At>,
    speed: Vec<At>,
    /// How easy each one is to move. 0 is moved only by hand.
    ease: Vec<f64>,
    links: Vec<Link>,
}

impl Soft {
    fn new(count: usize) -> Self {
        Self {
            at: vec![[0.0; 3]; count],
            before: vec![[0.0; 3]; count],
            speed: vec![[0.0; 3]; count],
            ease: vec![1.0; count],
            links: Vec::new(),
        }
    }

    fn link(&mut self, a: usize, b: usize, softness: f64, length: f64) {
        self.links.push(Link {
            ends: [a, b],
            length,
            softness: softness / (STEP * STEP),
        });
    }

    fn fall(&mut self) {
        self.before.copy_from_slice(&self.at);
        for (at, (speed, ease)) in self.at.iter_mut().zip(self.speed.iter_mut().zip(&self.ease)) {
            if *ease > 0.0 {
                speed[1] -= GRAVITY * STEP;
                *at = add(*at, *speed, STEP);
            }
        }
    }

    fn solve(&mut self) {
        for link in &self.links {
            let [a, b] = link.ends;
            let (one, other) = (self.ease[a], self.ease[b]);
            if one + other == 0.0 {
                continue;
            }
            let way = sub(self.at[a], self.at[b]);
            let now = size(way).max(1e-9);
            let amount = (link.length - now) / (now * (one + other + link.softness));
            self.at[a] = add(self.at[a], way, amount * one);
            self.at[b] = add(self.at[b], way, -amount * other);
        }
    }

    /// Nothing goes through the desk, and touching it takes away most of the sliding.
    fn rest(&mut self, height: f64, grip: f64) {
        for (at, before) in self.at.iter_mut().zip(&self.before) {
            if at[1] < height {
                at[1] = height;
                at[0] += (before[0] - at[0]) * grip;
                at[2] += (before[2] - at[2]) * grip;
            }
        }
    }

    /// Finds the speeds from the places, with some air. Gives the fastest one.
    fn settle(&mut self, drag: f64) -> f64 {
        let keep = (-drag * STEP).exp() / STEP;
        let mut top: f64 = 0.0;
        for ((at, before), speed) in self.at.iter().zip(&self.before).zip(&mut self.speed) {
            *speed = sub(*at, *before).map(|x| x * keep);
            top = top.max(dot(*speed, *speed));
        }
        top.sqrt()
    }
}

/// The rows of points along the strap.
pub const ROWS: usize = 45;
pub const WIDTH: f64 = 2.48;
/// Out and back.
pub const LENGTH: f64 = 25.6;
/// From the bar of the keyboard to the edge of the clip.
const CLIP: f64 = 1.67;
pub const BAR: At = [-16.425, -0.1, -3.28];
/// How far the clip turns before it touches the case.
const LIMIT: f64 = 2.05;
/// Between two rows.
pub const ROW: f64 = LENGTH / ROWS as f64;
/// The two points on the bar come after the ones of the fabric.
const ON_BAR: [usize; 2] = [ROWS * 2, ROWS * 2 + 1];

/// The fabric loop and its clip: a ribbon of two rails closed at the clip, which is its first row and turns
/// around the bar of the keyboard.
pub struct Strap {
    pub body: Soft,
    /// The row in the hand, and where the hand is.
    pub held: Option<(usize, At)>,
    /// Of the clip.
    pub angle: f64,
}

/// A point of the strap. The rows go around.
fn rail(row: usize, side: usize) -> usize {
    (row % ROWS) * 2 + side
}

impl Strap {
    pub fn new(frame: &Frame) -> Self {
        let mut body = Soft::new(ROWS * 2 + 2);
        for end in ON_BAR {
            body.ease[end] = 0.0;
        }
        // It starts as a long flat loop that points away from the keyboard.
        let round = 0.9;
        let flat = (LENGTH - PI * round) / 2.0;
        for row in 0..ROWS {
            let along = row as f64 * ROW;
            let turn = (along - flat) / round;
            let (out, up) = match turn {
                turn if turn < 0.0 => (along, round * along / flat),
                turn if turn < PI => (flat + round * turn.sin(), round * turn.cos()),
                _ => (LENGTH - along, -round * (LENGTH - along) / flat),
            };
            for (side, across) in [-WIDTH / 2.0, WIDTH / 2.0].into_iter().enumerate() {
                body.at[rail(row, side)] = frame.point([BAR[0] - CLIP - out, BAR[1] + up, BAR[2] + across]);
            }
        }
        for row in 0..ROWS {
            body.link(rail(row, 0), rail(row, 1), 0.0, WIDTH);
            for side in [0, 1] {
                body.link(rail(row, side), rail(row + 1, side), 0.0, ROW);
                body.link(rail(row, side), rail(row + 1, 1 - side), 4e-7, ROW.hypot(WIDTH));
                // Fabric does not like to bend, and that is what opens the loop.
                if row > 0 && row < ROWS - 1 {
                    body.link(rail(row - 1, side), rail(row + 1, side), 3.2e-5, ROW * 2.0);
                }
                if row > 1 && row < ROWS - 2 {
                    body.link(rail(row - 2, side), rail(row + 2, side), 1.6e-4, ROW * 4.0);
                }
            }
        }
        for side in [0, 1] {
            body.ease[rail(0, side)] = 0.12; // metal and screws are heavier than fabric
            body.link(ON_BAR[side], rail(0, side), 0.0, CLIP);
            body.link(ON_BAR[side], rail(0, 1 - side), 0.0, CLIP.hypot(WIDTH));
            // Both ends leave the clip straight.
            for row in [1, ROWS - 1] {
                body.link(ON_BAR[side], rail(row, side), 6e-7, CLIP + ROW);
            }
        }
        let mut strap = Self {
            body,
            held: None,
            angle: 0.0,
        };
        strap.hang(frame);
        strap
    }

    /// The bar goes with the keyboard.
    fn hang(&mut self, frame: &Frame) {
        let [x, y, z] = BAR;
        self.body.at[ON_BAR[0]] = frame.point([x, y, z - WIDTH / 2.0]);
        self.body.at[ON_BAR[1]] = frame.point([x, y, z + WIDTH / 2.0]);
    }

    /// Gives how fast it is moving.
    pub fn step(&mut self, frame: &Frame) -> f64 {
        self.body.fall();
        self.hang(frame);
        self.pull();
        self.body.solve();
        self.body.solve(); // once leaves errors that come back as movement
        self.turn_clip(frame);
        self.keep_apart(frame);
        self.leave_case(frame);
        self.body.rest(0.06, 0.35);
        self.fan();
        self.body.settle(if self.held.is_some() { 4.0 } else { 0.35 })
    }

    fn pull(&mut self) {
        let Some((row, target)) = self.held else { return };
        for side in [0, 1] {
            let (one, other) = (rail(row, side), rail(row, 1 - side));
            for (k, target) in target.into_iter().enumerate() {
                let middle = (self.body.at[one][k] + self.body.at[other][k]) / 2.0;
                self.body.at[one][k] += ((target - middle) * 0.06).clamp(-0.2, 0.2);
            }
        }
    }

    /// Finds the angle of the clip, which the case stops.
    fn turn_clip(&mut self, frame: &Frame) {
        let [a, b] = [0, 1].map(|side| frame.local(self.body.at[side]));
        self.angle = (BAR[1] - (a[1] + b[1]) / 2.0).atan2(BAR[0] - (a[0] + b[0]) / 2.0);
        if self.angle.abs() > LIMIT {
            self.angle = LIMIT.copysign(self.angle);
            let (sin, cos) = self.angle.sin_cos();
            for (side, z) in [a[2], b[2]].into_iter().enumerate() {
                self.body.at[side] = frame.point([BAR[0] - cos * CLIP, BAR[1] - sin * CLIP, z]);
            }
        }
    }

    /// What is up for the clip.
    pub fn up(&self, frame: &Frame) -> At {
        let (sin, cos) = self.angle.sin_cos();
        frame.way([-sin, cos, 0.0])
    }

    /// The two layers of the loop never go through each other.
    fn keep_apart(&mut self, frame: &Frame) {
        let up = self.up(frame);
        for row in 1..ROWS / 2 - 1 {
            // Next to the clip it is known which one is over the other.
            let near = row < 5;
            let others = if near {
                ROWS - row..=ROWS - row
            } else {
                ROWS - row - 1..=ROWS - row + 1
            };
            for side in [0, 1] {
                let one = rail(row, side);
                for other in others.clone().map(|other| rail(other, side)) {
                    let way = sub(self.body.at[one], self.body.at[other]);
                    let push = if near {
                        up.map(|x| x * (0.13 - dot(way, up)).max(0.0) / 2.0)
                    } else {
                        let now = size(way).max(1e-9);
                        way.map(|x| x * (0.16 - now).max(0.0) / now / 2.0)
                    };
                    self.body.at[one] = add(self.body.at[one], push, 1.0);
                    self.body.at[other] = add(self.body.at[other], push, -1.0);
                }
            }
        }
    }

    /// Pushes the fabric out of the keyboard.
    fn leave_case(&mut self, frame: &Frame) {
        for (at, before) in self.body.at.iter_mut().zip(&mut self.body.before).take(ROWS * 2).skip(2) {
            let mut p = frame.local(*at);
            let low = -1.75 + 0.115 * (p[2] - 5.8);
            let high = if p[0] > -15.4 && p[2].abs() < 4.7 { 1.15 } else { 0.2 };
            let front = 5.2 + (0.15 - p[1]).max(0.0) * 0.63;
            let inside = [p[0] + 15.63, 15.63 - p[0], p[1] - low, high - p[1], p[2] + 5.12, front - p[2]];
            if inside.iter().any(|depth| *depth <= 0.0) {
                continue;
            }
            let least = (1..6).fold(0, |least, side| if inside[side] < inside[least] { side } else { least });
            p[least / 2] += if least % 2 == 1 { inside[least] } else { -inside[least] };
            let out = frame.point(p);
            *before = add(*before, sub(out, *at), 0.8);
            *at = out;
        }
    }

    /// Air holds a ribbon much more when it moves flat against it.
    fn fan(&mut self) {
        let amount = 1.0 - (-1.8 * STEP).exp();
        for row in 1..ROWS {
            let (one, other) = (rail(row, 0), rail(row, 1));
            let at = &mut self.body.at;
            let across = sub(at[other], at[one]);
            let along = sub(at[rail(row + 1, 0)], at[rail(row - 1, 0)]);
            let flat = unit(cross(along, across));
            for point in [one, other] {
                let push = dot(sub(at[point], self.body.before[point]), flat);
                at[point] = add(at[point], flat, -push * amount);
            }
        }
    }
}

/// The points of the cable, from the plug to behind the desk.
pub const LENGTHS: usize = 46;
pub const RADIUS: f64 = 0.17;
const PLUG: At = [-0.68, -2.1, -7.35];
const FAR: At = [5.0, RADIUS, -46.0];
const LINK: f64 = 43.0 / (LENGTHS - 1) as f64;

/// The USB cable: one end goes with the plug and the other stays behind the keyboard.
pub struct Cable {
    pub body: Soft,
}

impl Cable {
    pub fn new(frame: &Frame) -> Self {
        let mut body = Soft::new(LENGTHS);
        let from = frame.point(PLUG);
        for (i, at) in body.at.iter_mut().enumerate() {
            let t = i as f64 / (LENGTHS - 1) as f64;
            let bow = (t * PI).sin() * 7.0 * (t * 5.0).sin();
            *at = [
                from[0] + (FAR[0] - from[0]) * t + bow,
                (from[1] * (1.0 - t * 4.0)).max(RADIUS),
                from[2] + (FAR[2] - from[2]) * t,
            ];
        }
        body.at[LENGTHS - 1] = FAR;
        for end in [0, 1, LENGTHS - 1] {
            body.ease[end] = 0.0;
        }
        for (far, softness) in [(1, 0.0), (2, 2.5e-6), (4, 3e-5)] {
            for i in 0..LENGTHS - far {
                body.link(i, i + far, softness, LINK * far as f64);
            }
        }
        Self { body }
    }

    pub fn step(&mut self, frame: &Frame) -> f64 {
        self.body.fall();
        self.body.at[0] = frame.point(PLUG);
        self.body.at[1] = frame.point(add(PLUG, [0.0, 0.0, -1.0], LINK));
        self.body.solve();
        self.body.rest(RADIUS, 0.5);
        self.body.settle(3.5)
    }
}

/// How far down a key goes.
pub const TRAVEL: f64 = 0.35;

/// A magnetic switch: a spring that is already squeezed, under a key that a finger pushes.
#[derive(Clone, Debug, Default)]
pub struct Key {
    pub depth: f64,
    speed: f64,
    /// How deep the finger holds it.
    pub finger: Option<f64>,
    /// Where the finger touches, from -1 to 1 across and along.
    pub lean: [f64; 2],
    pub tilt: [f64; 2],
}

impl Key {
    fn tilted(&self) -> f64 {
        self.tilt[0].abs() + self.tilt[1].abs()
    }

    pub fn still(&self) -> bool {
        let there = self.finger.map_or(self.depth == 0.0, |finger| (self.depth - finger).abs() < 1e-4);
        there && self.speed == 0.0 && (self.finger.is_some() || self.tilted() < 1e-5)
    }

    pub fn step(&mut self) {
        if let Some(finger) = self.finger {
            let quickness = 95.0;
            let pull = quickness * quickness * (finger - self.depth) - 2.0 * quickness * self.speed;
            self.speed += pull * STEP;
            if (finger - self.depth).abs() < 1e-4 && self.speed.abs() < 0.02 {
                (self.depth, self.speed) = (finger, 0.0);
            }
        } else if self.depth > 0.0 || self.speed != 0.0 {
            self.speed -= (1300.0 + 3600.0 * self.depth) * STEP;
            self.speed *= (-14.0 * STEP).exp();
        }
        self.depth += self.speed * STEP;
        if self.depth > TRAVEL {
            (self.depth, self.speed) = (TRAVEL, self.speed * -0.12);
        }
        if self.depth < 0.0 && self.finger.is_none() {
            // It hits the top of the switch.
            self.depth = 0.0;
            self.speed = if self.speed < -3.5 { self.speed * -0.27 } else { 0.0 };
        }
        let firm = self.finger.is_some() as u8 as f64;
        for (tilt, lean) in self.tilt.iter_mut().zip(self.lean) {
            *tilt += (lean * firm - *tilt) * (1.0 - (-55.0 * STEP).exp());
        }
        if self.finger.is_none() && self.tilted() < 1e-4 {
            self.tilt = [0.0; 2];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: Frame = Frame {
        axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        at: [0.0, 2.53, 0.0],
    };

    #[test]
    fn the_strap_falls_on_the_desk_and_stops() {
        let mut strap = Strap::new(&TABLE);
        let steps = (1..=720 * 12).find(|_| strap.step(&TABLE) < 0.9);
        assert!(steps.is_some());
        let fabric = &strap.body.at[..ROWS * 2];
        assert!(fabric.iter().all(|at| at[1] > 0.0 && at[0] < -15.0), "{fabric:?}");
        let out = fabric.iter().map(|at| at[0]).fold(0.0, f64::min);
        assert!((-31.5..-27.0).contains(&out), "{out}");
        for row in 1..ROWS - 1 {
            let wide = size(sub(strap.body.at[rail(row, 0)], strap.body.at[rail(row, 1)]));
            assert!((wide - WIDTH).abs() < 0.05, "{row}: {wide}");
        }
    }

    #[test]
    fn a_hand_takes_the_strap_as_in_the_first_version() {
        // What the first version of the scene, in JavaScript, gives for the same pull.
        for (hand, place, angle) in [
            ([-24.0, 12.0, -3.0], [-23.8034, 10.6596, -4.2508], 0.797843),
            ([-26.0, 16.0, -3.0], [-25.0896, 13.8471, -4.2783], -0.503515),
        ] {
            let mut strap = Strap::new(&TABLE);
            strap.held = Some((22, hand));
            for _ in 0..720 * 2 {
                strap.step(&TABLE);
            }
            assert!(size(sub(strap.body.at[44], place)) < 1e-3, "{:?}", strap.body.at[44]);
            assert!((strap.angle - angle).abs() < 1e-5, "{}", strap.angle);
        }
    }

    #[test]
    fn the_cable_lies_behind_the_keyboard() {
        let mut cable = Cable::new(&TABLE);
        for _ in 0..720 * 4 {
            cable.step(&TABLE);
        }
        assert!(cable.step(&TABLE) < 0.5);
        assert!(cable.body.at[1..].iter().all(|at| at[1] >= RADIUS - 1e-9 && at[2] < -7.0));
        assert_eq!(cable.body.at[LENGTHS - 1], FAR);
    }

    #[test]
    fn a_key_goes_down_with_the_finger_and_comes_back_alone() {
        let mut key = Key::default();
        assert!(key.still());
        (key.finger, key.lean) = (Some(0.2), [1.0, 0.0]);
        assert!((0..720).any(|_| {
            key.step();
            key.still()
        }));
        assert_eq!(key.depth, 0.2);
        for _ in 0..72 {
            key.step();
        }
        assert!(key.tilt[0] > 0.9);
        key.finger = None;
        let steps = (1..720).find(|_| {
            key.step();
            key.still()
        });
        assert!(steps.is_some_and(|steps| steps < 240), "{steps:?}");
        assert_eq!((key.depth, key.tilt), (0.0, [0.0; 2]));
    }
}
