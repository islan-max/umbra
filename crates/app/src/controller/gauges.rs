//! The gauges around the controller.
use std::collections::VecDeque;
use std::time::{Duration, Instant};

use egui::{Align2, Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Ui, pos2, vec2};
use umbra_controller::check::{EDGE, GRID, Stick};
use umbra_controller::protocol::PAD;

use crate::theme::*;
use crate::widgets::tint;

/// How each thing that has to be tested is called on the screen.
const NAMES: [(&str, &str); 24] = [
    ("triangle", "Y"),
    ("square", "X"),
    ("cross", "A"),
    ("circle", "B"),
    ("up", "Cima"),
    ("right", "Direita"),
    ("down", "Baixo"),
    ("left", "Esquerda"),
    ("l1", "L1"),
    ("r1", "R1"),
    ("l2", "L2"),
    ("r2", "R2"),
    ("l2-travel", "L2 até o fundo"),
    ("r2-travel", "R2 até o fundo"),
    ("l3", "Clique do analógico esquerdo"),
    ("r3", "Clique do analógico direito"),
    ("left-stick", "Volta do analógico esquerdo"),
    ("right-stick", "Volta do analógico direito"),
    ("share", "Share"),
    ("options", "Options"),
    ("ps", "Botão do meio"),
    ("pad", "Clique do touchpad"),
    ("touch", "Touchpad inteiro"),
    ("two-fingers", "Dois dedos no touchpad"),
];

pub fn trigger(ui: &Ui, bar: Rect, name: &str, value: u8) {
    let p = ui.painter();
    let part = value as f32 / 255.0;
    p.rect(bar, 6, CARD, Stroke::new(1.0, BORDER), StrokeKind::Inside);
    let inside = bar.shrink(3.0);
    if value > 0 {
        p.rect_filled(inside.with_min_y(inside.bottom() - inside.height() * part), 4, tint(ui));
    }
    p.text(
        bar.center_top() - vec2(0.0, 14.0),
        Align2::CENTER_CENTER,
        name,
        semibold(13.0),
        TEXT,
    );
    let about = format!("{:.0}%", part * 100.0);
    p.text(bar.center_bottom() + vec2(0.0, 14.0), Align2::CENTER_CENTER, about, text(12.5), DIM);
}

/// Where the stick is, with a green line along the edge it already reached.
pub fn stick(ui: &Ui, middle: Pos2, name: &str, [x, y]: [f32; 2], check: &Stick) {
    let (p, radius) = (ui.painter(), 46.0);
    p.circle(middle, radius, CARD, Stroke::new(1.0, BORDER));
    p.hline(middle.x - radius..=middle.x + radius, middle.y, Stroke::new(1.0, LINE));
    p.vline(middle.x, middle.y - radius..=middle.y + radius, Stroke::new(1.0, LINE));
    let step = std::f32::consts::TAU / check.reach.len() as f32;
    for (side, _) in check.reach.iter().enumerate().filter(|(_, far)| **far >= EDGE) {
        let arc = [-0.5, 0.0, 0.5].map(|part| middle + egui::Vec2::angled((side as f32 + part) * step) * (radius - 1.0));
        p.add(Shape::line(arc.into(), Stroke::new(3.0, GREEN)));
    }
    // A square that holds the corners would leave the circle.
    let away = vec2(x, y);
    let away = away / away.length().max(1.0) * (radius - 9.0);
    let moved = away.length() > 1.0;
    if moved {
        p.line_segment([middle, middle + away], Stroke::new(2.0, tint(ui).gamma_multiply(0.5)));
    }
    p.circle_filled(middle + away, 7.0, if moved { tint(ui) } else { DIM });
    p.text(middle + vec2(0.0, 62.0), Align2::CENTER_CENTER, name, semibold(12.5), TEXT);
    let about = match check.drift {
        Some(drift) => format!("Folga parado: {:.0}%", drift * 100.0),
        None => "Solta para medir a folga".into(),
    };
    p.text(middle + vec2(0.0, 79.0), Align2::CENTER_CENTER, about, text(12.0), DIM);
}

/// What is still to be tested, as much as there is room for.
pub fn missing(p: &Painter, area: Rect, missing: &[&str]) {
    let names: Vec<&str> = NAMES.iter().filter(|(id, _)| missing.contains(id)).map(|(_, name)| *name).collect();
    let chip = |name: &str| p.layout_no_wrap(name.into(), text(12.5), TEXT);
    let (gap, room) = (6.0, 44.0);
    let mut row = Vec::new();
    let mut wide = -gap;
    for (i, name) in names.iter().enumerate() {
        let galley = chip(name);
        let next = wide + gap + galley.size().x + 18.0;
        let last = i + 1 == names.len();
        if next + if last { 0.0 } else { gap + room } > area.width() {
            let rest = chip(&format!("+{}", names.len() - i));
            wide += gap + rest.size().x + 18.0;
            row.push(rest);
            break;
        }
        wide = next;
        row.push(galley);
    }
    let mut x = area.center().x - wide / 2.0;
    for galley in row {
        let card = Rect::from_min_size(pos2(x, area.top()), galley.size() + vec2(18.0, 9.0));
        p.rect(card, 7, CARD, Stroke::new(1.0, BORDER), StrokeKind::Inside);
        x = card.right() + gap;
        p.galley(card.center() - galley.size() / 2.0, galley, TEXT);
    }
}

