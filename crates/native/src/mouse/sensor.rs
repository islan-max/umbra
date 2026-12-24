//! DPI, response and rest.
use std::time::{Duration, Instant};

use egui::ecolor::{hsv_from_rgb, rgb_from_hsv};
use egui::{Align2, Color32, Mesh, Rect, Sense, Shape, Stroke, StrokeKind, Ui, pos2, vec2};

use super::buttons::part;
use super::edit::Edit;
use super::settings::{dpi_at, dpi_place};
use crate::devices::News;
use crate::theme::*;
use crate::widgets::*;

const RATES: [u32; 4] = [125, 250, 500, 1000];
/// Name, rate, click time, and minutes until each kind of sleep.
const PRESETS: [(&str, u32, u32, f64, u32); 3] = [
    ("Competitivo", 1000, 4, 15.0, 30),
    ("Dia a dia", 500, 8, 5.0, 15),
    ("Economia", 125, 10, 1.0, 5),
];

fn color(text: &str) -> Color32 {
    Color32::from_hex(text).unwrap_or(GRAY)
}

impl Edit {
    pub fn dpi_options(&mut self, ui: &mut Ui) {
        let dpi = &mut self.draft.dpi;
        let active = &mut dpi.stages[dpi.active];
        big(ui, &active.dpi.to_string(), "DPI");
        if let Some(place) = slider(ui, &format!("Nível {}", dpi.active + 1), "", dpi_place(active.dpi)) {
            active.dpi = dpi_at(place);
        }
        ui.add_space(6.0);
        for (i, stage) in dpi.stages.iter_mut().enumerate() {
            let on = i == dpi.active;
            let (area, response) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::click());
            let hot = hover(ui, &response);
            let fill = CARD_HOVER.gamma_multiply(if on { 1.0 } else { hot });
            let p = ui.painter();
            p.rect_filled(area.shrink2(vec2(0.0, 2.0)).expand2(vec2(8.0, 0.0)), 7, fill);
            let fade = if stage.on { 1.0 } else { 0.45 };
            let name = format!("Nível {}", i + 1);
            let font = if on { semibold(14.0) } else { text(14.0) };
            let at = pos2(area.left() + 30.0, area.center().y);
            p.text(at, Align2::LEFT_CENTER, name, font, TEXT.gamma_multiply(fade));

            let swatch = part(area, -4.0, 26.0);
            let center = swatch.center();
            p.circle(center, 8.0, color(&stage.color).gamma_multiply(fade), Stroke::new(1.0, GRAY));
            let id = response.id.with("color");
            if ui.interact(swatch, id, Sense::click()).clicked() {
                self.coloring = if self.coloring == Some(i) { None } else { Some(i) };
            }
            let field = part(area, area.width() - 130.0, 74.0).shrink2(vec2(0.0, 7.0));
            if number_in(ui, field, &mut stage.dpi, 50..=25000) {
                stage.dpi = dpi_at(dpi_place(stage.dpi));
            }
            if switch_in(ui, area, stage.on, !on) {
                stage.on = !stage.on;
            }
            if response.clicked() {
                (dpi.active, stage.on) = (i, true);
            }
            if self.coloring == Some(i) {
                palette(ui, &mut stage.color);
            }
        }
    }

    pub fn response_options(&mut self, ui: &mut Ui) {
        let draft = &mut self.draft;
        group(ui, "Modos prontos");
        let same = |i: usize| {
            let (_, polling, debounce, sleep, deep_sleep) = PRESETS[i];
            (draft.polling, draft.debounce, draft.sleep, draft.deep_sleep) == (polling, debounce, sleep, deep_sleep)
        };
        if let Some(i) = segments(ui, &PRESETS.map(|preset| preset.0), same) {
            (_, draft.polling, draft.debounce, draft.sleep, draft.deep_sleep) = PRESETS[i];
        }
        group(ui, "Taxa de resposta");
        if let Some(i) = segments(ui, &["125 Hz", "250 Hz", "500 Hz", "1000 Hz"], |i| draft.polling == RATES[i]) {
            draft.polling = RATES[i];
        }
        group(ui, "Clique");
        // From 4 to 50 ms, two by two.
        let place = (draft.debounce as f32 - 4.0) / 46.0;
        if let Some(place) = slider(ui, "Tempo de resposta", &format!("{} ms", draft.debounce), place) {
            draft.debounce = 4 + 2 * (place * 23.0).round() as u32;
        }
        note(ui, "Menor é mais rápido. Se der clique duplo sozinho, aumente.");
        group(ui, "Sensor");
        switch(ui, "Controle de ripple", "Suaviza tremidas em DPI alto", &mut draft.ripple);
        switch(ui, "Angle snapping", "Ajuda a traçar linhas retas", &mut draft.angle_snap);
        group(ui, "Teste real");
        self.meter.draw(ui);
    }

    pub fn power_options(&mut self, ui: &mut Ui, news: &News) {
        let draft = &mut self.draft;
        let battery = news.statuses[0].battery.map_or("–".into(), |level| level.to_string());
        big(ui, &battery, "% de bateria");
        let minutes = |time: f64| format!("{time} min").replace('.', ",");
        // From half a minute to 30, by halves; and from 1 to 60.
        let place = (draft.sleep as f32 - 0.5) / 29.5;
        if let Some(place) = slider(ui, "Dormir depois de parado", &minutes(draft.sleep), place) {
            draft.sleep = 0.5 + (place * 59.0).round() as f64 / 2.0;
        }
        let place = (draft.deep_sleep as f32 - 1.0) / 59.0;
        if let Some(place) = slider(ui, "Sono profundo", &minutes(draft.deep_sleep.into()), place) {
            draft.deep_sleep = 1 + (place * 59.0).round() as u32;
        }
        note(ui, "No sono profundo o mouse só volta com um clique.");
        group(ui, "Dock");
        note(ui, "O LED da dock não passa pelo computador: troque a cor no botão dela.");
    }
}

