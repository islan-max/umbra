//! What each key does.
use egui::{Rect, Sense, Ui, vec2};
use serde_json::{Value, json};
use umbra_keyboard::codec::Action;

use super::link::Known;
use super::{Page, names, title};
use crate::widgets::*;

/// Names that fit side by side, and the groups of the catalog in each one.
pub const GROUPS: [(&str, &[&str]); 7] = [
    ("Letras", &["Letras", "Números", "Símbolos"]),
    ("Edição", &["Edição", "Navegação"]),
    ("Modificadores", &["Modificadores", "Especial"]),
    ("Teclas F", &["Funções F"]),
    ("Numérico", &["Teclado numérico"]),
    ("Mídia e PC", &["Multimídia", "Atalhos do Windows", "Energia"]),
    ("Mouse", &["Mouse"]),
];
const COMBO: usize = 7;
const MACRO: usize = 8;
const TABS: [&str; 9] = [
    "Letras",
    "Edição",
    "Modificadores",
    "Teclas F",
    "Numérico",
    "Mídia e PC",
    "Mouse",
    "Combinação",
    "Macro",
];
pub const MODIFIERS: [(&str, &str); 4] = [
    ("ControlLeft", "Ctrl"),
    ("ShiftLeft", "Shift"),
    ("AltLeft", "Alt"),
    ("MetaLeft", "Windows"),
];
const MODES: [(&str, &str); 4] = [
    ("once", "Uma vez"),
    ("hold", "Segurando"),
    ("toggle", "Liga e desliga"),
    ("count", "Contar vezes"),
];

pub struct Draft {
    /// The functions of the keys while Fn is held.
    pub with_fn: bool,
    tab: usize,
    mods: [bool; 4],
    mode: usize,
    count: u32,
}

impl Default for Draft {
    fn default() -> Self {
        Self {
            with_fn: false,
            tab: 0,
            mods: [true, false, false, false],
            mode: 0,
            count: 3,
        }
    }
}

/// The keys of one of `GROUPS`, to choose from.
pub fn choices(ui: &mut Ui, groups: &[&str], now: Option<&str>) -> Option<&'static str> {
    let mut chosen = None;
    for name in groups {
        group(ui, name);
        let all: Vec<_> = names::of(name).collect();
        let clicked = chips(ui, all.iter().map(|entry| entry.label.as_str()), |i| now == Some(&all[i].id));
        chosen = clicked.map(|i| all[i].id.as_str()).or(chosen);
    }
    chosen
}

impl Page {
    fn assign(&mut self, index: usize, action: Value) {
        let layer = if self.keys.with_fn { "fn" } else { "base" };
        self.save("api/key", json!({ "layer": layer, "index": index, "action": action }));
    }

