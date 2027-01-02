//! What a button does: functions, keys and macros.
use egui::Ui;

use super::edit::{Edit, Group};
use super::settings::Button;
use super::{BUTTONS, MACROS};
use crate::names;
use crate::steps::{self, Listen};
use crate::widgets::*;

impl Edit {
    pub fn button_title(&self, button: usize) -> (&str, &str) {
        match self.group {
            None => (BUTTONS[button].0, "O que este botão faz"),
            Some(Group::Keys) => ("Tecla ou combinação", BUTTONS[button].0),
            Some(Group::Functions(group)) => (names::GROUPS[group].0, BUTTONS[button].0),
            Some(Group::Macros) => ("Macro", BUTTONS[button].0),
        }
    }

    pub fn button_options(&mut self, ui: &mut Ui, button: usize) {
        let now = self.draft.buttons[button].clone();
        let function = |ui: &mut Ui, id: &str| row(ui, names::action(id), "", if now.action == id { CHECK } else { "" });
        let mut chosen = None;
        match self.group {
            None => {
                for id in names::MAIN {
                    if function(ui, id) {
                        chosen = Some(Button::new(id));
                    }
                }
                let name = names::button(&now, &self.draft);
                let mut open = |ui: &mut Ui, title: &str, group: Group, inside: bool| {
                    if row(ui, title, if inside { &name } else { "" }, OPEN) {
                        self.group = Some(group);
                    }
                };
                open(ui, "Tecla ou combinação", Group::Keys, now.action == "key");
                for (i, (title, ids)) in names::GROUPS.iter().enumerate() {
                    open(ui, title, Group::Functions(i), ids.contains(&now.action.as_str()));
                }
                open(ui, "Macro", Group::Macros, now.action == "macro");
                if function(ui, "off") {
                    chosen = Some(Button::new("off"));
                }
            }
            Some(Group::Functions(group)) => {
                for id in names::GROUPS[group].1 {
                    if function(ui, id) {
                        chosen = Some(Button::new(id));
                    }
                }
            }
            Some(Group::Keys) => self.keys_options(ui, button, &now),
            Some(Group::Macros) => {
                for one in &self.draft.macros {
                    let on = now.action == "macro" && now.id.as_ref() == Some(&one.id);
                    if row(ui, &one.name, "", if on { CHECK } else { "" }) {
                        chosen = Some(Button::of_macro(&one.id));
                    }
                }
                if row(ui, "Nova macro", "", "\u{E710}") {
                    // The button changes when the macro is saved.
                    self.add_macro(Some(button));
                    self.go = Some(MACROS);
                }
            }
        }
        if let Some(chosen) = chosen {
            self.draft.buttons[button] = chosen;
        }
    }

    fn keys_options(&mut self, ui: &mut Ui, button: usize, now: &Button) {
        let (mods, key) = match now.action.as_str() {
            "key" => (now.mods.unwrap_or(0), now.key.unwrap_or(0)),
            _ => (0, 0),
        };
        let listening = self.listen == Listen::Combination;
        let (clicked, set) = steps::keys(ui, listening, (mods, key));
        if clicked {
            self.quiet();
            self.listen = if listening { Listen::Off } else { Listen::Combination };
        }
        if let Some((mods, key)) = set {
            self.draft.buttons[button] = Button::keys(mods, key);
        }
    }
}
