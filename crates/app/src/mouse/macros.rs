//! Sequences of keys and clicks, recorded in the mouse.
use std::time::{SystemTime, UNIX_EPOCH};

use egui::{Sense, Ui, vec2};
use umbra_mouse::protocol::MACRO_BYTES;

use super::BUTTONS;
use super::edit::{Edit, Then};
use super::settings::{Button, Macro, Mode};
use crate::dialog::Question;
use crate::steps::{self, Listen, Press, step};
use crate::widgets::*;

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
        let Some(one) = macro_of(&self.chosen, &mut self.draft.macros) else {
            return;
        };
        self.recorder.pace(&mut one.events, press.at);
        // The next pause can take the double.
        if one.bytes() + 4 > MACRO_BYTES {
            self.quiet();
            return self.say("A memória dessa macro encheu.", false);
        }
        one.events.push(step(press.key, press.down));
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

        steps::repeats(ui, "Até apertar algo", &mut one.mode, &mut one.repeat);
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
        let Some(one) = macro_of(&self.chosen, &mut self.draft.macros) else {
            return;
        };
        let (turn, clicks) = self.recorder.controls(ui, &mut one.events, recording);
        if turn {
            self.quiet();
            self.listen = if recording { Listen::Off } else { Listen::Macro };
        }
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
        steps::list(ui, &mut one.events);
        ui.add_space(6.0);
        meter(ui, used as f32 / MACRO_BYTES as f32);
        note(ui, &format!("Memória usada: {used} de {MACRO_BYTES}"));
        if row(ui, "Adicionar um toque", "", OPEN) {
            self.quiet();
            self.picking = true;
        }
    }

    fn pick_key(&mut self, ui: &mut Ui) {
        let Some(key) = steps::any_key(ui) else { return };
        self.picking = false;
        let Some(one) = self.macro_on_screen() else { return };
        if one.bytes() + 4 > MACRO_BYTES {
            return self.say("A memória dessa macro encheu.", false);
        }
        one.events.extend([true, false].map(|down| step(key, down)));
    }
}

/// Apart from the rest of the page, so the recorder can be used at the same time.
pub fn macro_of<'a>(chosen: &Option<String>, macros: &'a mut [Macro]) -> Option<&'a mut Macro> {
    macros.iter_mut().find(|one| Some(&one.id) == chosen.as_ref())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::steps::PAUSE;
    use std::time::{Duration, Instant};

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
