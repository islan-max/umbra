//! The whole keyboard in 3D: every piece, where each one is now and from where it is seen.
use std::ops::Range;
use std::rc::Rc;

use egui::{CursorIcon, Pos2, Rect, Response, Ui, pos2, vec2};
use umbra_gfx::desk::{Kind, Led, Paint, Piece, Point, Shot, Soft};
use umbra_gfx::view::{Matrix, Vec3, moved, mul, turned};
use umbra_gfx::{Camera, Model};

use super::inside::{Inside, Name};
use super::physics::{self, At, Cable, Frame, Key, STEP, Spring, Strap, add, cross, dot, size, sub, unit};

static KEYBOARD: &[u8] = include_bytes!("../../models/keyboard.glb");
static INNER: &[u8] = include_bytes!("../../models/switch.glb");

/// The case is a wedge: on the desk the keys lean towards the person (the angle whose tangent is this).
const SLOPE: f64 = 0.115;
/// From the desk to the origin of the model, standing on its pads.
const HEIGHT: f64 = 2.53;
/// How high it goes when picked up.
const AIR: f64 = 8.5;
/// A switch spring with the key up.
const SPRING: f32 = 0.55;
/// Where the keyboard touches the desk when it turns.
const FEET: [At; 8] = [
    [-15.5, -2.9, -5.0],
    [15.5, -2.9, -5.0],
    [-15.5, -1.8, 6.3],
    [15.5, -1.8, 6.3],
    [-15.5, 0.9, -5.0],
    [15.5, 0.9, -5.0],
    [-15.5, 0.9, 4.7],
    [15.5, 0.9, 4.7],
];
/// What the camera looks at: the keyboard on the desk, and in the hand.
const TARGET: At = [-3.9, 1.2, 0.3];
const HAND: At = [-2.0, HEIGHT + AIR - 2.5, 0.0];
/// From where each section sees the keyboard (around it, from above it, and how far), and then the live tests.
const VIEWS: [[f64; 3]; 7] = [
    [-0.1, 0.62, 50.0],
    [-0.06, 0.5, 50.0],
    [0.12, 0.6, 50.0],
    [0.2, 0.72, 51.0],
    [-0.24, 0.74, 48.0],
    [0.26, 0.74, 54.0],
    [-0.3, 1.08, 47.0],
];
pub const LIVE: usize = 6;

/// The colors the keyboard is sold in, in the order of `umbra_keyboard::COLORS`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Finish {
    #[default]
    Black,
    White,
    Grey,
}

/// The grey one mixes grey keycaps with black ones.
fn is_grey(index: usize) -> bool {
    matches!(index, 1..=4 | 9..=12 | 16..=27 | 31..=41 | 47..=56 | 66)
}

impl Finish {
    pub const ALL: [(Self, &str); 3] = [(Self::Black, "Preto"), (Self::White, "Branco"), (Self::Grey, "Cinza")];

    /// How many times the light from under the keys fades up their sides, and how much of it they take.
    fn cap_light(self) -> (f32, f32) {
        if self == Self::White { (2.3, 1.1) } else { (5.0, 0.16) }
    }

    /// How much light comes out of the letters.
    pub fn letters(self) -> f32 {
        if self == Self::White { 0.75 } else { 0.9 }
    }

    /// The color of a material that is not the same in all of them. `key` is the one it belongs to.
    pub fn color(self, material: &str, key: Option<usize>) -> Option<Vec3> {
        let grey = self == Self::Grey && key.is_some_and(is_grey);
        let [black, white] = match material {
            "cap" if grey => [0x67676A; 2],
            "legend" if grey => [0xA5A5A8; 2],
            "print" if grey && key == Some(66) => [0x161618; 2],
            "case" => [0x101012, 0xD9D6D0],
            "cap" => [0x161618, 0xDCDAD6],
            "foot" => [0x131315, 0xD6D3CC],
            "rubber" => [0x0D0D0E, 0xCFCCC5],
            "clip" => [0x161617, 0xD4D3D1],
            "strap" => [0x131314, 0xD0D2D8],
            "cable" => [0x101011, 0xD6D6D6],
            "legend" => [0x77787C, 0x85868A],
            "print" => [0xA9ABAF, 0x2B2C2F],
            "strap_logo" => [0x8B8C90, 0x55565B],
            _ => return None,
        };
        Some(light(if self == Self::White { white } else { black }))
    }
}

/// Keeps thin ink over what is under it.
const INK: f32 = 0.012;

pub fn small(v: At) -> Vec3 {
    v.map(|x| x as f32)
}

/// Screen color to light.
pub fn light(color: u32) -> Vec3 {
    [color >> 16, color >> 8, color].map(|c| {
        let c = (c & 255) as f32 / 255.0;
        if c <= 0.040_45 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    })
}

/// How a part of the keyboard looks with its own lights off.
pub fn painted(model: &Model, part: usize, finish: Finish, key: Option<usize>) -> Paint {
    let (name, color, roughness, metal) = model.material(part);
    let color = finish.color(name, key).unwrap_or(color);
    // How much light of the LEDs it takes, and how much of the other lights gets there.
    let (spill, shade) = match name {
        "plate" => ([1.35; 3], 0.3),
        "housing" => ([0.55, 0.396, 0.374], 0.35),
        "stem" => ([0.3, 0.18, 0.165], 0.4),
        "stab" => ([0.5; 3], 0.35),
        "spring" | "screw" | "wire" | "led" => ([0.0; 3], 0.4),
        "pcb" => ([0.0; 3], 0.1),
        _ => ([0.0; 3], 1.0),
    };
    Paint {
        kind: match name {
            "case" => Kind::Case,
            "cap" => Kind::Cap,
            "housing" | "stem" | "spring" | "led" | "pcb" | "foam" => Kind::Buried,
            _ => Kind::Plain,
        },
        color,
        roughness,
        metal,
        glow: [0.0; 3],
        spill,
        shade,
        relief: match name {
            "case" => 0.0012,
            "cap" => 0.0034,
            "clip" => 0.0016,
            "foot" | "cable" => 0.001,
            _ => 0.0,
        },
        lift: match name {
            "legend" | "print" | "ink" | "label" | "label_edge" | "strap_logo" => INK,
            _ => 0.0,
        },
        // What is under the keys is already dark.
        casts: matches!(name, "case" | "cap" | "clip" | "foot" | "metal" | "cable"),
    }
}

