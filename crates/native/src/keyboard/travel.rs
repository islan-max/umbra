//! How deep each key goes before it counts, and the tests that show it.
use egui::{Align2, Rect, Sense, Ui, pos2, vec2};
use serde_json::json;

use super::link::{Known, Travel};
use super::{Page, THIRD, WASD, Watch, columns, names, title};
use crate::theme::*;
use crate::widgets::*;

const PRESETS: [&str; 3] = ["Digitação", "Equilibrado", "Jogo"];

fn preset(i: usize, now: Travel) -> Travel {
    let (press, release, rapid) = [(1.8, 1.6, None), (1.2, 1.0, Some(0.3)), (0.5, 0.5, Some(0.1))][i];
    Travel {
        press,
        release,
        rapid: rapid.is_some(),
        rapid_press: rapid.unwrap_or(now.rapid_press),
        rapid_release: rapid.unwrap_or(now.rapid_release),
        ..now
    }
}

pub fn number(mm: f64) -> String {
    format!("{mm:.1}").replace('.', ",")
}

/// A slider over the steps the keyboard knows, from `low` to `high`.
pub fn measure(ui: &mut Ui, name: &str, value: &mut f64, [low, high]: [i64; 2], step: f64) {
    let span = (high - low).max(1) as f64;
    let at = (*value / step - low as f64) / span;
    if let Some(new) = slider(ui, name, &format!("{} mm", number(*value)), at.clamp(0.0, 1.0) as f32) {
        let steps = low + (new as f64 * span).round() as i64;
        // Whole steps, without the crumbs of the multiplication.
        *value = (steps as f64 * step * 1000.0).round() / 1000.0;
    }
}

impl Page {
    pub(super) fn all_keys(&self) -> Vec<usize> {
        let caps = self.body.as_ref().map_or(&[][..], |body| &body.caps);
        caps.iter().map(|cap| cap.index).collect()
    }

    fn choose(&mut self, known: &Known, keys: Vec<usize>) {
        if let (true, Some(travel)) = (self.selected.is_empty(), keys.first().and_then(|key| known.travel.get(*key))) {
            self.travel = *travel;
        }
        self.selected = keys;
    }

    pub(super) fn toggle(&mut self, known: &Known, index: usize) {
        let mut keys = self.selected.clone();
        match keys.iter().position(|key| *key == index) {
            Some(at) => {
                keys.remove(at);
            }
            None => keys.push(index),
        }
        self.choose(known, keys);
    }

