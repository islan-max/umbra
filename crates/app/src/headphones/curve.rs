//! The equalizer as one line to pull, with a point for each band.
use egui::{Align2, CursorIcon, Id, Mesh, Pos2, Rect, Sense, Shape, Stroke, Ui, lerp, pos2, vec2};
use umbra_headphones::protocol::{Gains, LIMIT};

use crate::theme::*;
use crate::widgets as w;

const TOP: f32 = LIMIT as f32;
/// The steps of the line between two points.
const STEPS: usize = 16;
const POINT: f32 = 7.0;

/// With the sign, and zero without one.
pub fn signed(value: i8) -> String {
    if value == 0 { "0".into() } else { format!("{value:+}") }
}

fn hertz(band: u16) -> String {
    if band < 1000 {
        return band.to_string();
    }
    let thousands = format!("{:.1}", f32::from(band) / 1000.0);
    thousands.trim_end_matches(".0").replace('.', ",") + "k"
}

/// A smooth line through all the points, that goes on at the same height before the first and after the last.
fn smooth(points: &[Pos2; 10], wide: f32) -> Vec<Pos2> {
    let at = |i: isize| {
        let near = i.clamp(0, 9);
        points[near as usize] + vec2(wide * (i - near) as f32, 0.0)
    };
    let mut line = Vec::with_capacity(11 * STEPS + 1);
    for i in -1..10 {
        let [a, b, c, d] = [-1, 0, 1, 2].map(|step| at(i + step));
        line.extend((0..STEPS).map(|step| {
            let t = step as f32 / STEPS as f32;
            let bend = (2.0 * a.y - 5.0 * b.y + 4.0 * c.y - d.y) * t + (3.0 * b.y - a.y - 3.0 * c.y + d.y) * t * t;
            pos2(lerp(b.x..=c.x, t), b.y + 0.5 * t * (c.y - a.y + bend))
        }));
    }
    // Only from half a band before the first point to half a band after the last one.
    line.drain(..STEPS / 2);
    line.truncate(10 * STEPS + 1);
    line
}

/// Gives the band and its new gain while it is held.
pub fn draw(ui: &mut Ui, area: Rect, gains: &Gains, bands: &[u16; 10]) -> Option<(usize, i8)> {
    let plot = Rect::from_min_max(area.min + vec2(34.0, 6.0), area.max - vec2(8.0, 26.0));
    let (wide, half) = (plot.width() / 10.0, plot.height() / 2.0);
    let p = ui.painter().clone();
    for (gain, name) in [(TOP, "+6"), (TOP / 2.0, ""), (0.0, "0"), (-TOP / 2.0, ""), (-TOP, "-6")] {
        let y = plot.center().y - gain / TOP * half;
        p.hline(plot.x_range(), y, Stroke::new(1.0, if gain == 0.0 { BORDER } else { LINE }));
        p.text(pos2(area.left() + 22.0, y), Align2::RIGHT_CENTER, name, text(12.0), DIM);
    }
    let mut pulled = None;
    let mut grown = [0.0; 10];
    let points: [Pos2; 10] = std::array::from_fn(|i| {
        let x = plot.left() + wide * (i as f32 + 0.5);
        let column = Rect::from_center_size(pos2(x, plot.center().y), vec2(wide, plot.height() + 2.0 * POINT));
        let response = ui.interact(column, Id::new(("band", i)), Sense::click_and_drag());
        let held = response.is_pointer_button_down_on() || response.clicked();
        let mut gain = gains[i];
        if let Some(at) = response.interact_pointer_pos().filter(|_| held) {
            gain = ((plot.center().y - at.y) / half * TOP).round().clamp(-TOP, TOP) as i8;
            pulled = Some((i, gain));
        }
        if response.hovered() || held {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
        }
        grown[i] = w::hover(ui, &response);
        let shown = ui.ctx().animate_value_with_time(response.id.with("gain"), gain.into(), 0.1);
        pos2(x, plot.center().y - shown / TOP * half)
    });

    let accent = w::tint(ui);
    let line = smooth(&points, wide);
    let mut mesh = Mesh::default();
    for at in &line {
        mesh.colored_vertex(*at, accent.gamma_multiply(0.3));
        mesh.colored_vertex(pos2(at.x, plot.bottom()), accent.gamma_multiply(0.0));
    }
    for i in 0..line.len() as u32 - 1 {
        mesh.add_triangle(2 * i, 2 * i + 1, 2 * i + 2);
        mesh.add_triangle(2 * i + 1, 2 * i + 2, 2 * i + 3);
    }
    p.add(Shape::mesh(mesh));
    p.add(Shape::line(line, Stroke::new(2.5, accent)));
    for (i, at) in points.into_iter().enumerate() {
        let gain = pulled.filter(|(band, _)| *band == i).map_or(gains[i], |(_, gain)| gain);
        p.circle_filled(at, POINT + 6.0 * grown[i], accent.gamma_multiply(0.18 * grown[i]));
        p.circle(at, POINT, SHEET, Stroke::new(2.5, accent));
        // At the very top there is only room under the point.
        let beside = if gain == LIMIT { 19.0 } else { -19.0 };
        p.text(at + vec2(0.0, beside), Align2::CENTER_CENTER, signed(gain), semibold(12.5), TEXT);
        let below = pos2(at.x, area.bottom() - 8.0);
        p.text(below, Align2::CENTER_CENTER, hertz(bands[i]), text(12.0), DIM);
    }
    pulled
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_goes_through_every_point() {
        let points: [Pos2; 10] = std::array::from_fn(|i| pos2(20.0 + 40.0 * i as f32, [30.0, 80.0, 10.0][i % 3]));
        let line = smooth(&points, 40.0);
        assert_eq!((line[0].x, line.last().unwrap().x), (0.0, 400.0));
        assert!(line.is_sorted_by(|a, b| a.x < b.x));
        for point in points {
            assert!(line.iter().any(|at| at.distance(point) < 0.01), "{point:?}");
        }
    }

    #[test]
    fn numbers_are_short() {
        assert_eq!([20, 790, 1582, 7000].map(hertz), ["20", "790", "1,6k", "7k"]);
        assert_eq!([-3, 0, 6].map(signed), ["-3", "0", "+6"]);
    }
}