/// From the size in the file to its place in the model.
pub fn stand(model: &Model, part: usize) -> Matrix {
    let size = model.size(part);
    let mut place = moved(model.place(part));
    (place[0][0], place[1][1], place[2][2]) = (size, size, size);
    place
}

/// One key of the model. `index` is its position in the memory of the keyboard.
pub struct Cap {
    pub index: usize,
    key: usize,
    legend: Option<usize>,
    print: Option<usize>,
    /// The letters go down to where the program writes.
    pub long: bool,
    pub home: At,
    /// Half of its width and of its depth, and how high its top is.
    pub half: f64,
    deep: f64,
    top: f64,
}

impl Cap {
    /// From above, in centimeters.
    pub fn outline(&self) -> Rect {
        let center = pos2(self.home[0] as f32, self.home[2] as f32);
        Rect::from_center_size(center, vec2(self.half as f32, self.deep as f32) * 2.0)
    }

    pub fn parts(&self) -> impl Iterator<Item = usize> {
        [Some(self.key), self.legend, self.print].into_iter().flatten()
    }
}

/// What moves a part. The number is the place of its key in the list of keys.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Mover {
    Board,
    Clip,
    Key(usize),
    Legend(usize),
    Print(usize),
    /// These go down with the key, but do not lean with it. The ones at the sides of a long key stay when it opens.
    Stem(usize),
    Stab(usize),
    Spring(usize),
    /// Stays, but leaves with the key when it is opened.
    Switch(usize),
    /// What is written on the label of one of the colors.
    Code(Finish),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Found {
    Key(usize),
    Case,
    Strap,
}

/// What never changes: the model and what is known about its parts.
pub struct Body {
    pub model: Rc<Model>,
    pub caps: Vec<Cap>,
    /// The front ones first, so what they hide is not painted, and equal shapes together.
    parts: Vec<(usize, Mover)>,
    /// What the pointer finds in each part, if it stops there.
    found: Vec<Option<Found>>,
    /// Where the springs stand.
    seat: f32,
    /// The triangles of the strap, of the cable and of the drawing on the strap.
    pub triangles: Rc<[u16]>,
    soft: [Range<u32>; 3],
    /// The corners of the drawing on the strap while it is flat.
    logo: Vec<Vec3>,
}

/// The rows of corners of each one, and how many go around.
const CLOTH: [usize; 2] = [(physics::ROWS + 2) * 3 + 1, 10];
const CORD: [usize; 2] = [(physics::LENGTHS - 1) * 3 + 1, 12];

impl Body {
    pub fn new() -> Self {
        let model = Rc::new(Model::new(KEYBOARD).expect("keyboard.glb"));
        let caps: Vec<_> = (0..80)
            .filter_map(|index| {
                let part = |name: &str| model.part(&format!("{name}_{index}"));
                let key = part("key")?;
                let home = model.point(&format!("home_{index}"))?.map(f64::from);
                let [low, high] = model.corners(key).map(|corner| corner.map(f64::from));
                let legend = part("legend");
                Some(Cap {
                    index,
                    key,
                    legend,
                    print: part("print"),
                    long: legend.is_some_and(|legend| model.corners(legend)[1][2] as f64 > home[2]),
                    home,
                    half: (high[0] - low[0]) / 2.0,
                    deep: (high[2] - low[2]) / 2.0,
                    top: high[1] - home[1],
                })
            })
            .collect();

        let mover = |name: &str| {
            match name {
                "label_code_BL01" => return Mover::Code(Finish::Black),
                "label_code_WH01" => return Mover::Code(Finish::White),
                "label_code_CL01" => return Mover::Code(Finish::Grey),
                _ => {}
            }
            let (kind, number) = name.split_once('_').unwrap_or((name, ""));
            let number = number.split('_').next().and_then(|number| number.parse().ok());
            let key = number.and_then(|number: usize| caps.iter().position(|cap| cap.index == number));
            match (kind, key) {
                ("clip", _) => Mover::Clip,
                ("key", Some(key)) => Mover::Key(key),
                ("legend", Some(key)) => Mover::Legend(key),
                ("print", Some(key)) => Mover::Print(key),
                ("stem", Some(key)) => Mover::Stem(key),
                ("stabstem", Some(key)) => Mover::Stab(key),
                ("spring", Some(key)) => Mover::Spring(key),
                ("switch" | "tube", Some(key)) => Mover::Switch(key),
                _ => Mover::Board,
            }
        };
        let mut parts: Vec<_> = (0..model.count())
            // The drawing on the strap bends.
            .filter(|part| model.name(*part) != "strap_logo")
            .map(|part| (part, mover(model.name(part))))
            .collect();
        let case = |part: usize| model.material(part).0 == "case";
        parts.sort_by_key(|(part, mover)| {
            let front = match mover {
                Mover::Key(_) => 0,
                Mover::Legend(_) | Mover::Print(_) => 1,
                _ if case(*part) => 2,
                _ => 3,
            };
            (front, model.shape_id(*part))
        });
        let mut found = vec![None; model.count()];
        for (part, mover) in &parts {
            found[*part] = match mover {
                Mover::Key(key) => Some(Found::Key(*key)),
                Mover::Clip => Some(Found::Strap),
                _ if case(*part) => Some(Found::Case),
                _ => None,
            };
        }

        let mut triangles = Vec::new();
        let mut soft = Vec::new();
        let mut first = 0;
        for [rows, around] in [CLOTH, CORD] {
            let start = triangles.len() as u32;
            for row in 0..rows - 1 {
                for i in 0..around {
                    let (a, b) = (row * around + i, row * around + (i + 1) % around);
                    triangles.extend([a, a + around, b, b, a + around, b + around].map(|corner| (first + corner) as u16));
                }
            }
            soft.push(start..triangles.len() as u32);
            first += rows * around;
        }
        let (logo, flat) = model.shape(model.part("strap_logo").expect("strap_logo"));
        let start = triangles.len() as u32;
        triangles.extend(flat.iter().map(|corner| first as u16 + corner));
        soft.push(start..triangles.len() as u32);
        Self {
            caps,
            parts,
            found,
            seat: model.corners(model.part("spring_17").expect("spring_17"))[0][1],
            triangles: triangles.into(),
            soft: soft.try_into().expect("three"),
            logo,
            model,
        }
    }
}