    pub(super) fn travel_options(&mut self, ui: &mut Ui, sheet: Rect, strip: Rect, known: &Known) {
        match self.watch {
            Watch::Off => {}
            Watch::Test => return self.testing(ui, strip, known),
            Watch::Calibration => return self.calibrating(ui, strip),
        }
        for (i, name) in ["Nenhuma", "Inverter", "WASD", "Todas"].into_iter().enumerate() {
            let at = pos2(sheet.right() - PAD - 84.0 - 90.0 * i as f32, sheet.top() + 28.0);
            if !button_in(ui, Rect::from_min_size(at, vec2(84.0, 30.0)), name, Kind::Plain) {
                continue;
            }
            let all = self.all_keys();
            let keys = match i {
                0 => Vec::new(),
                1 => all.into_iter().filter(|key| !self.selected.contains(key)).collect(),
                2 => WASD.to_vec(),
                _ => all,
            };
            self.choose(known, keys);
        }

        let count = self.selected.len();
        let keys = if count == 1 { "tecla" } else { "teclas" };
        if count == 0 {
            let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(strip).id_salt("help"));
            title(
                &mut ui,
                "Escolha as teclas",
                "Clique nelas no desenho ou use os botões lá em cima",
                0.0,
            );
            ui.add_space(6.0);
            note(
                &mut ui,
                "O número em cada tecla é quanto ela precisa afundar para funcionar, em milímetros.",
            );
            note(&mut ui, "O raio marca as que estão com o disparo rápido.");
            let place = columns(strip.with_min_y(strip.top() + 100.0), [THIRD; 3])[0];
            return block(&mut ui, place, "tests", |ui| {
                self.travel_tests(ui);
                if buttons(ui, [("Voltar todas ao de fábrica", Kind::Danger)]).is_some() {
                    self.ask(
                        "Voltar a sensibilidade de todas as teclas ao que veio de fábrica?",
                        "Voltar",
                        "api/reset",
                        json!({ "section": "travel" }),
                        "Sensibilidade de fábrica.",
                    );
                }
            });
        }
        let (info, step) = (&known.info, known.info.step_mm);
        let press = [info.press_min, info.press_max];
        let rapid = [info.rapid_min, info.rapid_max];
        let [first, second, third] = columns(strip, [THIRD; 3]);
        let shown: Vec<_> = self.selected.iter().take(6).map(|key| self.printed(*key)).collect();
        let about = if count > shown.len() { String::new() } else { names::list(&shown) };
        block(ui, first, "first", |ui| {
            title(ui, &format!("{count} {keys}"), &about, 0.0);
            ui.add_space(8.0);
            let now = self.travel;
            if let Some(i) = segments(ui, &PRESETS, |i| preset(i, now) == now) {
                self.travel = preset(i, now);
            }
            ui.add_space(8.0);
            measure(ui, "Aciona em", &mut self.travel.press, press, step);
            if !self.travel.rapid {
                measure(ui, "Solta em", &mut self.travel.release, press, step);
            }
        });
        block(ui, second, "second", |ui| {
            let travel = &mut self.travel;
            switch(ui, "Disparo rápido", "Solta assim que começa a subir", &mut travel.rapid);
            if travel.rapid {
                measure(ui, "Descer para disparar", &mut travel.rapid_press, rapid, step);
                measure(ui, "Subir para soltar", &mut travel.rapid_release, rapid, step);
            } else {
                ui.add_space(8.0);
                note(
                    ui,
                    "Ligado, a tecla dispara de novo assim que desce, sem voltar até o ponto fixo. Bom em jogo.",
                );
            }
        });
        block(ui, third, "third", |ui| {
            measure(ui, "Ignorar no fundo", &mut self.travel.deadzone, [0, info.deadzone_max], step);
            ui.add_space(12.0);
            self.travel_tests(ui);
            let same = self.selected.iter().all(|key| known.travel.get(*key) == Some(&self.travel));
            let kind = if same { Kind::Disabled } else { Kind::Strong };
            let name = if same {
                "Já está assim".into()
            } else {
                format!("Aplicar em {count} {keys}")
            };
            if buttons(ui, [(&name, kind)]).is_some() {
                self.save("api/travel", json!({ "keys": self.selected, "changes": self.travel }));
            }
        });
    }

    fn travel_tests(&mut self, ui: &mut Ui) {
        match buttons(ui, [("Testar ao vivo", Kind::Plain), ("Calibrar", Kind::Plain)]) {
            Some(0) => self.watch(Watch::Test),
            Some(_) => self.watch(Watch::Calibration),
            None => {}
        }
    }

    fn testing(&mut self, ui: &mut Ui, strip: Rect, known: &Known) {
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(strip).id_salt("test"));
        let right = title(&mut ui, "Teste ao vivo", "Aperte qualquer tecla devagar", 140.0);
        if button_in(&mut ui, right.shrink2(vec2(0.0, 1.0)), "Parar", Kind::Strong) {
            self.watch(Watch::Off);
        }
        let deepest = (known.info.travel_max as f64 * known.info.step_mm).max(0.1);
        let point = self.moved.and_then(|key| known.travel.get(key)).map(|travel| travel.press);
        let depth = self.moved.and_then(|key| self.live.values.get(&key)).copied().unwrap_or(0.0);
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 130.0), Sense::hover());
        let p = ui.painter();
        let name = match self.moved {
            Some(key) => format!("{}: {} mm", self.printed(key), number(depth)),
            None => "Nenhuma tecla apertada ainda".into(),
        };
        p.text(
            pos2(area.center().x, area.top() + 40.0),
            Align2::CENTER_CENTER,
            name,
            semibold(24.0),
            TEXT,
        );
        let bar = Rect::from_center_size(pos2(area.center().x, area.top() + 86.0), vec2(area.width().min(560.0), 10.0));
        let at = |mm: f64| egui::lerp(bar.x_range(), (mm / deepest).clamp(0.0, 1.0) as f32);
        p.rect_filled(bar, 5, BORDER);
        let color = if point.is_some_and(|point| depth >= point) {
            tint(&ui)
        } else {
            GRAY
        };
        if depth > 0.0 {
            p.rect_filled(bar.with_max_x(at(depth).max(bar.left() + 10.0)), 5, color);
        }
        if let Some(point) = point {
            let mark = Rect::from_center_size(pos2(at(point), bar.center().y), vec2(2.0, 22.0));
            p.rect_filled(mark, 1, TEXT);
            let below = pos2(at(point), bar.bottom() + 18.0);
            p.text(below, Align2::CENTER_CENTER, "dispara aqui", text(12.0), DIM);
        }
    }

    fn calibrating(&mut self, ui: &mut Ui, strip: Rect) {
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(strip).id_salt("calibration"));
        let right = title(&mut ui, "Calibração", "Aperte cada tecla até o fundo, devagar", 140.0);
        if button_in(&mut ui, right.shrink2(vec2(0.0, 1.0)), "Concluir", Kind::Strong) {
            self.watch(Watch::Off);
        }
        let (done, all) = (self.live.calibrated.len(), self.all_keys().len());
        ui.add_space(24.0);
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
        let name = format!("{done} de {all} teclas");
        ui.painter().text(area.center(), Align2::CENTER_CENTER, name, semibold(24.0), TEXT);
        ui.add_space(10.0);
        meter(&mut ui, done as f32 / all.max(1) as f32);
        ui.add_space(6.0);
        note(&mut ui, "A tecla fica verde no desenho quando o teclado registra.");
    }
}
