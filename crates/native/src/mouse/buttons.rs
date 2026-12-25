//! What a button does: functions, keys and macros.
use egui::{Align2, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

use super::edit::{Edit, Group, Listen};
use super::settings::Button;
use super::{BUTTONS, MACROS};
use crate::names;
use crate::theme::*;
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
                    chosen = Some(Button::of_macro(&self.add_macro()));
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
        let (name, about) = match (listening, mods, key) {
            (true, ..) => ("Aperte agora…".into(), "Uma tecla ou uma combinação"),
            (_, 0, 0) => ("Clique aqui".into(), "e aperte a tecla ou a combinação"),
            _ => (names::combination(mods, key), "Clique aqui para trocar"),
        };
        ui.add_space(8.0);
        if listening_box(ui, 76.0, listening, &name, about).clicked() {
            self.quiet();
            self.listen = if listening { Listen::Off } else { Listen::Combination };
        }
        group(ui, "Ou monte na mão");
        let mut set = None;
        if let Some(bit) = segments(ui, &["Ctrl", "Shift", "Alt", "Win"], |bit| mods >> bit & 1 == 1) {
            set = Some((mods ^ (1 << bit), key));
        }
        ui.add_space(8.0);
        if let Some(chosen) = key_list(ui, names::keys(), key) {
            set = Some((mods, chosen));
        }
        if let Some((mods, key)) = set.filter(|set| *set != (0, 0)) {
            self.draft.buttons[button] = Button::keys(mods, key);
        }
    }
}

pub fn key_list(ui: &mut Ui, keys: impl Iterator<Item = u8>, now: u8) -> Option<u8> {
    let mut chosen = None;
    for key in keys {
        if row(ui, &names::key(key), "", if key == now { CHECK } else { "" }) {
            chosen = Some(key);
        }
    }
    chosen
}

/// Where the keyboard is heard.
pub fn listening_box(ui: &mut Ui, height: f32, on: bool, name: &str, about: &str) -> egui::Response {
    let (area, response) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    let border = if on {
        tint(ui)
    } else {
        BORDER.lerp_to_gamma(GRAY, hover(ui, &response))
    };
    let p = ui.painter();
    p.rect(area, 10, CARD, Stroke::new(1.0, border), StrokeKind::Inside);
    let (x, y) = (area.center().x, area.center().y);
    let title = fitted(p, name, semibold(15.0), TEXT, area.width() - 24.0);
    p.galley(pos2(x - title.size().x / 2.0, y - 10.0 - title.size().y / 2.0), title, TEXT);
    p.text(pos2(x, y + 13.0), Align2::CENTER_CENTER, about, text(12.5), DIM);
    response
}

pub fn part(area: Rect, from: f32, width: f32) -> Rect {
    Rect::from_min_size(pos2(area.left() + from, area.top()), vec2(width, area.height()))
}