impl Body {
    /// How each part looks, in the order of the list of parts.
    fn paints(&self, finish: Finish) -> Vec<Paint> {
        let paint = |(part, mover): &(usize, Mover)| {
            let key = match mover {
                Mover::Key(key) | Mover::Legend(key) | Mover::Print(key) => Some(self.caps[*key].index),
                _ => None,
            };
            painted(&self.model, *part, finish, key)
        };
        self.parts.iter().map(paint).collect()
    }
}

/// What the person is doing with the pointer.
#[derive(Clone, Copy, PartialEq)]
enum Hold {
    /// The press was not on the keyboard.
    Nothing,
    /// A key that is down, until the pointer moves.
    Key(usize),
    /// The keyboard itself.
    Board,
    /// The strap, on a plane that faces the camera.
    Strap(At),
    /// The open key.
    Open,
}

/// What the pointer did in this picture. The numbers are places in the memory of the keyboard.
#[derive(Default)]
pub struct Touch {
    pub pointed: Option<usize>,
    pub clicked: Option<usize>,
}

/// A key in another color.
#[derive(Clone, Copy, PartialEq)]
pub struct Tint {
    pub index: usize,
    pub color: Vec3,
    pub amount: f32,
    pub glow: f32,
    /// How dark its letters get, for a light color.
    pub ink: f32,
}

/// How the page wants the keyboard.
#[derive(Clone, Default, PartialEq)]
pub struct Dress {
    pub finish: Finish,
    pub tints: Vec<Tint>,
    /// The light under each key, in the order of the list of keys. Empty is off.
    pub lights: Vec<Option<Vec3>>,
    /// From 0 to 1.
    pub power: f32,
    /// The program writes something else over these letters, or over the small ones.
    pub named: Vec<usize>,
    pub tagged: Vec<usize>,
}

pub struct Board {
    body: Rc<Body>,
    paints: (Finish, Vec<Paint>),
    frame: Frame,
    lift: Spring,
    yaw: Spring,
    pitch: Spring,
    /// Where it is going: lift, yaw and pitch.
    goal: [f64; 3],
    /// Picked up from the desk, and for how long.
    up: bool,
    floating: f64,
    clock: f64,
    strap: Strap,
    cable: Cable,
    keys: Vec<Key>,
    /// From where it is seen, where the camera is going, and when and from where it started.
    view: [f64; 3],
    to: [f64; 3],
    trip: Option<(f64, [f64; 3])>,
    zoom: f64,
    aspect: f32,
    camera: Camera,
    hold: Option<Hold>,
    /// The time of the last picture while something moves, what is left of it, and for how long it is quiet.
    last: Option<f64>,
    spare: f64,
    quiet: f64,
    awake: bool,
    calm: bool,
    inside: Option<(Inside, Rc<Model>)>,
    /// The names of the pieces of the open key.
    pub names: Vec<Name>,
    shot: Option<(Rc<Shot>, Dress)>,
}

fn stood(lift: f64, yaw: f64, pitch: f64) -> Frame {
    // It turns in the hand, and then leans towards the person.
    let about_x = |[x, y, z]: At, (sin, cos): (f64, f64)| [x, y * cos - z * sin, y * sin + z * cos];
    let about_y = |[x, y, z]: At, (sin, cos): (f64, f64)| [x * cos + z * sin, y, z * cos - x * sin];
    let axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
        .map(|axis| about_x(about_y(about_x(axis, SLOPE.atan().sin_cos()), yaw.sin_cos()), pitch.sin_cos()));
    let mut frame = Frame { axes, at: [0.0; 3] };
    frame.at[1] = HEIGHT + lift;
    if lift > 0.02 || pitch.abs() > 0.004 {
        // Never through the desk.
        let lowest = FEET.iter().map(|foot| frame.way(*foot)[1]).fold(0.0, f64::min);
        frame.at[1] = frame.at[1].max(-lowest);
    }
    frame
}

impl Board {
    /// It starts in the air, and lands.
    pub fn new(body: Rc<Body>, view: usize, aspect: f32) -> Self {
        let at = |at| Spring { at, speed: 0.0 };
        let (lift, yaw, pitch) = (9.0, -0.55, 0.3);
        let frame = stood(lift, yaw, pitch);
        let mut board = Self {
            keys: vec![Key::default(); body.caps.len()],
            paints: Default::default(),
            body,
            frame,
            lift: at(lift),
            yaw: at(yaw),
            pitch: at(pitch),
            goal: [0.0; 3],
            up: false,
            floating: 0.0,
            clock: 0.0,
            strap: Strap::new(&frame),
            cable: Cable::new(&frame),
            view: VIEWS[view],
            to: VIEWS[view],
            trip: None,
            zoom: 1.0,
            aspect,
            camera: Camera::at([0.0, 0.0, 50.0], [0.0, 0.0, 1.0], 1.0, aspect, 5.0, 300.0),
            hold: None,
            last: None,
            spare: 0.0,
            quiet: 0.0,
            awake: true,
            calm: false,
            inside: None,
            names: Vec::new(),
            shot: None,
        };
        board.look();
        board
    }

    fn wake(&mut self) {
        self.quiet = 0.0;
        if !self.awake {
            (self.awake, self.last) = (true, None);
        }
    }

