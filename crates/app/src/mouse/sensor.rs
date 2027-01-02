//! DPI, response and rest.
use std::time::{Duration, Instant};

use egui::{Align2, Color32, CursorIcon, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

use super::edit::Edit;
use super::settings::{Dpi, dpi_at, dpi_place};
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

/// Colors that go from the slowest level to the fastest one.
const SCALES: [(&str, &[u32]); 4] = [
    ("Calor", &[0x0050ff, 0x00c8ff, 0x00ff66, 0xffe600, 0xff7800, 0xff0020]),
    ("Pôr do sol", &[0x4a00ff, 0xb400ff, 0xff0090, 0xff4a00, 0xffc800]),
    ("Aurora", &[0x00ff50, 0x00ffd0, 0x0090ff, 0x6a00ff, 0xff00c8]),
    ("Gelo", &[0x0018ff, 0x0078ff, 0x00d8ff, 0xffffff]),
];

/// The color of a level, from 0 (the slowest) to 1.
fn shade(scale: &[u32], at: f32) -> String {
    let place = at.clamp(0.0, 1.0) * (scale.len() - 1) as f32;
    let from = (place as usize).min(scale.len() - 2);
    let part = |color: u32, shift: u32| (color >> shift & 0xff) as f32;
    let mix = |shift| egui::lerp(part(scale[from], shift)..=part(scale[from + 1], shift), place - from as f32).round() as u8;
    format!("#{:02x}{:02x}{:02x}", mix(16), mix(8), mix(0))
}

/// The colors of the eight levels: each one that is on has its own, in the order of the DPI.
fn shades(dpi: &Dpi, scale: &[u32]) -> [String; 8] {
    let speed = |i: usize| (dpi.stages[i].dpi, i);
    let on = || (0..8).filter(|i| dpi.stages[*i].on);
    let last = on().count().saturating_sub(1).max(1) as f32;
    std::array::from_fn(|i| shade(scale, on().filter(|other| speed(*other) < speed(i)).count() as f32 / last))
}

impl Edit {
    pub fn dpi_options(&mut self, ui: &mut Ui) {
        let dpi = &mut self.draft.dpi;
        let colors = |dpi: &Dpi| dpi.stages.each_ref().map(|stage| stage.color.to_lowercase());
        let before = colors(dpi);
        let scale = SCALES.iter().position(|(_, scale)| shades(dpi, scale) == before);
        let active = &mut dpi.stages[dpi.active];
        big(ui, &active.dpi.to_string(), "DPI");
        if let Some(place) = slider(ui, &format!("Nível {}", dpi.active + 1), "", dpi_place(active.dpi)) {
            active.dpi = dpi_at(place);
        }
        levels(ui, dpi);
        group(ui, "Cores, do mais lento ao mais rápido");
        let picked = scales(ui, dpi, scale);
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
        // The scale follows the levels, until a color is chosen by hand.
        if let Some(scale) = picked.or(scale.filter(|_| colors(dpi) == before)) {
            let shades = shades(dpi, SCALES[scale].1);
            dpi.stages.iter_mut().zip(shades).for_each(|(stage, shade)| stage.color = shade);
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

/// Where each level is, under the slider.
fn levels(ui: &mut Ui, dpi: &Dpi) {
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 16.0), Sense::hover());
    let track = area.x_range().shrink(8.0);
    let p = ui.painter();
    for (i, stage) in dpi.stages.iter().enumerate().filter(|(_, stage)| stage.on) {
        let at = pos2(egui::lerp(track.min..=track.max, dpi_place(stage.dpi)), area.top() + 4.0);
        let size = if i == dpi.active { 5.5 } else { 3.5 };
        p.circle(at, size, color(&stage.color), Stroke::new(1.0, Color32::BLACK));
    }
}

/// The ready scales, each one painted as it stays in these levels.
fn scales(ui: &mut Ui, dpi: &Dpi, now: Option<usize>) -> Option<usize> {
    const GAP: f32 = 8.0;
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 2.0 * 50.0 + GAP), Sense::hover());
    let wide = (area.width() - GAP) / 2.0;
    let mut order: Vec<usize> = (0..8).filter(|i| dpi.stages[*i].on).collect();
    order.sort_by_key(|i| (dpi.stages[*i].dpi, *i));
    let mut picked = None;
    for (i, (name, scale)) in SCALES.iter().enumerate() {
        let corner = area.min + vec2((wide + GAP) * (i % 2) as f32, (50.0 + GAP) * (i / 2) as f32);
        let card = Rect::from_min_size(corner, vec2(wide, 50.0));
        let response = ui.interact(card, ui.id().with(("scale", i)), Sense::click());
        let chosen = ui.animate_bool_with_time(response.id.with("on"), now == Some(i), 0.14);
        let hot = hover(ui, &response);
        if response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let border = BORDER.lerp_to_gamma(GRAY, hot).lerp_to_gamma(tint(ui), chosen);
        let p = ui.painter();
        let fill = CARD.lerp_to_gamma(CARD_HOVER, hot.max(chosen));
        p.rect(card, 10, fill, Stroke::new(1.0 + 0.5 * chosen, border), StrokeKind::Inside);
        let at = card.min + vec2(12.0, 17.0);
        p.text(at, Align2::LEFT_CENTER, name, text(13.0), DIM.lerp_to_gamma(TEXT, hot.max(chosen)));
        let shades = shades(dpi, scale);
        let bar = Rect::from_min_max(card.min + vec2(12.0, 31.0), card.max - vec2(12.0, 11.0));
        let one = bar.width() / order.len().max(1) as f32;
        for (place, level) in order.iter().enumerate() {
            let left = bar.left() + one * place as f32;
            let piece = Rect::from_min_max(pos2(left, bar.top()), pos2(left + one - 2.0, bar.bottom()));
            p.rect_filled(piece, 2, color(&shades[*level]));
        }
        if response.clicked() {
            picked = Some(i);
        }
    }
    picked
}

