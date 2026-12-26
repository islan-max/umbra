//! Sequences of keys and clicks, recorded in the mouse.
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use egui::{Align2, Event, PointerButton, Sense, Stroke, Ui, vec2};
use umbra_mouse::protocol::MACRO_BYTES;

use super::BUTTONS;
use super::buttons::{key_list, listening_box};
use super::edit::{Edit, Listen, Press, Then};
use super::settings::{Button, Macro, Mode, Step};
use crate::dialog::Question;
use crate::names;
use crate::theme::*;
use crate::widgets::*;

const MODES: [Mode; 3] = [Mode::Times, Mode::Toggle, Mode::Hold];
const PAUSE: u32 = 10;

#[derive(Default)]
pub struct Recorder {
    /// The same pause between all the steps, instead of the rhythm of the person.
    even: bool,
    last: Option<Instant>,
}

impl Edit {
    pub fn add_macro(&mut self) -> String {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        let id = format!("m{:x}", now.as_millis());
        self.quiet();
        self.draft.macros.push(Macro {
            id: id.clone(),
            name: format!("Macro {}", self.draft.macros.len() + 1),
            mode: Mode::Times,
            repeat: 1,
            events: Vec::new(),
        });
        self.chosen = Some(id.clone());
        id
    }

    pub fn delete_macro(&mut self) {
        let Some(id) = self.chosen.take() else { return };
        self.quiet();
        self.draft.macros.retain(|one| one.id != id);
        for (i, button) in self.draft.buttons.iter_mut().enumerate() {
            if button.id.as_ref() == Some(&id) {
                *button = Button::factory(i);
            }
        }
        self.chosen = self.draft.macros.first().map(|one| one.id.clone());
    }

    pub fn record(&mut self, press: Press) {
        let even = self.recorder.even;
        let last = self.recorder.last.replace(press.at);
        let Some(one) = self.macro_on_screen() else { return };
        if let (Some(last), Some(step), false) = (last, one.events.last_mut(), even) {
            step.delay = (press.at.duration_since(last).as_millis() as u32).clamp(1, 25000);
        }
        // The next pause can take the double.
        if one.bytes() + 4 > MACRO_BYTES {
            self.quiet();
            return self.say("A memória dessa macro encheu.", false);
        }
        one.events.push(Step {
            key: press.key,
            down: press.down,
            delay: PAUSE,
        });
    }

    pub fn macro_options(&mut self, ui: &mut Ui) {
        if self.picking {
            return self.pick_key(ui);
        }
        let mut open = None;
        for one in &self.draft.macros {
            let on = self.chosen.as_ref() == Some(&one.id);
            if row(ui, &one.name, "", if on { CHECK } else { "" }) {
                open = Some(one.id.clone());
            }
        }
        if let Some(id) = open {
            self.quiet();
            self.chosen = Some(id);
        }
        if row(ui, "Nova macro", "", "\u{E710}") {
            self.add_macro();
        }
        let recording = self.listen == Listen::Macro;
        let Some(one) = self.macro_on_screen() else { return };

        ui.add_space(18.0);
        let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
        field_in(ui, part(line, 0.0, line.width() - 92.0), &mut one.name, 30);
        if button_in(ui, part(line, line.width() - 84.0, 84.0), "Excluir", Kind::Danger) {
            let text = format!("Excluir a macro \"{}\"?", one.name);
            self.question = Some(Question::new(text, "Excluir", Then::DeleteMacro));
            return;
        }

        group(ui, "Como repete");
        let names = ["Contar vezes", "Até apertar algo", "Segurando"];
        if let Some(i) = segments(ui, &names, |i| one.mode == MODES[i]) {
            one.mode = MODES[i];
        }
        if one.mode == Mode::Times {
            let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::hover());
            let at = line.left_center();
            ui.painter().text(at, Align2::LEFT_CENTER, "Repetições", text(14.0), TEXT);
            let place = part(line, line.width() - 74.0, 74.0).shrink2(vec2(0.0, 6.0));
            number_in(ui, place, &mut one.repeat, 1..=255);
        }

        self.recording(ui, recording);
        self.steps(ui);