    /// Goes to see the keyboard from another place, on the desk.
    pub fn see(&mut self, view: usize, now: f64) {
        if self.to != VIEWS[view] {
            (self.to, self.trip) = (VIEWS[view], Some((now, self.view)));
            self.land();
        }
    }

    pub fn lifted(&self) -> bool {
        self.up
    }

    fn pick_up(&mut self) {
        (self.up, self.floating, self.goal[0]) = (true, 0.0, AIR);
    }

    pub fn land(&mut self) {
        (self.up, self.goal) = (false, [0.0; 3]);
        let whole = std::f64::consts::TAU;
        self.yaw.at -= (self.yaw.at / whole).round() * whole;
        self.wake();
    }

    fn place(&self, index: usize) -> Option<usize> {
        self.body.caps.iter().position(|cap| cap.index == index)
    }

    /// Pushes a key down to a depth in millimeters, or lets it go.
    pub fn press(&mut self, index: usize, depth: Option<f64>) {
        let Some(key) = self.place(index) else { return };
        let finger = depth.map(|depth| (depth / 10.0).clamp(0.0, physics::TRAVEL));
        if self.keys[key].finger != finger {
            (self.keys[key].finger, self.keys[key].lean) = (finger, [0.0; 2]);
            self.wake();
        }
    }

    pub fn let_go(&mut self) {
        for key in &mut self.keys {
            key.finger = None;
        }
        self.wake();
    }

    /// Takes a key out and opens it.
    pub fn take_apart(&mut self, index: usize) {
        let (None, Some(key)) = (&self.inside, self.place(index)) else {
            return;
        };
        if self.up {
            self.land();
        }
        self.keys[key].finger = None;
        let inner = Rc::new(Model::new(INNER).expect("switch.glb"));
        self.inside = Some((Inside::new(&self.body.caps[key], &self.body.model, &inner), inner));
        self.wake();
    }

    pub fn put_back(&mut self) {
        if let Some((inside, _)) = &mut self.inside {
            inside.close();
            self.wake();
        }
    }

    /// A key is open, or going back to its place.
    pub fn inside(&mut self) -> Option<&mut Inside> {
        self.inside.as_mut().map(|(inside, _)| inside)
    }

    pub fn spread(&mut self, wanted: f64) {
        if let Some((inside, _)) = &mut self.inside {
            inside.spread(wanted);
            self.wake();
        }
    }

    /// What is under a place of the picture, and where.
    fn hit(&self, at: [f32; 2]) -> Option<(Found, At)> {
        let (eye, ahead) = self.camera.ray(at);
        let (eye, ahead) = (eye.map(f64::from), ahead.map(f64::from));
        let local = small(self.frame.local(eye));
        let way = small(self.frame.axes.map(|axis| dot(axis, ahead)));
        let found = &self.body.found;
        let on_board = self.body.model.hit(local, way, f32::MAX, |part| found[part].is_some());
        let mut first = on_board.and_then(|(part, far)| Some((found[part]?, far as f64)));
        let fabric = &self.strap.body.at;
        for row in 0..physics::ROWS {
            let next = (row + 1) % physics::ROWS;
            let [a, b, c, d] = [row * 2, row * 2 + 1, next * 2, next * 2 + 1].map(|point| small(fabric[point]));
            for corners in [[a, b, c], [b, c, d]] {
                let far = umbra_gfx::crossing(small(eye), small(ahead), corners).map(f64::from);
                if let Some(far) = far
                    && first.is_none_or(|(_, best)| far < best)
                {
                    first = Some((Found::Strap, far));
                }
            }
        }
        first.map(|(found, far)| (found, add(eye, ahead, far)))
    }

    /// Answers to the pointer.
    pub fn touch(&mut self, ui: &Ui, stage: &Response, area: Rect, clickable: bool) -> Touch {
        let mut touch = Touch::default();
        let share = |at: Pos2| {
            let at = (at - area.min) / area.size();
            [at.x, at.y]
        };
        let cursor = |icon| ui.ctx().set_cursor_icon(icon);
        let pointer = ui.input(|input| input.pointer.clone());
        if self.up && stage.contains_pointer() {
            let wheel = ui.input(|input| input.smooth_scroll_delta.y) as f64;
            if wheel != 0.0 {
                self.zoom = (self.zoom * (-wheel * 0.0016).exp()).clamp(0.45, 1.3);
                self.wake();
            }
        }
        let open = self.inside.as_ref().is_some_and(|(inside, _)| inside.opening());
        if !stage.is_pointer_button_down_on() {
            match self.hold.take() {
                Some(Hold::Key(key)) => {
                    self.keys[key].finger = None;
                    touch.clicked = stage.clicked().then(|| self.body.caps[key].index);
                    self.wake();
                }
                Some(Hold::Strap(_)) => {
                    self.strap.held = None;
                    self.wake();
                }
                _ => {}
            }
            let Some(at) = stage.hover_pos() else { return touch };
            if self.inside.is_some() {
                if open {
                    cursor(CursorIcon::Grab);
                }
                return touch;
            }
            match self.hit(share(at)) {
                Some((Found::Key(key), _)) => {
                    touch.pointed = Some(self.body.caps[key].index);
                    cursor(if clickable { CursorIcon::PointingHand } else { CursorIcon::Grab });
                }
                Some(_) => cursor(CursorIcon::Grab),
                None => {}
            }
            if stage.double_clicked() && touch.pointed.is_none() {
                self.land();
            }
            return touch;
        }

        let (Some(at), Some(start)) = (pointer.interact_pos(), pointer.press_origin()) else {
            return touch;
        };
        let hold = match self.hold {
            Some(hold) => hold,
            None => self.take(share(start), open),
        };
        self.hold = Some(hold);
        let delta = pointer.delta();
        let moved = at.distance(start) >= 5.0;
        match hold {
            Hold::Nothing => return touch,
            Hold::Key(key) if moved => {
                self.keys[key].finger = None;
                self.hold = Some(Hold::Board);
            }
            Hold::Board if moved => {
                self.pick_up();
                self.goal[1] += delta.x as f64 * 0.0085;
                self.goal[2] = (self.goal[2] + delta.y as f64 * 0.0085).clamp(-2.3, 1.2);
            }
            Hold::Strap(point) if moved => {
                let (eye, ahead) = self.camera.ray(share(at));
                let (eye, ahead) = (eye.map(f64::from), ahead.map(f64::from));
                let facing = self.camera.axes[2].map(f64::from);
                let target = add(eye, ahead, dot(sub(point, eye), facing) / dot(ahead, facing));
                if let Some((_, held)) = &mut self.strap.held {
                    *held = target;
                }
            }
            Hold::Open => {
                if let Some((inside, _)) = &mut self.inside
                    && delta != vec2(0.0, 0.0)
                {
                    inside.drag(delta.x as f64, delta.y as f64);
                }
            }
            _ => {}
        }
        if moved || hold == Hold::Open {
            cursor(CursorIcon::Grabbing);
        }
        self.wake();
        touch
    }

