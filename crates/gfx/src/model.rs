//! A device read from a .glb file: quantized positions and normals, one color for each part.
use serde::Deserialize;

use crate::view::{Camera, Vec3, cross, dot, sub, unit};

/// Triangles that share a box, so finding what is under the pointer skips almost all of them.
const GROUP: usize = 64;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct File {
    nodes: Vec<Node>,
    meshes: Vec<Mesh>,
    accessors: Vec<Accessor>,
    buffer_views: Vec<Slice>,
    materials: Vec<Material>,
}

#[derive(Deserialize)]
struct Node {
    name: String,
    mesh: Option<usize>,
    #[serde(default)]
    translation: Vec3,
    #[serde(default = "same")]
    scale: Vec3,
}

fn same() -> Vec3 {
    [1.0; 3]
}

#[derive(Deserialize)]
struct Mesh {
    primitives: [Primitive; 1],
}

#[derive(Deserialize)]
struct Primitive {
    attributes: Attributes,
    indices: usize,
    material: usize,
}

#[derive(Deserialize)]
#[serde(rename_all = "UPPERCASE")]
struct Attributes {
    position: usize,
    normal: usize,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Accessor {
    buffer_view: usize,
    count: usize,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Slice {
    #[serde(default)]
    byte_offset: usize,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Material {
    pub name: String,
    #[serde(rename = "pbrMetallicRoughness")]
    pub surface: Surface,
    #[serde(default)]
    pub emissive_factor: Vec3,
    #[serde(default)]
    pub extras: Extras,
}

/// What the format has no name for.
#[derive(Clone, Default, Deserialize)]
pub(crate) struct Extras {
    /// Relief of the plastic: 0 is smooth, 1 has rows of dots, 2 is like leather.
    pub skin: f32,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Surface {
    pub base_color_factor: [f32; 4],
    pub roughness_factor: f32,
    pub metallic_factor: f32,
}

pub(crate) struct Part {
    name: String,
    pub material: Material,
    /// Where it stands, and its size.
    pub place: Vec3,
    pub scale: f32,
    // Offsets in the data, in bytes.
    pub positions: usize,
    pub normals: usize,
    pub indices: usize,
    pub count: usize,
    /// Smallest and largest corner of each group of triangles.
    groups: Vec<[Vec3; 2]>,
}

pub struct Model {
    pub(crate) data: &'static [u8],
    pub(crate) parts: Vec<Part>,
    points: Vec<(String, Vec3)>,
    /// Half of its height, which it turns around.
    pub middle: f32,
}

impl Model {
    /// `None` if the file is not a model this module understands.
    pub fn new(file: &'static [u8]) -> Option<Self> {
        let size = u32::from_le_bytes(file.get(12..16)?.try_into().ok()?) as usize;
        let about: File = serde_json::from_slice(file.get(20..20 + size)?).ok()?;
        let data = file.get(28 + size..)?;
        let mut model = Self {
            data,
            parts: Vec::new(),
            points: Vec::new(),
            middle: 0.0,
        };
        for node in about.nodes {
            let Some(mesh) = node.mesh else {
                model.points.push((node.name, node.translation));
                continue;
            };
            let shape = &about.meshes.get(mesh)?.primitives[0];
            let find = |accessor: usize| {
                let accessor = about.accessors.get(accessor)?;
                Some((about.buffer_views.get(accessor.buffer_view)?.byte_offset, accessor.count))
            };
            let (indices, count) = find(shape.indices)?;
            let mut part = Part {
                name: node.name,
                material: about.materials.get(shape.material)?.clone(),
                place: node.translation,
                scale: node.scale[0],
                positions: find(shape.attributes.position)?.0,
                normals: find(shape.attributes.normal)?.0,
                indices,
                count,
                groups: Vec::with_capacity(count.div_ceil(GROUP * 3)),
            };
            for first in (0..count).step_by(GROUP * 3) {
                let mut corners = [[f32::MAX; 3], [f32::MIN; 3]];
                for i in first..(first + GROUP * 3).min(count) {
                    let p = part.corner(data, i);
                    corners = [
                        std::array::from_fn(|k| corners[0][k].min(p[k])),
                        std::array::from_fn(|k| corners[1][k].max(p[k])),
                    ];
                }
                model.middle = model.middle.max(corners[1][1] / 2.0);
                part.groups.push(corners);
            }
            model.parts.push(part);
        }
        Some(model)
    }

    pub fn count(&self) -> usize {
        self.parts.len()
    }

    pub fn name(&self, part: usize) -> &str {
        &self.parts[part].name
    }

    pub fn part(&self, name: &str) -> Option<usize> {
        self.parts.iter().position(|part| part.name == name)
    }

    /// Every part with a name that begins like this.
    pub fn parts(&self, start: &str) -> impl Iterator<Item = usize> {
        let named = self.parts.iter().enumerate().filter(move |(_, part)| part.name.starts_with(start));
        named.map(|(index, _)| index)
    }

    /// Where the file puts a part.
    pub fn place(&self, part: usize) -> Vec3 {
        self.parts[part].place
    }

    /// The smallest and the largest corner of a part.
    pub fn corners(&self, part: usize) -> [Vec3; 2] {
        let start = [[f32::MAX; 3], [f32::MIN; 3]];
        self.parts[part].groups.iter().fold(start, |[low, high], [a, b]| {
            [
                std::array::from_fn(|k| low[k].min(a[k])),
                std::array::from_fn(|k| high[k].max(b[k])),
            ]
        })
    }

    /// A place marked in the file.
    pub fn point(&self, name: &str) -> Option<Vec3> {
        self.points.iter().find(|(known, _)| known == name).map(|&(_, at)| at)
    }

    /// Name, color, roughness and metal of what a part is made of.
    pub fn material(&self, part: usize) -> (&str, Vec3, f32, f32) {
        let Material { name, surface, .. } = &self.parts[part].material;
        let [r, g, b, _] = surface.base_color_factor;
        (name, [r, g, b], surface.roughness_factor, surface.metallic_factor)
    }

    /// How much bigger a part is than in the file.
    pub fn size(&self, part: usize) -> f32 {
        self.parts[part].scale
    }

    /// Parts with the same number have the same shape, in different places.
    pub fn shape_id(&self, part: usize) -> usize {
        self.parts[part].positions
    }

    /// The corners of a part, and which of them make each triangle.
    pub fn shape(&self, part: usize) -> (Vec<Vec3>, Vec<u16>) {
        let part = &self.parts[part];
        let number = |at: usize| u16::from_le_bytes([self.data[at], self.data[at + 1]]);
        let triangles: Vec<_> = (0..part.count).map(|i| number(part.indices + i * 2)).collect();
        let last = triangles.iter().max().map_or(0, |last| *last as usize + 1);
        ((0..last).map(|vertex| part.vertex(self.data, vertex)).collect(), triangles)
    }

    /// The part at a place of the picture.
    pub fn pick(&self, camera: &Camera, at: [f32; 2]) -> Option<usize> {
        let (eye, ahead) = camera.ray(at);
        self.hit(eye, ahead, f32::MAX, |_| true).map(|(part, _)| part)
    }

    /// If other parts are in front of this point, which belongs to `part`.
    pub fn covers(&self, camera: &Camera, point: Vec3, part: usize) -> bool {
        let eye = camera.eye_inside();
        let way = sub(point, eye);
        self.hit(eye, unit(way), dot(way, way).sqrt() - 0.7, |_| true)
            .is_some_and(|(found, _)| found != part)
    }

    /// The first of the wanted parts on the way, up to a distance, and how far it is.
    pub fn hit(&self, eye: Vec3, ahead: Vec3, reach: f32, wanted: impl Fn(usize) -> bool) -> Option<(usize, f32)> {
        let mut first: Option<(usize, f32)> = None;
        let inverse = ahead.map(|x| 1.0 / x);
        for (index, part) in self.parts.iter().enumerate().filter(|(index, _)| wanted(*index)) {
            for (group, [low, high]) in part.groups.iter().enumerate() {
                let limit = first.map_or(reach, |(_, distance)| distance);
                let (mut near, mut far) = (0.0f32, limit);
                for k in 0..3 {
                    let (a, b) = ((low[k] - eye[k]) * inverse[k], (high[k] - eye[k]) * inverse[k]);
                    near = near.max(a.min(b));
                    far = far.min(a.max(b));
                }
                if near > far {
                    continue;
                }
                let start = group * GROUP * 3;
                for i in (start..(start + GROUP * 3).min(part.count)).step_by(3) {
                    let corners = [0, 1, 2].map(|k| part.corner(self.data, i + k));
                    if let Some(distance) = crossing(eye, ahead, corners)
                        && distance < first.map_or(reach, |(_, best)| best)
                    {
                        first = Some((index, distance));
                    }
                }
            }
        }
        first
    }
}

impl Part {
    /// One corner of a triangle, in model coordinates.
    fn corner(&self, data: &[u8], index: usize) -> Vec3 {
        let at = self.indices + index * 2;
        self.vertex(data, u16::from_le_bytes([data[at], data[at + 1]]) as usize)
    }

    fn vertex(&self, data: &[u8], vertex: usize) -> Vec3 {
        std::array::from_fn(|k| {
            let at = self.positions + vertex * 8 + k * 2;
            let packed = i16::from_le_bytes([data[at], data[at + 1]]);
            self.place[k] + self.scale * (packed as f32 / 32767.0).max(-1.0)
        })
    }
}

/// Where a line crosses a triangle, if it does (Möller-Trumbore).
pub fn crossing(eye: Vec3, ahead: Vec3, [a, b, c]: [Vec3; 3]) -> Option<f32> {
    let (ab, ac, from) = (sub(b, a), sub(c, a), sub(eye, a));
    let p = cross(ahead, ac);
    let size = dot(ab, p);
    if size.abs() < 1e-9 {
        return None;
    }
    let u = dot(from, p) / size;
    let q = cross(from, ab);
    let v = dot(ahead, q) / size;
    let distance = dot(ac, q) / size;
    (u >= 0.0 && v >= 0.0 && u + v <= 1.0 && distance > 0.0).then_some(distance)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::View;

    const ABOVE: View = View {
        azimuth: -0.3,
        polar: 0.5,
        distance: 46.0,
        turn: 0.0,
    };

    fn mouse() -> Model {
        Model::new(include_bytes!("../../app/models/mouse.glb")).unwrap()
    }

    #[test]
    fn the_part_under_a_marked_point_is_found() {
        let model = mouse();
        assert!((model.middle - 2.13).abs() < 0.03, "{}", model.middle);
        let under = View { turn: 1.0, ..ABOVE };
        let side = View {
            azimuth: -1.12,
            polar: 1.02,
            ..ABOVE
        };
        for (point, name, view) in [
            ("anchor_0", "button_left", ABOVE),
            ("anchor_1", "button_right", ABOVE),
            ("anchor_4", "button_side_back", side),
            ("anchor_5", "button_dpi", under),
        ] {
            let camera = Camera::new(&view, model.middle, 1.4);
            let point = model.point(point).unwrap();
            let part = model.part(name);
            assert_eq!(model.pick(&camera, camera.project(point)), part, "{name}");
            assert!(!model.covers(&camera, point, part.unwrap()), "{name}");
        }
    }

    #[test]
    fn the_button_underneath_is_hidden_until_the_mouse_turns_over() {
        let model = mouse();
        let camera = Camera::new(&ABOVE, model.middle, 1.4);
        assert!(model.covers(&camera, model.point("anchor_5").unwrap(), model.part("button_dpi").unwrap()));
        assert_eq!(model.pick(&camera, [0.01, 0.01]), None);
    }

    #[test]
    fn the_controller_has_a_part_for_each_control_and_light() {
        let model = Model::new(include_bytes!("../../app/models/controller.glb")).unwrap();
        for name in [
            "button_y",
            "button_x",
            "button_a",
            "button_b",
            "button_ps",
            "button_share",
            "button_options",
            "dpad_up",
            "dpad_down",
            "dpad_left",
            "dpad_right",
            "stick_left",
            "stick_right",
            "bumper_left",
            "bumper_right",
            "trigger_left",
            "trigger_right",
            "touchpad",
            "light",
            "light_pad",
        ] {
            assert!(model.part(name).is_some(), "{name}");
        }
        let place = |name| model.corners(model.part(name).unwrap())[0];
        assert!(place("button_y")[2] < place("button_a")[2]); // Y is farther from the hands
        assert!(place("button_x")[0] < place("button_b")[0]);
    }

    #[test]
    fn the_headphones_have_a_part_for_each_side_and_control() {
        let model = Model::new(include_bytes!("../../app/models/headphones.glb")).unwrap();
        for name in ["core", "cover", "pad", "anc", "volume", "symbols", "sides", "foil0", "foil7"] {
            assert!(model.part(name).is_some(), "{name}");
        }
        for name in ["arm", "fork", "shell", "face", "ring", "cushion", "cloth"] {
            let [left, right] = ["left", "right"].map(|side| {
                let [low, high] = model.corners(model.part(&format!("{name}_{side}")).expect(name));
                (low[0] + high[0]) / 2.0
            });
            assert!(left < -2.0 && right > 2.0, "{name}: {left} {right}"); // Seen as worn, from behind
        }
        assert!((model.middle - 9.88).abs() < 0.03, "{}", model.middle);
    }

    #[test]
    fn the_earbuds_come_out_of_an_open_case() {
        let model = Model::new(include_bytes!("../../app/models/earbuds.glb")).unwrap();
        let corners = |name: &str| model.corners(model.part(name).expect(name));
        // The name of every part begins with what it moves with
        for name in [
            "case",
            "case_tray",
            "case_wells",
            "case_logo",
            "led",
            "lid",
            "lid_rim",
            "lid_inner",
            "lid_wall",
            "lid_domes",
        ] {
            corners(name);
        }
        let hinge = model.point("hinge").unwrap();
        for (side, sign) in [("left", -1.0), ("right", 1.0)] {
            for name in ["", "_tip", "_dark", "_metal", "_mesh", "_vent"] {
                let [low, high] = corners(&format!("{side}{name}"));
                assert!(low[0] * sign > 0.0 && high[0] * sign > 0.0, "{side}{name}"); // Each one on its side
                assert!(low[1] > hinge[1], "{side}{name}"); // Above the case
            }
            let [low, high] = corners(side);
            let home = model.point(&format!("{side}_home")).unwrap();
            let middle: Vec3 = std::array::from_fn(|k| (low[k] + high[k]) / 2.0);
            assert!((middle[0] - home[0]).abs() < 0.01 && (middle[2] - home[2]).abs() < 0.01, "{side}"); // They go straight down
            assert!((middle[1] - home[1] - 2.81).abs() < 0.01, "{side}: {middle:?} {home:?}");
        }
        assert!(corners("lid")[0][2] < corners("case")[0][2]); // Open, behind the case
        assert!((model.middle - 3.38).abs() < 0.03, "{}", model.middle);
    }

    #[test]
    fn other_files_are_refused() {
        assert!(Model::new(b"").is_none());
        assert!(Model::new(&[0; 64]).is_none());
    }
}
