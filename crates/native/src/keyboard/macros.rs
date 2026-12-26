//! Sequences of keys that one key repeats.
use std::time::Instant;

use egui::{Align2, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use serde_json::json;
use umbra_keyboard::codec::{Action, Macro, MacroEvent};

use super::link::Known;
use super::{Job, Page, THIRD, columns, names, title};
use crate::theme::*;
use crate::widgets::*;

/// The macro being recorded or changed.
pub struct Draft {
    index: usize,
    pub events: Vec<MacroEvent>,
    pub recording: bool,
    held: Vec<&'static str>,
    last: Option<Instant>,
}

/// How much of the memory these macros take.
fn bytes(macros: &[Macro]) -> usize {
    let filled = macros.iter().filter(|one| !one.events.is_empty());
    8 + macros.len() * 2 + filled.map(|one| 4 + one.events.len() * 4).sum::<usize>()
}

impl Draft {
    pub fn new(index: usize, events: Vec<MacroEvent>) -> Self {
        Self {
            index,
            events,
            recording: false,
            held: Vec::new(),
            last: None,
        }
    }

    /// All the macros, with this one in its place.
    fn all(&self, known: &Known) -> Vec<Macro> {
        let mut macros = known.macros.clone();
        let empty = Macro { events: Vec::new() };
        macros.resize(macros.len().max(self.index + 1), empty);
        macros[self.index].events.clone_from(&self.events);
        macros
    }

    fn start(&mut self) {
        self.events.clear();
        self.held.clear();
        (self.recording, self.last) = (true, None);
    }

    /// No key stays pressed in the end.
    pub fn stop(&mut self) {
        self.recording = false;
        for id in self.held.drain(..) {
            self.events.push(MacroEvent {
                id: id.into(),
                down: false,
                delay: 1,
            });
        }
    }

    /// Says no when there is no more room.
    pub fn hear(&mut self, known: &Known, id: &'static str, down: bool, at: Instant) -> bool {
        let held = self.held.iter().position(|one| *one == id);
        if !self.recording || down == held.is_some() {
            return true;
        }
        // Every key that goes down needs room to go up too.
        let ahead = self.held.len() + 2;
        if down && bytes(&self.all(known)) + 8 + 4 * ahead > known.info.macro_bytes {
            self.stop();
            return false;
        }
        match held {
            Some(at) => {
                self.held.remove(at);
            }
            None => self.held.push(id),
        }
        if let (Some(last), Some(event)) = (self.last.replace(at), self.events.last_mut()) {
            event.delay = (at.duration_since(last).as_millis() as i64).clamp(1, 65535);
        }
        self.events.push(MacroEvent {
            id: id.into(),
            down,
            delay: 1,
        });
        true
    }
}

impl Page {
    pub(super) fn macro_options(&mut self, ui: &mut Ui, strip: Rect, known: &Known) {
        if self.recorder.is_some() {
            return self.recording(ui, strip, known);
        }
        let used: Vec<_> = (0..known.macros.len()).filter(|i| !known.macros[*i].events.is_empty()).collect();
        let [first, second] = columns(strip, [THIRD, 1.0 - THIRD]);
        block(ui, first, "about", |ui| {
            title(ui, "Macros", "", 0.0);
            ui.add_space(4.0);
            note(
                ui,
                "Grave uma sequência de teclas, com o teu ritmo, e uma tecla só repete ela inteira.",
            );
            note(ui, "Para usar: em Teclas, clique na tecla que vai tocar a macro e abra Macro.");
            ui.add_space(4.0);
            if buttons(ui, [("Nova macro", Kind::Strong)]).is_some() {
                let free = known.macros.iter().position(|one| one.events.is_empty());
                self.recorder = Some(Draft::new(free.unwrap_or(known.macros.len()), Vec::new()));
            }
        });
        block(ui, second, "list", |ui| {
            if used.is_empty() {
                ui.add_space(42.0);
                return note(ui, "Nenhuma macro gravada ainda.");
            }
            for index in used {
                let events = &known.macros[index].events;
                let keys = events.iter().filter(|event| event.down).map(|event| names::short(&event.id));
                let about = keys.collect::<Vec<_>>().join("  ");
                if row(ui, &format!("Macro {}", index + 1), &about, OPEN) {
                    self.recorder = Some(Draft::new(index, events.clone()));
                }
            }
        });
    }

    fn recording(&mut self, ui: &mut Ui, strip: Rect, known: &Known) {
        let idle = self.idle();
        let Some(draft) = &mut self.recorder else { return };
        let index = draft.index;
        let saved = known.macros.get(index).filter(|one| !one.events.is_empty());
        let recording = draft.recording;
        let [first, second] = columns(strip, [THIRD, 1.0 - THIRD]);
        let (mut save, mut close, mut delete) = (false, false, false);
        block(ui, first, "recorder", |ui| {
            title(ui, &format!("Macro {}", index + 1), "", 0.0);
            ui.add_space(4.0);
            note(
                ui,
                if recording {
                    "Digite a sequência. Para terminar, clique em Parar com o mouse."
                } else {
                    "Grave a sequência e, se quiser, ajuste ao lado quanto esperar depois de cada passo."
                },
            );
            ui.add_space(4.0);
            let record = match (recording, draft.events.is_empty()) {
                (true, _) => ("Parar", Kind::Danger),
                (_, true) => ("Gravar", Kind::Strong),
                _ => ("Gravar de novo", Kind::Plain),
            };
            if buttons(ui, [record]).is_some() {
                if recording {
                    draft.stop();
                } else {
                    draft.start();
                }
            }
            let same = saved.is_some_and(|one| one.events == draft.events);
            let ready = idle && !recording && !draft.events.is_empty() && !same;
            let kind = if ready { Kind::Strong } else { Kind::Disabled };
            match buttons(ui, [("Fechar", Kind::Plain), ("Salvar no teclado", kind)]) {
                Some(0) => close = true,
                Some(_) => save = true,
                None => {}
            }
            let kind = if idle && !recording { Kind::Danger } else { Kind::Disabled };
            delete = saved.is_some() && buttons(ui, [("Apagar esta macro", kind)]).is_some();
        });
        block(ui, second, "steps", |ui| steps(ui, draft));
        let used = bytes(&draft.all(known));
        let macros = |draft: &Draft| json!({ "macros": draft.all(known) });
        if used > known.info.macro_bytes {
            self.notice.say("Não cabe na memória de macros do teclado.", false);
        } else if save {
            draft.stop();
            let body = macros(draft);
            self.order("api/macros", body, Job::Finish("Macro salva no teclado."));
        }
        if delete {
            let empty = macros(&Draft::new(index, Vec::new()));
            let on = |action: &Action| matches!(action, Action::Macro { index: one, .. } if *one as usize == index);
            let keys = (0..known.keys.len()).filter(|key| on(&known.keys[*key]));
            let keys: Vec<_> = keys.map(|key| self.printed(key)).collect();
            let text = match keys.len() {
                0 => format!("Apagar a Macro {}?", index + 1),
                _ => format!("Apagar a Macro {}? Ela está em: {}.", index + 1, names::list(&keys)),
            };
            self.ask(text, "Apagar", "api/macros", empty, "Macro apagada.");
            self.recorder = None;
        }
        if close {
            self.recorder = None;
        }
    }
}

/// The steps from left to right, with the time after each one.
fn steps(ui: &mut Ui, draft: &mut Draft) {
    if draft.events.is_empty() {
        ui.add_space(42.0);
        return note(ui, "Nada gravado ainda.");
    }
    let (gap, high) = (6.0, 34.0);
    let width = ui.available_width();
    let count = ((width + gap) / (150.0 + gap)).floor().max(1.0);
    let wide = (width + gap) / count - gap;
    let lines = draft.events.len().div_ceil(count as usize) as f32;
    let (area, _) = ui.allocate_exact_size(vec2(width, lines * (high + gap)), Sense::hover());
    for (i, event) in draft.events.iter_mut().enumerate() {
        let (column, line) = (i % count as usize, i / count as usize);
        let at = area.min + vec2(column as f32 * (wide + gap), line as f32 * (high + gap));
        let card = Rect::from_min_size(at, vec2(wide, high));
        if !ui.is_rect_visible(card) {
            continue;
        }
        let p = ui.painter();
        p.rect(card, 7, CARD, Stroke::new(1.0, BORDER), StrokeKind::Inside);
        let (arrow, color) = if event.down { ("\u{E74B}", tint(ui)) } else { ("\u{E74A}", DIM) };
        let middle = card.center().y;
        p.text(pos2(card.left() + 10.0, middle), Align2::LEFT_CENTER, arrow, icon(11.0), color);
        let name = fitted(p, names::label(&event.id), text(13.0), TEXT, wide - 108.0);
        p.galley(pos2(card.left() + 27.0, middle - name.size().y / 2.0), name, TEXT);
        p.text(pos2(card.right() - 8.0, middle), Align2::RIGHT_CENTER, "ms", text(12.0), DIM);
        let field = Rect::from_min_size(pos2(card.right() - 78.0, card.top() + 5.0), vec2(50.0, high - 10.0));
        let mut delay = event.delay.clamp(1, 65535) as u32;
        if number_in(ui, field, &mut delay, 1..=65535) {
            event.delay = delay.into();
        }
    }
    if draft.recording {
        // The newest step is always on the screen.
        ui.scroll_to_rect(Rect::from_min_size(area.left_bottom(), vec2(1.0, 1.0)), None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use umbra_keyboard::codec::{Info, encode_macros};

    fn known(macro_bytes: usize) -> Known {
        Known {
            info: Info {
                macro_bytes,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    #[test]
    fn a_recording_keeps_the_rhythm_and_lets_go_of_every_key() {
        let known = known(1024);
        let start = Instant::now();
        let mut draft = Draft::new(1, Vec::new());
        draft.start();
        for (id, down, ms) in [
            ("ShiftLeft", true, 0),
            ("KeyA", true, 40),
            ("KeyA", true, 60), // the same key again, that is not a new press
            ("KeyA", false, 100),
        ] {
            assert!(draft.hear(&known, id, down, start + Duration::from_millis(ms)));
        }
        draft.stop();
        let steps: Vec<_> = draft.events.iter().map(|e| (e.id.as_str(), e.down, e.delay)).collect();
        assert_eq!(
            steps,
            [
                ("ShiftLeft", true, 40),
                ("KeyA", true, 60),
                ("KeyA", false, 1),
                ("ShiftLeft", false, 1)
            ]
        );
        // The first macro stays empty, and this one is the second.
        let all = draft.all(&known);
        assert!(all.len() == 2 && all[0].events.is_empty());
    }

    #[test]
    fn a_recording_ends_before_the_memory_does() {
        let known = known(256);
        let start = Instant::now();
        let mut draft = Draft::new(0, Vec::new());
        draft.start();
        let mut presses = 0;
        while draft.hear(&known, "KeyA", presses % 2 == 0, start + Duration::from_millis(presses)) {
            presses += 1;
        }
        assert!(!draft.recording && presses > 40);
        assert!(encode_macros(&draft.all(&known), 256).is_ok());
        assert!(bytes(&draft.all(&known)) <= 256);
    }
}