    /// What the person takes when the button goes down.
    fn take(&mut self, at: [f32; 2], open: bool) -> Hold {
        if self.inside.is_some() {
            return if open { Hold::Open } else { Hold::Nothing };
        }
        let Some((found, point)) = self.hit(at) else {
            return Hold::Nothing;
        };
        match found {
            Found::Case => Hold::Board,
            Found::Key(key) => {
                let cap = &self.body.caps[key];
                let [x, _, z] = sub(self.frame.local(point), cap.home);
                let lean = [x / cap.half, z / cap.deep].map(|lean| lean.clamp(-1.0, 1.0));
                (self.keys[key].finger, self.keys[key].lean) = (Some(physics::TRAVEL), lean);
                Hold::Key(key)
            }
            Found::Strap => {
                let fabric = &self.strap.body.at;
                let far = |row: usize| {
                    let middle = add(fabric[row * 2], sub(fabric[row * 2 + 1], fabric[row * 2]), 0.5);
                    size(sub(middle, point))
                };
                let row = (1..physics::ROWS).min_by(|a, b| far(*a).total_cmp(&far(*b)));
                self.strap.held = row.map(|row| (row, point));
                Hold::Strap(point)
            }
        }
    }

    /// One small step of everything. Says if something still moves.
    fn step(&mut self) -> bool {
        let sway = (self.up && self.floating < 20.0) as u8 as f64;
        self.clock += STEP;
        self.floating += STEP;
        let clock = self.clock;
        let [lift, yaw, pitch] = self.goal;
        self.lift
            .follow(lift + sway * (clock * 1.5).sin() * 0.22, if self.up { 7.0 } else { 8.5 }, 0.95);
        self.yaw.follow(yaw + sway * (clock * 0.9).sin() * 0.022, 11.0, 0.62);
        self.pitch.follow(pitch + sway * (clock * 1.2 + 1.0).sin() * 0.016, 11.0, 0.62);
        if self.lift.at < 0.0 {
            let speed = self.lift.speed.abs();
            self.lift = Spring {
                at: 0.0,
                speed: if speed > 4.0 { speed * 0.16 } else { 0.0 },
            };
        }
        self.frame = stood(self.lift.at, self.yaw.at, self.pitch.at);
        let fabric = self.strap.step(&self.frame);
        let cord = self.cable.step(&self.frame);
        let mut moving = sway > 0.0 || fabric > 0.9 || cord > 0.5 || self.strap.held.is_some();
        self.calm = sway > 0.0
            && self.strap.held.is_none()
            && self.inside.is_none()
            && self.keys.iter().all(Key::still)
            && fabric.max(cord) < 4.0
            && self.lift.speed.abs() < 0.6
            && self.yaw.speed.abs().max(self.pitch.speed.abs()) < 0.05;
        for (one, goal) in [self.lift, self.yaw, self.pitch].iter().zip(self.goal) {
            moving |= one.speed.abs() > 1e-3 || (one.at - goal).abs() > 1e-3;
        }
        for key in self.keys.iter_mut().filter(|key| !key.still()) {
            key.step();
            moving = true;
        }
        if let Some((inside, _)) = &mut self.inside {
            moving |= inside.step();
            if inside.closed() {
                self.inside = None;
                self.names.clear();
                moving = true;
            }
        }
        moving
    }

    /// Moves everything to `now`. Says if there is more to move.
    pub fn advance(&mut self, now: f64, aspect: f32) -> bool {
        if aspect != self.aspect {
            self.aspect = aspect;
            if let Some((inside, _)) = &mut self.inside {
                inside.resize();
            }
            self.wake();
        }
        if let Some((start, from)) = self.trip {
            let time = ((now - start) / 0.75).clamp(0.0, 1.0);
            let done = 1.0 - (1.0 - time).powi(3);
            self.view = std::array::from_fn(|k| from[k] + (self.to[k] - from[k]) * done);
            if time == 1.0 {
                self.trip = None;
            }
            self.wake();
        }
        if !self.awake {
            return false;
        }
        let passed = self.last.map_or(0.0, |last| (now - last).clamp(0.0, 0.05));
        self.last = Some(now);
        self.spare += passed;
        let mut moving = false;
        while self.spare >= STEP {
            self.spare -= STEP;
            moving |= self.step();
        }
        self.quiet = if moving { 0.0 } else { self.quiet + passed };
        if !self.up && self.zoom != 1.0 {
            self.zoom += (1.0 - self.zoom) * (passed * 5.0).min(1.0);
            if (self.zoom - 1.0).abs() < 1e-3 {
                self.zoom = 1.0;
            }
            self.quiet = 0.0;
        }
        self.awake = self.quiet <= 0.4;
        self.look();
        self.shot = None;
        self.awake
    }

    /// It only sways in the air, so slowly that it does not need every picture the screen can show.
    pub fn calm(&self) -> bool {
        self.calm && self.hold.is_none() && self.trip.is_none()
    }

    /// How much closer the lens brings it, so the whole width is in sight.
    fn lens(&self) -> f32 {
        (self.aspect / 2.35).min(1.25)
    }