fn big(ui: &mut Ui, number: &str, unit: &str) {
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 56.0), Sense::hover());
    let p = ui.painter();
    let shown = p.text(area.left_center(), Align2::LEFT_CENTER, number, semibold(36.0), TEXT);
    let at = pos2(shown.right() + 8.0, area.center().y + 8.0);
    p.text(at, Align2::LEFT_CENTER, unit, text(13.5), DIM);
}

/// A square with the shades of a color, and a bar with all of them.
fn palette(ui: &mut Ui, chosen: &mut String) {
    let bytes = color(chosen).to_array();
    let known = hsv_from_rgb([0, 1, 2].map(|i| bytes[i] as f32 / 255.0));
    // Black and gray have no hue of their own, so the last one stays.
    let id = ui.id().with("hue");
    let kept: f32 = ui.data(|data| data.get_temp(id)).unwrap_or(known.0);
    let (mut hue, mut shade, mut light) = (if known.1 * known.2 > 0.0 { known.0 } else { kept }, known.1, known.2);
    if (hue - kept).abs() < 0.02 || (hue - kept).abs() > 0.98 {
        hue = kept; // eight bits do not hold the exact place of the bar
    }
    let paint = |h: f32, s: f32, v: f32| {
        let [r, g, b] = rgb_from_hsv((h, s, v)).map(|part| (part * 255.0).round() as u8);
        Color32::from_rgb(r, g, b)
    };
    let held = |response: &egui::Response| response.interact_pointer_pos().filter(|_| response.is_pointer_button_down_on());
    let across = |x: f32, area: Rect| ((x - area.left()) / area.width()).clamp(0.0, 1.0);
    let mut changed = false;

    let (space, _) = ui.allocate_exact_size(vec2(ui.available_width(), 132.0), Sense::hover());
    let square = Rect::from_min_size(space.min + vec2(0.0, 4.0), vec2(space.width(), 96.0));
    let bar = Rect::from_min_size(pos2(space.left(), square.bottom() + 10.0), vec2(space.width(), 12.0));
    if let Some(at) = held(&ui.interact(square, id.with("square"), Sense::click_and_drag())) {
        shade = across(at.x, square);
        light = 1.0 - ((at.y - square.top()) / square.height()).clamp(0.0, 1.0);
        changed = true;
    }
    if let Some(at) = held(&ui.interact(bar.expand(4.0), id.with("bar"), Sense::click_and_drag())) {
        hue = across(at.x, bar);
        changed = true;
    }
    if changed {
        let [r, g, b, _] = paint(hue, shade, light).to_array();
        *chosen = format!("#{r:02x}{g:02x}{b:02x}");
    }
    ui.data_mut(|data| data.insert_temp(id, hue));

    let p = ui.painter();
    let none = Color32::TRANSPARENT;
    gradient(
        p,
        square,
        [Color32::WHITE, paint(hue, 1.0, 1.0), Color32::WHITE, paint(hue, 1.0, 1.0)],
    );
    gradient(p, square, [none, none, Color32::BLACK, Color32::BLACK]);
    for i in 0..6 {
        let piece = part(bar, bar.width() / 6.0 * i as f32, bar.width() / 6.0);
        let (from, to) = (paint(i as f32 / 6.0, 1.0, 1.0), paint((i + 1) as f32 / 6.0, 1.0, 1.0));
        gradient(p, piece, [from, to, from, to]);
    }
    for (area, radius) in [(square, 7), (bar, 6)] {
        // Rounds the corners by covering them with the color of the sheet.
        p.rect_stroke(area.expand(3.0), radius + 3, Stroke::new(3.0, SHEET), StrokeKind::Inside);
    }
    let ring = Stroke::new(2.0, Color32::WHITE);
    let at = square.lerp_inside(vec2(shade, 1.0 - light));
    p.circle(at, 6.0, paint(hue, shade, light), ring);
    p.circle(bar.lerp_inside(vec2(hue, 0.5)), 7.0, paint(hue, 1.0, 1.0), ring);
}

