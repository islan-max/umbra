//! Which place each label takes around the mouse, so that no line crosses another from any side.
use egui::{Pos2, Vec2};

use super::BUTTONS;

const COUNT: usize = BUTTONS.len();
/// The place of the label of each button: from top to bottom, three at the left and three at the right.
pub type Places = [usize; COUNT];
/// Seen from the back, as a hand sees it.
pub const USUAL: Places = [0, 3, 4, 1, 2, 5];

/// How much longer than the shortest lines the ones on the screen can get before the labels move.
const PATIENCE: f32 = 1.25;
/// To go back to the usual places, their lines have to be almost the shortest, and this far apart.
const NEAR_BEST: f32 = 1.1;
const APART: f32 = 5.0;

fn cross(a: Vec2, b: Vec2) -> f32 {
    a.x * b.y - a.y * b.x
}

fn to_line(point: Pos2, (from, to): (Pos2, Pos2)) -> f32 {
    let along = to - from;
    let part = ((point - from).dot(along) / along.length_sq().max(f32::EPSILON)).clamp(0.0, 1.0);
    point.distance(from + along * part)
}

/// How far two lines are from each other: zero when they cross.
fn between(a: (Pos2, Pos2), b: (Pos2, Pos2)) -> f32 {
    let sides =
        |line: (Pos2, Pos2), other: (Pos2, Pos2)| cross(line.1 - line.0, other.0 - line.0) * cross(line.1 - line.0, other.1 - line.0) < 0.0;
    if sides(a, b) && sides(b, a) {
        return 0.0;
    }
    to_line(a.0, b).min(to_line(a.1, b)).min(to_line(b.0, a)).min(to_line(b.1, a))
}

/// The least distance between any two lines.
pub fn clearance(places: &Places, starts: &[Pos2; COUNT], dots: &[Pos2; COUNT]) -> f32 {
    let line = |button: usize| (starts[places[button]], dots[button]);
    let mut least = f32::INFINITY;
    for a in 0..COUNT {
        for b in 0..a {
            least = least.min(between(line(a), line(b)));
        }
    }
    least
}

/// Tries every way to fill the places, leaving the ones that are already worse than the best.
fn shortest(button: usize, so_far: f32, places: &mut Places, lengths: &[[f32; COUNT]; COUNT], best: &mut (f32, Places)) {
    if so_far >= best.0 {
        return;
    }
    if button == COUNT {
        *best = (so_far, *places);
        return;
    }
    for place in 0..COUNT {
        if !places[..button].contains(&place) {
            places[button] = place;
            shortest(button + 1, so_far + lengths[button][place], places, lengths, best);
        }
    }
}

/// `starts` is where the line of each place begins, and `dots` where each button is. The lines with the
/// least total length never cross: changing the ends of two that cross would make them shorter. The labels
/// stay where they are while that is not needed.
pub fn arrange(now: Places, starts: &[Pos2; COUNT], dots: &[Pos2; COUNT]) -> Places {
    let lengths = dots.map(|dot| starts.map(|start| dot.distance(start)));
    let total = |places: &Places| (0..COUNT).map(|button| lengths[button][places[button]]).sum::<f32>();
    let mut best = (f32::INFINITY, now);
    shortest(0, 0.0, &mut [0; COUNT], &lengths, &mut best);
    let (least, best) = best;
    let fits = |places: &Places, longer: f32, apart: f32| total(places) <= least * longer && clearance(places, starts, dots) > apart;
    if fits(&USUAL, NEAR_BEST, APART) {
        USUAL
    } else if fits(&now, PATIENCE, 0.0) {
        now
    } else {
        best
    }
}

#[cfg(test)]
mod tests {
    use egui::{Rect, vec2};
    use umbra_gfx::{Camera, Model, View};

    use super::super::{FILE, HOME, starts};
    use super::*;

    /// The picture keeps its size when the options open, and only what is left of the sheet has labels.
    fn dots(model: &Model, view: &View, labeled: Rect) -> [Pos2; COUNT] {
        let area = Rect::from_center_size(labeled.center(), sheet().size());
        let camera = Camera::new(view, model.middle, area.width() / area.height());
        std::array::from_fn(|button| {
            let [x, y] = camera.project(model.point(&format!("anchor_{button}")).unwrap());
            area.lerp_inside(vec2(x, y))
        })
    }

    fn sheet() -> Rect {
        Rect::from_min_size(Pos2::new(8.0, 104.0), vec2(968.0, 612.0))
    }

    #[test]
    fn lines_never_cross_and_labels_do_not_flicker() {
        let model = Model::new(FILE).unwrap();
        let options_open = sheet().with_max_x(676.0);
        for (area, distance) in [(sheet(), 41.0), (sheet(), 25.0), (options_open, 41.0), (options_open, 57.0)] {
            let starts = starts(area);
            let mut places = USUAL;
            let mut changes = 0;
            for (turn, polar) in [0.0, 1.0]
                .into_iter()
                .flat_map(|turn| [0.08, 0.4, 0.7, 1.0, 1.25, 1.5].map(|polar| (turn, polar)))
            {
                let at = |degrees: i32| {
                    let azimuth = (degrees as f32).to_radians();
                    dots(
                        &model,
                        &View {
                            azimuth,
                            polar,
                            distance,
                            turn,
                        },
                        area,
                    )
                };
                for degrees in 0..360 {
                    let place = || format!("{degrees} degrees, polar {polar}, turn {turn}, distance {distance}");
                    let here = at(degrees);
                    let next = arrange(places, &starts, &here);
                    assert!(clearance(&next, &starts, &here) > 0.0, "{}", place());
                    if next != places {
                        // A hand that shakes one degree back and forth keeps the labels still.
                        let back = arrange(next, &starts, &at(degrees - 1));
                        assert_eq!(arrange(back, &starts, &here), next, "{}", place());
                        changes += 1;
                    }
                    places = next;
                }
            }
            assert!(changes <= 12 * 12, "{changes}");
        }
    }

    #[test]
    fn the_usual_places_come_back_with_the_usual_view() {
        let model = Model::new(FILE).unwrap();
        let starts = starts(sheet());
        let home = dots(&model, &HOME, sheet());
        for degrees in (0..360).step_by(15) {
            let azimuth = (degrees as f32).to_radians();
            let away = arrange(USUAL, &starts, &dots(&model, &View { azimuth, ..HOME }, sheet()));
            assert_eq!(arrange(away, &starts, &home), USUAL, "{degrees} degrees");
        }
    }
}