    /// Puts the camera in its place.
    fn look(&mut self) {
        let air = (self.lift.at / AIR).clamp(0.0, 1.1); // it steps back to leave room to turn
        let [azimuth, polar, distance] = self.view;
        let center = add(TARGET, sub(HAND, TARGET), air.min(1.0));
        let (side, up) = polar.sin_cos();
        let back = [side * azimuth.sin(), up, side * azimuth.cos()];
        let eye = add(center, back, distance * self.zoom * (1.0 + 0.38 * air));
        self.camera = Camera::at(small(eye), small(back), self.lens(), self.aspect, 5.0, 300.0);
    }

    /// Where a place on the top of a key is in the picture: from -1 to 1 across it, and from its back to its front.
    /// `None` if it can not be read from here.
    pub fn on_top(&self, index: usize, across: f64, along: f64) -> Option<[f32; 2]> {
        let key = self.place(index)?;
        let cap = &self.body.caps[key];
        let down = cap.top - 0.06 - self.keys[key].depth;
        let at = self
            .frame
            .point(add(cap.home, [across * cap.half, down, along * cap.deep * 0.62 - 0.17], 1.0));
        let eye = self.camera.eye.map(f64::from);
        let seen = dot(self.frame.axes[1], unit(sub(eye, at))) >= 0.25;
        seen.then(|| self.camera.project(small(at)))
    }

    /// How wide a common key is now, as a share of the width of the picture.
    pub fn key_size(&self) -> Option<f32> {
        let [left, right] = [-1.0, 1.0].map(|across| self.on_top(33, across, 0.0));
        let ([a, b], [c, d]) = (left?, right?);
        Some((c - a).hypot((d - b) / self.aspect))
    }

    /// Everything as it is now.
    pub fn shot(&mut self, dress: Dress) -> Rc<Shot> {
        if let Some((shot, known)) = &self.shot
            && *known == dress
        {
            return shot.clone();
        }
        let body = self.body.clone();
        let world: Matrix = {
            let [x, y, z] = self.frame.axes.map(small);
            let at = small(self.frame.at);
            [
                [x[0], x[1], x[2], 0.0],
                [y[0], y[1], y[2], 0.0],
                [z[0], z[1], z[2], 0.0],
                [at[0], at[1], at[2], 1.0],
            ]
        };
        let taken = self.inside.as_ref().and_then(|(inside, _)| self.place(inside.key));
        // The light under each key. LEDs are purer than the colors of a screen.
        let lit = |key: usize| -> Vec3 {
            let color = dress.lights.get(key).copied().flatten().unwrap_or_default();
            color.map(|c| c * c * (0.35 + 0.65 * dress.power))
        };
        let clip = turned([0.0, 0.0, self.strap.angle as f32], small(physics::BAR));
        let mut pieces = Vec::with_capacity(body.parts.len());
        if self.paints.0 != dress.finish || self.paints.1.is_empty() {
            self.paints = (dress.finish, body.paints(dress.finish));
        }
        for ((part, mover), paint) in body.parts.iter().zip(&self.paints.1) {
            let mut paint = *paint;
            let own = stand(&body.model, *part);
            let depth = |key: usize| self.keys[key].depth as f32;
            let on_board = match *mover {
                Mover::Code(finish) if finish != dress.finish => continue,
                Mover::Board | Mover::Code(_) => own,
                Mover::Clip => mul(own, clip),
                Mover::Key(key) | Mover::Legend(key) | Mover::Print(key) | Mover::Stem(key) | Mover::Spring(key) | Mover::Switch(key)
                    if taken == Some(key) =>
                {
                    continue;
                }
                Mover::Switch(_) => own,
                Mover::Stem(key) | Mover::Stab(key) => mul(own, moved([0.0, -depth(key), 0.0])),
                Mover::Spring(key) => {
                    let stretch = (SPRING - depth(key)) / SPRING;
                    let mut squeezed = moved([0.0, body.seat * (1.0 - stretch), 0.0]);
                    squeezed[1][1] = stretch;
                    mul(own, squeezed)
                }
                Mover::Key(key) | Mover::Legend(key) | Mover::Print(key) => {
                    let (cap, state) = (&body.caps[key], &self.keys[key]);
                    match mover {
                        Mover::Key(_) => {
                            for tint in dress.tints.iter().filter(|tint| tint.index == cap.index) {
                                for k in 0..3 {
                                    paint.color[k] += (tint.color[k] - paint.color[k]) * tint.amount;
                                    paint.glow[k] += tint.color[k] * tint.glow;
                                }
                            }
                        }
                        Mover::Legend(_) if dress.named.contains(&cap.index) => continue,
                        Mover::Print(_) if dress.tagged.contains(&cap.index) => continue,
                        Mover::Legend(_) => paint.glow = lit(key).map(|c| c * dress.finish.letters()),
                        _ => {}
                    }
                    if !matches!(mover, Mover::Key(_)) {
                        for tint in dress.tints.iter().filter(|tint| tint.index == cap.index) {
                            paint.color = paint.color.map(|c| c * (1.0 - 0.97 * tint.ink));
                            paint.glow = paint.glow.map(|c| c * (1.0 - tint.ink));
                        }
                    }
                    let [across, along] = state.tilt;
                    let lean = [along * 0.022 / cap.deep.max(1.0), 0.0, -across * 0.022 / cap.half.max(1.0)];
                    let mut place = turned(small(lean), small(cap.home));
                    place[3][1] -= depth(key);
                    mul(own, place)
                }
            };
            pieces.push(Piece {
                model: 0,
                part: *part,
                place: mul(on_board, world),
                paint,
            });
        }

        let leds: Vec<_> = body
            .caps
            .iter()
            .enumerate()
            .filter(|(key, _)| dress.lights.get(*key).is_some_and(Option::is_some))
            .map(|(key, cap)| Led {
                at: [cap.home[0] as f32, cap.home[2] as f32],
                long: cap.half > 4.0,
                color: lit(key),
            })
            .collect();
        let zoom = self.lens();
        let open = self.inside.as_mut().map(|(inside, inner)| {
            let light = taken.map_or([0.0; 3], lit);
            let models = (&*body.model, &**inner);
            let (open, names) = inside.open(models, &self.frame, &self.camera, (zoom, self.aspect), light, dress.finish);
            self.names = names;
            open
        });
        let lift = self.lift.at as f32;
        let (reach, cap_light) = dress.finish.cap_light();
        let shot = Rc::new(Shot {
            camera: self.camera.clone(),
            board: inverse(&self.frame),
            pieces,
            points: self.points(),
            soft: self.soft(dress.finish),
            power: if leds.is_empty() { 0.0 } else { 0.25 + 0.75 * dress.power },
            leds: Rc::new(leds),
            reach,
            cap_light,
            contact: [1.0 / (1.0 + (lift * 0.45).powi(2)), 1.0 + lift * 0.03, self.yaw.at as f32],
            open,
        });
        self.shot = Some((shot.clone(), dress));
        shot
    }