/// The colors of the four corners: top left and right, bottom left and right.
fn gradient(p: &egui::Painter, area: Rect, colors: [Color32; 4]) {
    let mut mesh = Mesh::default();
    let corners = [area.left_top(), area.right_top(), area.left_bottom(), area.right_bottom()];
    for (at, color) in corners.into_iter().zip(colors) {
        mesh.colored_vertex(at, color);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 2, 3);
    p.add(Shape::mesh(mesh));
}

/// Counts how many times a second the mouse really talks to the computer.
#[derive(Default)]
pub struct Meter {
    /// The pointer is over the test, so the messages of the mouse are wanted.
    pub on: bool,
    heard: Vec<Instant>,
    shown: Option<(Instant, u32)>,
}

impl Meter {
    pub fn hear(&mut self, at: Instant) {
        if self.heard.len() == 1024 {
            self.heard.drain(..512);
        }
        self.heard.push(at);
    }

    /// Only the time in which the mouse was moving counts.
    fn rate(&self) -> Option<u32> {
        let gaps = self.heard.windows(2).map(|two| two[1] - two[0]);
        let moving = gaps.filter(|gap| *gap < Duration::from_millis(40));
        let (count, time) = moving.fold((0, Duration::ZERO), |(count, time), gap| (count + 1, time + gap));
        (time > Duration::from_millis(150)).then(|| (count as f64 / time.as_secs_f64()).round() as u32)
    }

    fn draw(&mut self, ui: &mut Ui) {
        let (area, response) = ui.allocate_exact_size(vec2(ui.available_width(), 104.0), Sense::hover());
        let on = response.contains_pointer();
        if on && !self.on {
            self.heard.clear();
        }
        self.on = on;
        let now = Instant::now();
        let every = Duration::from_millis(250);
        if on {
            ui.ctx().request_repaint_after(every);
            if self.shown.is_none_or(|(at, _)| now - at >= every)
                && let Some(rate) = self.rate()
            {
                self.shown = Some((now, rate));
            }
        }
        let border = if on { tint(ui) } else { BORDER };
        let p = ui.painter();
        p.rect(area, 10, CARD, Stroke::new(1.0, border), StrokeKind::Inside);
        let rate = self.shown.map_or(0, |(_, rate)| rate);
        let middle = area.center();
        p.text(
            middle - vec2(0.0, 12.0),
            Align2::CENTER_CENTER,
            format!("{rate} Hz"),
            semibold(26.0),
            TEXT,
        );
        let about = "Faça círculos rápidos aqui dentro";
        p.text(middle + vec2(0.0, 18.0), Align2::CENTER_CENTER, about, text(12.5), DIM);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rate_ignores_the_time_the_mouse_was_still() {
        let mut meter = Meter::default();
        let start = Instant::now();
        // Two seconds at 1000 Hz, with a pause of one second in the middle, arriving in bunches of eight.
        for i in 0..2000u64 {
            let pause = if i < 1000 { 0 } else { 1000 };
            meter.hear(start + Duration::from_millis(i / 8 * 8 + pause));
        }
        let rate = meter.rate().unwrap();
        assert!((990..=1010).contains(&rate), "{rate}");
        assert_eq!(Meter::default().rate(), None);
    }
}