    pub(super) fn key_options(&mut self, ui: &mut Ui, strip: Rect, known: &Known) {
        let index = self.selected.first().copied();
        let with_fn = self.keys.with_fn;
        let (now, first) = if with_fn {
            (&known.fn_keys, &known.fn_default)
        } else {
            (&known.keys, &known.default_keys)
        };
        let current = index.and_then(|index| now.get(index));
        let (name, about) = match (index, current) {
            (Some(index), Some(action)) => {
                let held = if with_fn { "Fn + " } else { "Tecla " };
                (
                    format!("{held}{}", self.printed(index)),
                    format!("Hoje ela faz: {}", names::action(action)),
                )
            }
            _ => {
                let changed = now.iter().zip(first).filter(|(now, first)| now != first).count();
                let about = match changed {
                    0 => "Todas como vieram de fábrica".into(),
                    1 => "1 mudada".into(),
                    _ => format!("{changed} mudadas"),
                };
                ("Escolha uma tecla".into(), about)
            }
        };
        let mut head = ui.new_child(egui::UiBuilder::new().max_rect(strip).id_salt("head"));
        let right = title(&mut head, &name, &about, 400.0);
        if known.fn_supported {
            let place = right.with_max_x(right.left() + 236.0);
            let mut ui = head.new_child(egui::UiBuilder::new().max_rect(place).id_salt("layer"));
            if let Some(i) = segments(&mut ui, &["Normal", "Segurando Fn"], |i| (i == 1) == with_fn) {
                self.keys.with_fn = i == 1;
            }
        }
        let place = right.with_min_x(right.left() + 246.0).shrink2(vec2(0.0, 1.0));
        let changed = |i: usize| now.get(i) != first.get(i);
        match index {
            Some(index) => {
                let kind = if changed(index) { Kind::Plain } else { Kind::Disabled };
                if button_in(&mut head, place, "Voltar ao original", kind) {
                    self.assign(index, Value::Null);
                }
            }
            None => {
                let any = (0..now.len()).any(changed);
                let kind = if any { Kind::Danger } else { Kind::Disabled };
                if button_in(&mut head, place, "Restaurar todas", kind) {
                    let (text, section) = if with_fn {
                        ("Voltar toda a camada Fn ao que veio de fábrica?", "fn_keys")
                    } else {
                        (
                            "Voltar todas as teclas ao que veio de fábrica? As funções avançadas saem junto.",
                            "keys",
                        )
                    };
                    self.ask(text, "Restaurar", "api/reset", json!({ "section": section }), "Teclas restauradas.");
                }
            }
        }

        let rest = strip.with_min_y(strip.top() + 44.0);
        let Some(index) = index else {
            let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(rest).id_salt("help"));
            note(
                &mut ui,
                "Clique numa tecla no desenho acima e escolha aqui a nova função. Ela é gravada na hora.",
            );
            if with_fn {
                note(
                    &mut ui,
                    "Esta é a segunda camada: o que for escolhido aqui só acontece com Fn apertado.",
                );
            }
            return;
        };
        let mut head = ui.new_child(egui::UiBuilder::new().max_rect(rest).id_salt("tabs"));
        if let Some(i) = segments(&mut head, &TABS, |i| i == self.keys.tab) {
            self.keys.tab = i;
        }
        let tab = self.keys.tab;
        block(ui, rest.with_min_y(rest.top() + 36.0), ("keys", tab), |ui| match tab {
            COMBO => self.combination(ui, index, current),
            MACRO => self.macro_choice(ui, index, known, current),
            _ => {
                let now = match current {
                    Some(Action::Key { id }) => Some(id.as_str()),
                    _ => None,
                };
                if let Some(id) = choices(ui, GROUPS[tab].1, now) {
                    self.assign(index, json!({ "kind": "key", "id": id }));
                }
            }
        });
    }

    fn combination(&mut self, ui: &mut Ui, index: usize, current: Option<&Action>) {
        ui.add_space(12.0);
        note(
            ui,
            "Um toque manda a combinação inteira. Marque o que fica segurado e depois clique na tecla.",
        );
        ui.add_space(4.0);
        let held = self.keys.mods;
        if let Some(i) = chips(ui, MODIFIERS.iter().map(|(_, name)| *name), |i| held[i]) {
            self.keys.mods[i] ^= true;
        }
        let mods: Vec<_> = (0..4).filter(|i| held[*i]).map(|i| MODIFIERS[i].0).collect();
        let now = match current {
            Some(Action::Combo { mods: now, id }) if *now == mods => Some(id.as_str()),
            _ => None,
        };
        let groups = [
            "Letras",
            "Números",
            "Símbolos",
            "Edição",
            "Navegação",
            "Funções F",
            "Teclado numérico",
        ];
        let Some(id) = choices(ui, &groups, now) else { return };
        if mods.is_empty() {
            self.notice.say("Marque pelo menos um: Ctrl, Shift, Alt ou Windows.", false);
        } else {
            self.assign(index, json!({ "kind": "combo", "mods": mods, "id": id }));
        }
    }

    fn macro_choice(&mut self, ui: &mut Ui, index: usize, known: &Known, current: Option<&Action>) {
        let all: Vec<_> = (0..known.macros.len()).filter(|i| !known.macros[*i].events.is_empty()).collect();
        ui.add_space(12.0);
        if all.is_empty() {
            return note(ui, "Nenhuma macro gravada ainda. Grave uma em Macros, no menu ao lado.");
        }
        let draft = &mut self.keys;
        let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
        let place = line.with_max_x(line.left() + (line.width() - 90.0).min(480.0));
        let mut choices = ui.new_child(egui::UiBuilder::new().max_rect(place).id_salt("mode"));
        if let Some(i) = segments(&mut choices, &MODES.map(|(_, name)| name), |i| i == draft.mode) {
            draft.mode = i;
        }
        let mode = MODES[draft.mode].0;
        if mode == "count" {
            let place = Rect::from_min_size(place.right_top() + vec2(12.0, 2.0), vec2(74.0, 30.0));
            number_in(ui, place, &mut draft.count, 1..=255);
        }
        let count = (mode == "count").then_some(draft.count);
        ui.add_space(12.0);
        let labels: Vec<_> = all.iter().map(|i| format!("Macro {}", i + 1)).collect();
        let on = |i: usize| matches!(current, Some(Action::Macro { index, .. }) if *index as usize == all[i]);
        if let Some(i) = chips(ui, labels.iter().map(String::as_str), on) {
            let action = Action::Macro {
                index: all[i] as u32,
                mode: mode.into(),
                count,
            };
            self.assign(index, json!(action));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use umbra_keyboard::codec::catalog;

    #[test]
    fn every_function_of_the_keyboard_can_be_chosen() {
        for entry in &catalog().entries {
            assert!(GROUPS.iter().any(|(_, groups)| groups.contains(&entry.group)), "{}", entry.id);
        }
        assert!(GROUPS.iter().zip(TABS).all(|((name, _), tab)| *name == tab));
    }
}