        group(ui, "Usar em qual botão");
        for (i, (name, ..)) in BUTTONS.iter().enumerate() {
            let button = &mut self.draft.buttons[i];
            let mut on = button.id.is_some() && button.id == self.chosen;
            let before = on;
            switch(ui, name, "", &mut on);
            if on != before {
                *button = match &self.chosen {
                    Some(id) if on => Button::of_macro(id),
                    _ => Button::factory(i),
                };
            }
        }
    }

    fn recording(&mut self, ui: &mut Ui, recording: bool) {
        group(ui, "Gravação");
        let even = self.recorder.even;
        if let Some(i) = segments(ui, &["Com o meu ritmo", "10 ms entre cada"], |i| (i == 1) == even) {
            self.recorder.even = i == 1;
        }
        ui.add_space(6.0);
        let empty = self.macro_on_screen().is_none_or(|one| one.events.is_empty());
        let clear = if empty { Kind::Disabled } else { Kind::Plain };
        let record = if recording {
            ("Parar", Kind::Danger)
        } else {
            ("Gravar", Kind::Strong)
        };
        match buttons(ui, [record, ("Limpar", clear)]) {
            Some(0) => {
                self.quiet();
                self.recorder.last = None;
                self.listen = if recording { Listen::Off } else { Listen::Macro };
            }
            Some(_) => {
                self.recorder.last = None;
                if let Some(one) = self.macro_on_screen() {
                    one.events.clear();
                }
            }
            None => {}
        }
        if !recording {
            return;
        }
        ui.add_space(6.0);
        let area = listening_box(ui, 84.0, true, "Gravando…", "Digite no teclado ou clique aqui dentro");
        let now = Instant::now();
        let clicks: Vec<Press> = ui.input(|input| {
            let events = input.events.iter().filter_map(|event| match event {
                Event::PointerButton { pos, button, pressed, .. } if area.rect.contains(*pos) => Some(Press {
                    key: match button {
                        PointerButton::Primary => 0xF1,
                        PointerButton::Secondary => 0xF2,
                        PointerButton::Middle => 0xF3,
                        PointerButton::Extra1 => 0xF4,
                        PointerButton::Extra2 => 0xF5,
                    },
                    down: *pressed,
                    at: now,
                }),
                _ => None,
            });
            events.collect()
        });
        for click in clicks {
            // The memory can end in the middle.
            if self.listen == Listen::Macro {
                self.record(click);
            }
        }
    }

    fn steps(&mut self, ui: &mut Ui) {
        let Some(one) = self.macro_on_screen() else { return };
        let used = one.bytes();
        group(ui, &format!("Passos ({})", one.events.len()));
        if one.events.is_empty() {
            note(ui, "Nada gravado ainda.");
        }
        let count = one.events.len();
        let mut change = None;
        for (i, step) in one.events.iter_mut().enumerate() {
            let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
            let (p, middle) = (ui.painter(), area.center().y);
            p.hline(area.x_range(), area.bottom() - 0.5, Stroke::new(1.0, LINE));
            let (arrow, color) = if step.down { ("\u{E74B}", tint(ui)) } else { ("\u{E74A}", DIM) };
            p.text(area.left_center(), Align2::LEFT_CENTER, arrow, icon(12.0), color);
            let name = fitted(p, &names::key(step.key), text(13.5), TEXT, area.width() - 184.0);
            p.galley(egui::pos2(area.left() + 22.0, middle - name.size().y / 2.0), name, TEXT);
            let unit = part(area, area.width() - 88.0, 20.0).left_center();
            p.text(unit, Align2::LEFT_CENTER, "ms", text(12.5), DIM);
            let field = part(area, area.width() - 156.0, 62.0).shrink2(vec2(0.0, 4.0));
            number_in(ui, field, &mut step.delay, 1..=25000);
            for (place, glyph) in ["\u{E70E}", "\u{E70D}", "\u{E711}"].into_iter().enumerate() {
                let spot = part(area, area.width() - 62.0 + 21.0 * place as f32, 21.0);
                if glyph_in(ui, spot, glyph, 10.0) {
                    change = Some((i, place));
                }
            }
        }
        match change {
            Some((i, 0)) if i > 0 => one.events.swap(i, i - 1),
            Some((i, 1)) if i + 1 < count => one.events.swap(i, i + 1),
            Some((i, 2)) => {
                one.events.remove(i);
            }
            _ => {}
        }
        ui.add_space(6.0);
        meter(ui, used as f32 / MACRO_BYTES as f32);
        note(ui, &format!("Memória usada: {used} de {MACRO_BYTES}"));
        if row(ui, "Adicionar um toque", "", OPEN) {
            self.quiet();
            self.picking = true;
        }
    }

    fn pick_key(&mut self, ui: &mut Ui) {
        let keys = names::CLICKS.chain(names::keys()).chain(names::HOLDERS);
        let Some(key) = key_list(ui, keys, 0) else { return };
        self.picking = false;
        let Some(one) = self.macro_on_screen() else { return };
        if one.bytes() + 4 > MACRO_BYTES {
            return self.say("A memória dessa macro encheu.", false);
        }
        one.events.extend([true, false].map(|down| Step { key, down, delay: PAUSE }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_recording_keeps_the_rhythm_and_stops_when_full() {
        let mut edit = Edit::default();
        edit.add_macro();
        edit.listen = Listen::Macro;
        let start = Instant::now();
        let press = |i: u64| Press {
            key: 4 + (i / 2) as u8,
            down: i.is_multiple_of(2),
            at: start + Duration::from_millis(i * 30),
        };
        edit.keys = (0..4).map(press).collect();
        edit.hear(None);
        let events = &edit.macro_on_screen().unwrap().events;
        let steps: Vec<_> = events.iter().map(|step| (step.key, step.down, step.delay)).collect();
        assert_eq!(steps, [(4, true, 30), (4, false, 30), (5, true, 30), (5, false, PAUSE)]);

        edit.keys = (4..200).map(press).collect();
        edit.hear(None);
        let one = edit.macro_on_screen().unwrap();
        assert!(one.bytes() <= MACRO_BYTES);
        assert_eq!(edit.listen, Listen::Off);
    }

    #[test]
    fn a_deleted_macro_leaves_its_buttons_as_they_came() {
        let mut edit = Edit::default();
        let id = edit.add_macro();
        edit.draft.buttons[4] = Button::of_macro(&id);
        edit.delete_macro();
        assert_eq!(edit.draft, Default::default());
        assert_eq!(edit.chosen, None);
    }
}