/// How long the path of a finger stays.
const STAYS: Duration = Duration::from_secs(4);

struct Path {
    finger: usize,
    /// The finger is still there.
    open: bool,
    points: VecDeque<(Instant, [u16; 2])>,
}

/// The paths of the fingers on the touchpad.
#[derive(Default)]
pub struct Trace(Vec<Path>);

impl Trace {
    pub fn follow(&mut self, fingers: &[Option<[u16; 2]>; 2], now: Instant) {
        for (finger, at) in fingers.iter().enumerate() {
            let path = self.0.iter_mut().find(|path| path.open && path.finger == finger);
            match (path, *at) {
                (Some(path), Some(at)) => {
                    if path.points.back().is_none_or(|(_, last)| *last != at) {
                        path.points.push_back((now, at));
                    }
                }
                (Some(path), None) => path.open = false,
                (None, Some(at)) => self.0.push(Path {
                    finger,
                    open: true,
                    points: [(now, at)].into(),
                }),
                (None, None) => {}
            }
        }
    }

    fn forget(&mut self, now: Instant) {
        for path in &mut self.0 {
            while path.points.front().is_some_and(|(at, _)| now.duration_since(*at) >= STAYS) {
                path.points.pop_front();
            }
        }
        self.0.retain(|path| path.open || !path.points.is_empty());
    }

    /// `felt` has a bit for each part of the touchpad that was already tested.
    pub fn draw(&mut self, ui: &Ui, area: Rect, fingers: &[Option<[u16; 2]>; 2], felt: u32) {
        let now = Instant::now();
        self.forget(now);
        let p = ui.painter();
        p.rect(area, 8, CARD, Stroke::new(1.0, BORDER), StrokeKind::Inside);
        let inside = area.shrink(3.0);
        let [across, down] = GRID;
        let cell = vec2(inside.width() / across as f32, inside.height() / down as f32);
        for i in (0..across * down).filter(|i| felt >> i & 1 == 1) {
            let at = inside.min + vec2((i % across) as f32, (i / across) as f32) * cell;
            p.rect_filled(Rect::from_min_size(at, cell).shrink(1.0), 3, GREEN.gamma_multiply(0.16));
        }
        let place = |[x, y]: [u16; 2]| {
            let inside = area.shrink(8.0);
            inside.lerp_inside(vec2(x as f32 / PAD.0 as f32, y as f32 / PAD.1 as f32).min(vec2(1.0, 1.0)))
        };
        let colors: [Color32; 2] = [tint(ui), TEXT];
        for path in &self.0 {
            for (a, b) in path.points.iter().zip(path.points.iter().skip(1)) {
                let left = 1.0 - now.duration_since(b.0).as_secs_f32() / STAYS.as_secs_f32();
                let stroke = Stroke::new(3.0, colors[path.finger].gamma_multiply(left.clamp(0.0, 1.0)));
                p.line_segment([place(a.1), place(b.1)], stroke);
            }
        }
        for (finger, at) in fingers.iter().enumerate() {
            if let Some(at) = at.map(place) {
                p.circle_filled(at, 11.0, colors[finger].gamma_multiply(0.25));
                p.circle_filled(at, 5.5, colors[finger]);
            }
        }
        if self.0.iter().any(|path| !path.points.is_empty()) {
            ui.ctx().request_repaint_after(Duration::from_millis(33));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_that_can_be_missing_has_a_name() {
        let all = umbra_controller::check::Check::default().missing();
        assert_eq!(all.len(), NAMES.len());
        assert!(all.iter().all(|id| NAMES.iter().any(|(known, _)| known == id)));
    }

    #[test]
    fn each_finger_leaves_its_own_path_and_it_fades() {
        let (start, mut trace) = (Instant::now(), Trace::default());
        trace.follow(&[Some([1, 1]), None], start);
        trace.follow(&[Some([2, 2]), Some([9, 9])], start);
        trace.follow(&[None, Some([9, 9])], start);
        trace.follow(&[Some([5, 5]), None], start);
        let sizes: Vec<_> = trace.0.iter().map(|path| (path.finger, path.points.len())).collect();
        assert_eq!(sizes, [(0, 2), (1, 1), (0, 1)]);
        trace.forget(start + STAYS);
        assert_eq!(trace.0.len(), 1); // the finger that is still there
    }
}
