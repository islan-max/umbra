//! The camera: the same numbers place the labels, find what is under the pointer and draw the picture.

pub type Vec3 = [f32; 3];
/// A point goes on the left of it, as in the shaders.
pub type Matrix = [[f32; 4]; 4];

/// Half of what the lens sees up and down: the tangent of 12 degrees.
const LENS: f32 = 0.212_556_56;

pub fn dot(a: Vec3, b: Vec3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

pub fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn unit(v: Vec3) -> Vec3 {
    let length = dot(v, v).sqrt();
    v.map(|x| x / length)
}

pub fn mul(a: Matrix, b: Matrix) -> Matrix {
    a.map(|row| std::array::from_fn(|c| (0..4).map(|k| row[k] * b[k][c]).sum()))
}

fn transform([x, y, z]: Vec3, m: &Matrix) -> [f32; 4] {
    std::array::from_fn(|c| x * m[0][c] + y * m[1][c] + z * m[2][c] + m[3][c])
}

/// Seen from `eye`, looking against `back`.
pub fn look_at(eye: Vec3, back: Vec3) -> Matrix {
    let z = unit(back);
    let x = unit(cross([0.0, 1.0, 0.0], z));
    let y = cross(z, x);
    let mut m: Matrix = [[0.0; 4]; 4];
    for (i, axis) in [x, y, z].into_iter().enumerate() {
        (m[0][i], m[1][i], m[2][i], m[3][i]) = (axis[0], axis[1], axis[2], -dot(axis, eye));
    }
    m[3][3] = 1.0;
    m
}

/// From where the model is seen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// Around the model, in radians. Zero is behind it.
    pub azimuth: f32,
    /// Zero is straight above it.
    pub polar: f32,
    pub distance: f32,
    /// How far it turned over, from 0 to 1 (upside down).
    pub turn: f32,
}

pub struct Camera {
    pub(crate) eye: Vec3,
    /// World to screen.
    pub(crate) screen: Matrix,
    /// Model to world.
    pub(crate) world: Matrix,
}

impl Camera {
    /// `middle` is the height the model turns around; `aspect`, the width of the picture over its height.
    pub fn new(view: &View, middle: f32, aspect: f32) -> Self {
        let (side, up) = view.polar.sin_cos();
        let back = [side * view.azimuth.sin(), up, side * view.azimuth.cos()];
        let target = middle - 0.4;
        let eye = [back[0] * view.distance, target + back[1] * view.distance, back[2] * view.distance];
        // Narrow pictures see more, so the model still fits between the labels.
        let zoom = (aspect * 1.05).clamp(0.62, 1.0) / LENS;
        let (near, far) = ((view.distance - 16.0).max(1.0), view.distance + 30.0);
        let lens = [
            [zoom / aspect, 0.0, 0.0, 0.0],
            [0.0, zoom, 0.0, 0.0],
            [0.0, 0.0, far / (near - far), -1.0],
            [0.0, 0.0, near * far / (near - far), 0.0],
        ];
        let angle = view.turn * std::f32::consts::PI;
        let (s, c) = angle.sin_cos();
        let world = [
            [c, s, 0.0, 0.0],
            [-s, c, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [s * middle, middle - c * middle + s * 2.5, 0.0, 1.0],
        ];
        Self {
            eye,
            screen: mul(look_at(eye, back), lens),
            world,
        }
    }

    /// Where a point of the model is in the picture, from 0 to 1.
    pub fn project(&self, point: Vec3) -> [f32; 2] {
        let [x, y, z, _] = transform(point, &self.world);
        let [x, y, _, w] = transform([x, y, z], &self.screen);
        [(x / w + 1.0) / 2.0, (1.0 - y / w) / 2.0]
    }

    /// The line of sight through a place in the picture, as the model sees it: where it starts and its direction.
    pub(crate) fn ray(&self, [x, y]: [f32; 2]) -> (Vec3, Vec3) {
        // The columns of the screen matrix are its right, up and forward directions, stretched by the lens.
        let axis = |c: usize| [self.screen[0][c], self.screen[1][c], self.screen[2][c]];
        let (right, up, ahead) = (axis(0), axis(1), axis(3));
        let (x, y) = ((x * 2.0 - 1.0) / dot(right, right), (1.0 - y * 2.0) / dot(up, up));
        let direction = std::array::from_fn(|i| ahead[i] + right[i] * x + up[i] * y);
        (self.inside(sub(self.eye, self.lift())), unit(self.inside(direction)))
    }

    pub(crate) fn eye_inside(&self) -> Vec3 {
        self.inside(sub(self.eye, self.lift()))
    }

    fn lift(&self) -> Vec3 {
        [self.world[3][0], self.world[3][1], self.world[3][2]]
    }

    fn inside(&self, v: Vec3) -> Vec3 {
        std::array::from_fn(|i| dot(v, [self.world[i][0], self.world[i][1], self.world[i][2]]))
    }
}