fn big(ui: &mut Ui, number: &str, unit: &str) {
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 56.0), Sense::hover());
    let p = ui.painter();
    let shown = p.text(area.left_center(), Align2::LEFT_CENTER, number, semibold(36.0), TEXT);
    let at = pos2(shown.right() + 8.0, area.center().y + 8.0);
    p.text(at, Align2::LEFT_CENTER, unit, text(13.5), DIM);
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
    use crate::mouse::settings::Settings;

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

    #[test]
    fn a_scale_goes_from_the_slowest_level_to_the_fastest() {
        let mut dpi = Settings::default().dpi;
        for (stage, (speed, on)) in dpi.stages.iter_mut().zip([
            (800, true),
            (50, true),
            (10000, true),
            (3000, true),
            (3000, true),
            (400, false),
            (25000, false),
            (25000, false),
        ]) {
            (stage.dpi, stage.on) = (speed, on);
        }
        let (_, heat) = SCALES[0];
        let all = shades(&dpi, heat);
        assert_eq!((all[1].as_str(), all[2].as_str()), ("#0050ff", "#ff0020"));
        // One that is off takes the place it would have, and no two that are on are the same.
        assert_eq!((&all[5], &all[7]), (&all[0], &"#ff0020".to_string()));
        for a in 0..5 {
            assert!((0..a).all(|b| all[a] != all[b]));
        }
        // A single level does not divide by zero.
        dpi.stages.iter_mut().skip(1).for_each(|stage| stage.on = false);
        assert_eq!(shades(&dpi, heat)[0], "#0050ff");
    }

    #[test]
    fn no_scale_repeats_a_color_with_every_level_on() {
        let mut dpi = Settings::default().dpi;
        dpi.stages.iter_mut().for_each(|stage| stage.on = true);
        for (_, scale) in SCALES {
            let all = shades(&dpi, scale);
            assert!((0..8).all(|a| (0..a).all(|b| all[a] != all[b])));
        }
    }
}