    /// The model of what is inside a key, while one is open.
    pub fn inner(&self) -> Option<Rc<Model>> {
        self.inside.as_ref().map(|(_, inner)| inner.clone())
    }

    fn soft(&self, finish: Finish) -> Vec<Soft> {
        let color = |material| finish.color(material, None).expect("in the list");
        let plain = Paint {
            kind: Kind::Plain,
            color: [0.0; 3],
            roughness: 0.6,
            metal: 0.0,
            glow: [0.0; 3],
            spill: [0.0; 3],
            shade: 1.0,
            relief: 0.0,
            lift: 0.0,
            casts: true,
        };
        let cloth = Paint {
            kind: Kind::Cloth,
            color: color("strap"),
            roughness: 0.62,
            relief: 0.006,
            // The soft edge of its threads.
            spill: light(if finish == Finish::White { 0xFFFFFF } else { 0x1E1E20 }).map(|c| c * 0.5),
            ..plain
        };
        let cord = Paint {
            kind: Kind::Cord,
            color: color("cable"),
            ..plain
        };
        let logo = Paint {
            color: color("strap_logo"),
            roughness: 0.5,
            lift: INK,
            casts: false,
            ..plain
        };
        let [one, two, three] = self.body.soft.clone();
        [(one, cloth), (two, cord), (three, logo)]
            .map(|(triangles, paint)| Soft { triangles, paint })
            .into()
    }

    /// A place on one of the rails of the strap. Past the ends it is inside the clip, in the upper or the lower side.
    fn rail(&self, row: i32, side: usize, up: At) -> At {
        let fabric = &self.strap.body.at;
        let rows = physics::ROWS as i32;
        if row > 0 && row < rows {
            return fabric[row as usize * 2 + side];
        }
        let past = if row <= 0 { -row } else { row - rows };
        let (edge, bar) = (fabric[side], fabric[rows as usize * 2 + side]);
        let into = add(edge, unit(sub(bar, edge)), past as f64 * physics::ROW);
        add(into, up, if row <= 0 { 0.062 } else { -0.062 })
    }

    /// The middle of the strap at a row, where its width goes, and where it faces.
    fn ribbon(&self, row: f64, up: At) -> [At; 3] {
        let whole = row.floor();
        let at = |t: f64| [0, 1].map(|side| curve([-1, 0, 1, 2].map(|k| self.rail(whole as i32 + k, side, up)), t));
        let [left, right] = at(row - whole);
        let [ahead, along] = at(row - whole + 0.05);
        let across = unit(sub(left, right));
        let way = unit(sub(add(ahead, along, 1.0), add(left, right, 1.0)));
        [add(left, sub(right, left), 0.5), across, unit(cross(across, way))]
    }

    /// The corners of the strap, of the cable and of the drawing on the strap.
    fn points(&self) -> Vec<Point> {
        // The cut of the ribbon: across, thickness, and where it faces.
        const CUT: [[f64; 4]; CLOTH[1]] = [
            [1.0, -0.55, 1.0, 0.0],
            [1.0, 0.55, 1.0, 0.0],
            [0.985, 1.0, 0.3, 1.0],
            [0.0, 1.0, 0.0, 1.0],
            [-0.985, 1.0, -0.3, 1.0],
            [-1.0, 0.55, -1.0, 0.0],
            [-1.0, -0.55, -1.0, 0.0],
            [-0.985, -1.0, -0.3, -1.0],
            [0.0, -1.0, 0.0, -1.0],
            [0.985, -1.0, 0.3, -1.0],
        ];
        const EDGE: f64 = 0.05;
        let up = self.strap.up(&self.frame);
        let mut points = Vec::with_capacity(CLOTH[0] * CLOTH[1] + CORD[0] * CORD[1] + self.body.logo.len());
        for row in 0..CLOTH[0] {
            let [middle, across, out] = self.ribbon(row as f64 / 3.0 - 1.0, up);
            let mix = |x: f64, y: f64| add(across.map(|k| k * x), out, y);
            for [x, y, nx, ny] in CUT {
                let wide = x * physics::WIDTH / 2.0;
                points.push(Point {
                    at: small(add(middle, mix(wide, y * EDGE), 1.0)),
                    normal: small(unit(mix(nx, ny))),
                    cloth: [wide as f32, (row as f64 * physics::ROW / 3.0) as f32],
                });
            }
        }

        let cable = &self.cable.body.at;
        let near = |i: i32| cable[i.clamp(0, physics::LENGTHS as i32 - 1) as usize];
        let mut out = [0.0, 1.0, 0.0];
        for row in 0..CORD[0] {
            let first = (row / 3).min(physics::LENGTHS - 2);
            let (t, ends) = (row as f64 / 3.0 - first as f64, [-1, 0, 1, 2].map(|k| near(first as i32 + k)));
            let middle = curve(ends, t);
            let way = unit(sub(curve(ends, t + 0.05), middle));
            out = unit(add(out, way, -dot(out, way)));
            let across = cross(way, out);
            let gone = ((row as f64 / CORD[0] as f64 - 0.3) / 0.42).clamp(0.0, 1.0);
            let shown = 1.0 - gone * gone * (3.0 - 2.0 * gone); // it vanishes into the distance
            for side in 0..CORD[1] {
                let (sin, cos) = (side as f64 / CORD[1] as f64 * std::f64::consts::TAU).sin_cos();
                let normal = add(out.map(|k| k * cos), across, sin);
                points.push(Point {
                    at: small(add(middle, normal, physics::RADIUS)),
                    normal: small(normal),
                    cloth: [shown as f32, 0.0],
                });
            }
        }

        // It is printed on the upper layer, this far from the clip.
        for [x, _, z] in &self.body.logo {
            let [middle, across, out] = self.ribbon((6.6 - *x as f64) / physics::ROW, up);
            points.push(Point {
                at: small(add(add(middle, across, -*z as f64), out, 0.0535)),
                normal: small(out),
                cloth: [0.0; 2],
            });
        }
        points
    }
}

/// A smooth line through four points (Catmull-Rom): from the second, at 0, to the third, at 1.
fn curve([a, b, c, d]: [At; 4], t: f64) -> At {
    std::array::from_fn(|k| {
        let bend = 2.0 * a[k] - 5.0 * b[k] + 4.0 * c[k] - d[k] + t * (3.0 * (b[k] - c[k]) + d[k] - a[k]);
        b[k] + 0.5 * t * (c[k] - a[k] + t * bend)
    })
}

/// From the world to the keyboard.
fn inverse(frame: &Frame) -> Matrix {
    let [x, y, z] = frame.axes.map(small);
    let back = small(frame.axes.map(|axis| -dot(axis, frame.at)));
    [
        [x[0], y[0], z[0], 0.0],
        [x[1], y[1], z[1], 0.0],
        [x[2], y[2], z[2], 0.0],
        [back[0], back[1], back[2], 1.0],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs until it stops, and gives how many seconds it took.
    fn settle(board: &mut Board) -> f64 {
        let (mut now, aspect) = (0.0, 2.6);
        while board.advance(now, aspect) {
            now += 1.0 / 60.0;
            assert!(now < 30.0);
        }
        now
    }

    #[test]
    fn the_whole_model_is_drawn() {
        let body = Body::new();
        assert_eq!((body.caps.len(), body.model.count()), (69, 489));
        assert_eq!(body.parts.len(), 489 - 1); // the drawing that bends
        for name in [
            "switch_17",
            "stem_17",
            "spring_17",
            "tube_17",
            "pcb",
            "foam",
            "foot_left",
            "clip",
            "plug",
            "label_code_BL01",
        ] {
            let part = body.model.part(name).unwrap();
            assert!(body.parts.iter().any(|(known, ..)| *known == part), "{name}");
        }
        assert_eq!(body.caps.iter().filter(|cap| cap.half > 4.0).count(), 1);
    }

    #[test]
    fn it_lands_stops_and_then_nothing_is_drawn() {
        let mut board = Board::new(Rc::new(Body::new()), 0, 2.6);
        let time = settle(&mut board);
        assert!(time > 0.5, "{time}");
        assert!((board.frame.at[1] - HEIGHT).abs() < 1e-3);
        let shot = board.shot(Dress::default());
        assert!(!board.advance(100.0, 2.6));
        assert!(Rc::ptr_eq(&shot, &board.shot(Dress::default())));
        assert!(!Rc::ptr_eq(
            &shot,
            &board.shot(Dress {
                power: 0.5,
                ..Default::default()
            })
        ));
    }

    #[test]
    fn in_the_air_it_sways_slowly_and_then_stops() {
        let mut board = Board::new(Rc::new(Body::new()), 0, 2.6);
        settle(&mut board);
        board.pick_up();
        board.goal[1] = 1.5;
        board.wake();
        let (mut calm, mut first) = (0, None);
        let end = (0..).find(|frame| {
            let time = 200.0 + *frame as f64 / 60.0;
            let goes = board.advance(time, 2.6);
            if board.calm() {
                calm += 1;
                first.get_or_insert(*frame);
            }
            !goes || *frame > 60 * 40
        });
        // Every picture while it turns, fewer once it only sways.
        assert!((20..240).contains(&first.unwrap()), "{first:?}");
        assert!(calm > 60 * 12, "{calm}");
        assert!(end.unwrap() < 60 * 30, "{end:?}");
    }

    #[test]
    fn every_key_is_found_where_it_is_seen() {
        let mut board = Board::new(Rc::new(Body::new()), 0, 2.6);
        settle(&mut board);
        for (key, cap) in board.body.caps.iter().enumerate() {
            let at = board.on_top(cap.index, 0.0, 0.0).unwrap();
            assert!(at.iter().all(|k| (0.02..0.98).contains(k)), "{}: {at:?}", cap.index);
            assert_eq!(board.hit(at).map(|(found, _)| found), Some(Found::Key(key)));
        }
    }

    #[test]
    fn a_key_opens_in_twelve_layers_and_goes_back() {
        let mut board = Board::new(Rc::new(Body::new()), 0, 2.6);
        settle(&mut board);
        let all = board.shot(Dress::default()).pieces.len();
        board.take_apart(17);
        for frame in 0..180 {
            board.advance(200.0 + frame as f64 / 60.0, 2.6);
            board.shot(Dress::default());
        }
        let shot = board.shot(Dress::default());
        assert_eq!(board.names.len(), 12);
        // The keycap, its letter and the 17 pieces from under it.
        assert_eq!(shot.open.as_ref().unwrap().pieces.len(), 19);
        assert_eq!(shot.pieces.len(), all - 6);
        for name in &board.names {
            assert!((0.0..1.0).contains(&name.x) && name.top > 0.0 && name.low < 1.0, "{}", name.text);
        }
        board.put_back();
        assert!((0..300).any(|frame| {
            board.advance(210.0 + frame as f64 / 60.0, 2.6);
            board.inside.is_none()
        }));
        assert_eq!(board.shot(Dress::default()).pieces.len(), all);
    }
}
