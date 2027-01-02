//! Sequences of keys that one key repeats, kept in the keyboard. Their names stay in the computer.
use std::time::Instant;

use egui::{CursorIcon, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use serde_json::{Value, json};
use umbra_core::{Mode, Step};
use umbra_keyboard::Note;
use umbra_keyboard::codec::{Action, MacroEvent};

use super::board::Body;
use super::link::Known;
use super::{Job, Page, THIRD, Then, columns, names, title};
use crate::dialog::Question;
use crate::steps::{self, Press};
use crate::studio::{self, About, Memory, Studio, Wish, Work};
use crate::theme::*;
use crate::widgets::*;

/// How much of the memory the macros take, with these steps in one of them.
fn memory(known: &Known, index: usize) -> Memory<impl Fn(&[Step]) -> usize> {
    let others = known.macros.iter().enumerate().filter(|(i, _)| *i != index);
    let filled = others.filter(|(_, one)| !one.events.is_empty());
    let taken = 8 + 2 * known.macros.len().max(index + 1) + filled.map(|(_, one)| 4 + 4 * one.events.len()).sum::<usize>();
    Memory {
        used: move |events: &[Step]| taken + 4 + 4 * events.len(),
        room: known.info.macro_bytes,
        longest: 65535,
    }
}

/// The steps as the screen has them. `None` if one is not a key that a person can press.
fn steps(events: &[MacroEvent]) -> Option<Vec<Step>> {
    let step = |event: &MacroEvent| {
        Some(Step {
            key: names::number(&event.id)?,
            down: event.down,
            delay: event.delay.clamp(1, 65535) as u32,
        })
    };
    events.iter().map(step).collect()
}

fn noted(work: &Work) -> Note {
    let (mode, count) = match work.mode {
        Mode::Times if work.times == 1 => ("once", None),
        Mode::Times => ("count", Some(work.times)),
        Mode::Toggle => ("toggle", None),
        Mode::Hold => ("hold", None),
    };
    Note {
        name: work.name.trim().into(),
        mode: mode.into(),
        count,
    }
}

fn order(index: usize, work: &Work) -> Value {
    let event = |step: &Step| json!({ "id": names::heard(step.key), "down": step.down, "delay": step.delay });
    let events: Vec<_> = work.events.iter().map(event).collect();
    json!({ "index": index, "events": events, "note": noted(work), "keys": work.places })
}

impl Known {
    pub(super) fn macro_name(&self, index: usize) -> String {
        let name = self.notes.get(index).map_or("", |note| &note.name);
        if name.is_empty() {
            format!("Macro {}", index + 1)
        } else {
            name.into()
        }
    }

    /// The ones that have something.
    pub(super) fn macros(&self) -> impl Iterator<Item = usize> {
        (0..self.macros.len()).filter(|i| !self.macros[*i].events.is_empty())
    }

    /// How the keys that play it do it, or how it was saved.
    pub(super) fn repeats(&self, index: usize) -> (Mode, u32) {
        let all = self.keys.iter().chain(&self.fn_keys);
        let on_key = all.filter_map(|action| match action {
            Action::Macro { index: one, mode, count } if *one as usize == index => Some((mode.as_str(), *count)),
            _ => None,
        });
        let noted = self.notes.get(index).map(|note| (note.mode.as_str(), note.count));
        match on_key.chain(noted).next() {
            Some(("toggle", _)) => (Mode::Toggle, 1),
            Some(("hold", _)) => (Mode::Hold, 1),
            Some(("count", count)) => (Mode::Times, count.unwrap_or(1).clamp(1, 255)),
            _ => (Mode::Times, 1),
        }
    }

    fn work(&self, index: usize) -> Option<Work> {
        let (mode, times) = self.repeats(index);
        let plays = |action: &Action| matches!(action, Action::Macro { index: one, .. } if *one as usize == index);
        Some(Work {
            name: self.macro_name(index),
            mode,
            times,
            events: steps(&self.macros.get(index)?.events)?,
            places: (0..self.keys.len()).filter(|key| plays(&self.keys[*key])).collect(),
        })
    }
}

impl Page {
    /// Opens a new macro, that can already have a key.
    pub(super) fn add_macro(&mut self, key: Option<usize>, known: &Known) {
        let free = known.macros.iter().position(|one| one.events.is_empty());
        let index = free.unwrap_or(known.macros.len());
        let mut work = Work::new(format!("Macro {}", index + 1));
        work.places.extend(key);
        self.studio = Some((index, Studio::new(work, true)));
    }

    fn open_macro(&mut self, index: usize, known: &Known) {
        match known.work(index) {
            Some(work) => self.studio = Some((index, Studio::new(work, false))),
            None => self.notice.say("Esta macro tem um passo que o Umbra não sabe mudar.", false),
        }
    }

    /// There is a macro with changes that are only on the screen.
    pub fn macro_unsaved(&self) -> bool {
        self.studio.as_ref().is_some_and(|(_, studio)| studio.dirty())
    }

    pub fn ask_to_close(&mut self) {
        self.question = Some(Question::new(studio::CLOSE, "Fechar sem salvar", Then::Close));
    }

    pub fn hear(&mut self, key: u8, down: bool, at: Instant) {
        let (Some((index, studio)), Some(known)) = (&mut self.studio, &self.known) else {
            return;
        };
        if names::heard(key).is_some() && !studio.hear(&Press { key, down, at }, &memory(known, *index)) {
            self.notice.say("A memória de macros do teclado encheu.", false);
        }
    }

    /// The saved macros, under the keyboard.
    pub(super) fn macro_options(&mut self, ui: &mut Ui, strip: Rect, known: &Known) {
        let [first, second] = columns(strip, [THIRD, 1.0 - THIRD]);
        let idle = self.idle();
        block(ui, first, "about", |ui| {
            title(ui, "Suas macros", "", 0.0);
            ui.add_space(4.0);
            note(
                ui,
                "Grave uma sequência de teclas uma vez, e uma tecla só repete ela inteira. Clique em uma para mudar.",
            );
            ui.add_space(4.0);
            let kind = if idle { Kind::Strong } else { Kind::Disabled };
            if buttons(ui, [("Nova macro", kind)]).is_some() {
                self.add_macro(None, known);
            }
        });
        block(ui, second, "list", |ui| {
            const GAP: f32 = 8.0;
            let all: Vec<_> = known.macros().collect();
            let width = ui.available_width();
            if all.is_empty() {
                let (area, _) = ui.allocate_exact_size(vec2(width, 104.0), Sense::hover());
                let about = "As que você criar ficam gravadas no próprio teclado e aparecem aqui.";
                return studio::none(ui, area, about);
            }
            let across = if width > 460.0 { 2 } else { 1 };
            let wide = (width + GAP) / across as f32 - GAP;
            let lines = all.len().div_ceil(across) as f32;
            let (area, _) = ui.allocate_exact_size(vec2(width, lines * (studio::SAVED + GAP)), Sense::hover());
            for (i, index) in all.into_iter().enumerate() {
                let corner = vec2((wide + GAP) * (i % across) as f32, (studio::SAVED + GAP) * (i / across) as f32);
                let card = Rect::from_min_size(area.min + corner, vec2(wide, studio::SAVED));
                let (about, places) = self.told(index, known);
                match studio::saved(ui, card, &known.macro_name(index), &about, &places).0 {
                    _ if !idle => {}
                    Some(Wish::Delete) => self.ask_to_delete(index, known),
                    Some(_) => self.open_macro(index, known),
                    None => {}
                }
            }
        });
    }

    /// What a macro does, and the keys that play it.
    fn told(&self, index: usize, known: &Known) -> (String, String) {
        let about = match known.work(index) {
            Some(work) => work.about(&steps::KEY),
            None => format!("{} passos", known.macros[index].events.len()),
        };
        let on = |action: &Action| matches!(action, Action::Macro { index: one, .. } if *one as usize == index);
        let keys = (0..known.keys.len()).filter(|key| on(&known.keys[*key]));
        let with_fn = (0..known.fn_keys.len()).filter(|key| on(&known.fn_keys[*key]));
        let keys = keys.map(|key| self.printed(key));
        let keys: Vec<_> = keys.chain(with_fn.map(|key| format!("Fn + {}", self.printed(key)))).collect();
        match keys.len() {
            0 => (about, String::new()),
            1 => (about, format!("Tecla {}", keys[0])),
            _ => (about, format!("Teclas {}", names::list(&keys))),
        }
    }

    fn ask_to_delete(&mut self, index: usize, known: &Known) {
        let (name, (_, places)) = (known.macro_name(index), self.told(index, known));
        let text = match places.as_str() {
            "" => format!("Excluir a macro \"{name}\"?"),
            places => format!("Excluir a macro \"{name}\"? Ela está em: {places}. A tecla volta ao que era de fábrica."),
        };
        let empty = Work::new(String::new());
        self.ask(text, "Excluir", "api/macro", order(index, &empty), "Macro excluída.");
    }

    /// The macro that is open, over the whole sheet.
    pub(super) fn macro_studio(&mut self, ui: &mut Ui, sheet: Rect, known: &Known) {
        let (idle, asked) = (self.idle(), self.question.is_some());
        let Some((index, mut studio)) = self.studio.take() else { return };
        let used = !studio.work.places.is_empty();
        let hint = match (idle, studio.dirty(), used) {
            (false, ..) => "Gravando no teclado…",
            (_, false, true) => "Já está no teclado, pronta para usar.",
            (_, false, false) => "Guardada no teclado. Marque uma tecla para usar.",
            (_, true, true) => "Vai para o teclado na hora, e as teclas marcadas passam a tocar.",
            (_, true, false) => "Sem tecla marcada, ela fica guardada no teclado para usar depois.",
        };
        let about = About {
            words: &steps::KEY,
            knows: |key| names::heard(key).is_some(),
            problem: None,
            save: if used { "Salvar e usar" } else { "Salvar" },
            hint,
            busy: !idle || asked,
        };
        let body = self.body.clone().expect("made before");
        let wish = studio.draw(ui, sheet, &about, &memory(known, index), |ui, work| {
            self.places(ui, work, index, &body, known);
        });
        match wish {
            Some(Wish::Save) => self.order("api/macro", order(index, &studio.work), Job::Finish("Macro salva no teclado.")),
            Some(Wish::Delete) => self.ask_to_delete(index, known),
            Some(Wish::Back) if studio.dirty() => {
                self.question = Some(Question::new(studio::LEAVE, "Sair sem salvar", Then::Leave));
            }
            Some(Wish::Back) => return,
            None => {}
        }
        self.studio = Some((index, studio));
    }

    /// The keyboard from above, to mark the keys.
    fn places(&self, ui: &mut Ui, work: &mut Work, index: usize, body: &Body, known: &Known) {
        let edges = body.caps.iter().map(|cap| cap.outline());
        let whole = edges.reduce(Rect::union).unwrap_or(Rect::ZERO);
        let scale = (ui.available_width() / whole.width()).min(21.0);
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), whole.height() * scale + 30.0), Sense::hover());
        let accent = tint(ui);
        let mut pointed = None;
        for cap in &body.caps {
            let place = cap.outline();
            let corner = area.min + (place.min - whole.min) * scale;
            let key = Rect::from_min_size(corner, place.size() * scale).shrink(1.0);
            let response = ui.interact(key, ui.id().with(("place", cap.index)), Sense::click());
            let on = work.places.contains(&cap.index);
            let hot = hover(ui, &response);
            if response.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                pointed = Some(cap.index);
            }
            let p = ui.painter();
            let fill = if on { accent } else { CARD_HOVER.lerp_to_gamma(BORDER, hot) };
            p.rect(key, 3, fill, Stroke::new(1.0, BORDER.lerp_to_gamma(GRAY, hot)), StrokeKind::Inside);
            let ink = if on { ON_ACCENT } else { DIM };
            let name = p.layout_no_wrap(self.printed(cap.index), text(9.0), ink);
            if name.size().x < key.width() {
                p.galley(key.center() - name.size() / 2.0, name, ink);
            }
            if response.clicked() && !work.places.remove(&cap.index) {
                work.places.insert(cap.index);
            }
        }
        let about = match pointed {
            Some(key) if work.places.contains(&key) => format!("{} toca esta macro", self.printed(key)),
            Some(key) => match &known.keys[key] {
                Action::Macro { index: one, .. } if *one as usize == index => format!("{} volta ao que era de fábrica", self.printed(key)),
                now => format!("{} hoje faz: {}", self.printed(key), self.does(now, known)),
            },
            None if work.places.is_empty() => "Clique na tecla que vai tocar a macro. Ela deixa de fazer o que faz hoje.".into(),
            None => {
                let keys: Vec<_> = work.places.iter().map(|key| self.printed(*key)).collect();
                format!("Marcadas: {}", names::list(&keys))
            }
        };
        let about = fitted(ui.painter(), &about, text(12.5), DIM, area.width());
        let at = pos2(area.left(), area.bottom() - 12.0);
        ui.painter().galley(at - vec2(0.0, about.size().y / 2.0), about, DIM);
    }

    /// What a key does, with the name of its macro.
    pub(super) fn does(&self, action: &Action, known: &Known) -> String {
        match action {
            Action::Macro { index, .. } => format!("macro \"{}\"", known.macro_name(*index as usize)),
            _ => names::action(action),
        }
    }

    /// The macros to choose for a key, and a new one that already has it.
    pub(super) fn macro_choice(&mut self, ui: &mut Ui, key: usize, known: &Known, current: Option<&Action>) {
        let all: Vec<_> = known.macros().collect();
        ui.add_space(12.0);
        note(
            ui,
            match all.is_empty() {
                true => "Nenhuma macro ainda. Crie uma, e ela já vem com esta tecla marcada.",
                false => "Escolha qual esta tecla toca. Como ela repete se muda em Macros.",
            },
        );
        ui.add_space(4.0);
        let on = |i: usize| matches!(current, Some(Action::Macro { index, .. }) if *index as usize == all[i]);
        let labels: Vec<_> = all.iter().map(|i| known.macro_name(*i)).collect();
        if let Some(i) = chips(ui, labels.iter().map(String::as_str), on) {
            let (mode, times) = known.repeats(all[i]);
            let note = noted(&Work {
                mode,
                times,
                ..Work::new(String::new())
            });
            self.assign(
                key,
                json!(Action::Macro {
                    index: all[i] as u32,
                    mode: note.mode,
                    count: note.count,
                }),
            );
        }
        ui.add_space(8.0);
        let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
        // The marked keys are the ones of the first layer.
        if !self.keys.with_fn && self.idle() && button_in(ui, line.with_max_x(line.left() + 220.0), "Criar para esta tecla", Kind::Plain) {
            self.add_macro(Some(key), known);
            self.go = Some(super::MACROS);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use umbra_keyboard::codec::{Info, Macro, encode_macros};

    fn known(macros: Vec<Macro>) -> Known {
        Known {
            info: Info {
                macro_bytes: 256,
                ..Default::default()
            },
            macros,
            ..Default::default()
        }
    }

    fn events(count: usize) -> Vec<MacroEvent> {
        let event = |i: usize| MacroEvent {
            id: "KeyA".into(),
            down: i.is_multiple_of(2),
            delay: 10,
        };
        (0..count).map(event).collect()
    }

    #[test]
    fn the_memory_is_counted_as_the_keyboard_does() {
        let others = vec![
            Macro { events: events(10) },
            Macro { events: Vec::new() },
            Macro { events: events(4) },
        ];
        let known = known(others.clone());
        for (index, most) in [(1, 43), (3, 43), (0, 54)] {
            let memory = memory(&known, index);
            let fits = |count: usize| {
                let mut all = others.clone();
                all.resize(all.len().max(index + 1), Macro { events: Vec::new() });
                all[index].events = events(count);
                encode_macros(&all, 256).is_ok()
            };
            let counted = |count: usize| (memory.used)(&steps(&events(count)).unwrap()) <= memory.room;
            for count in 1..70 {
                assert_eq!(fits(count), counted(count), "{index} {count}");
            }
            assert!(counted(most) && !counted(most + 1), "{index}");
        }
    }

    #[test]
    fn what_was_saved_opens_the_same() {
        let mut known = known(vec![Macro { events: events(2) }]);
        known.keys = vec![Action::Empty; 3];
        known.notes = vec![Note {
            name: "Andar".into(),
            mode: "count".into(),
            count: Some(5),
        }];
        let mut work = known.work(0).unwrap();
        assert_eq!((work.name.as_str(), work.mode, work.times), ("Andar", Mode::Times, 5));
        assert!(work.places.is_empty());
        // What the key has is what counts: the keyboard can be changed by another program.
        known.keys[2] = Action::Macro {
            index: 0,
            mode: "hold".into(),
            count: None,
        };
        work = known.work(0).unwrap();
        assert_eq!((work.mode, work.places.iter().copied().collect::<Vec<_>>()), (Mode::Hold, vec![2]));
        let body = order(0, &work);
        assert_eq!(body["events"][0], json!({ "id": "KeyA", "down": true, "delay": 10 }));
        assert_eq!((&body["note"]["mode"], &body["keys"]), (&json!("hold"), &json!([2])));
        // A step that no key of a person makes is not changed by mistake.
        known.macros[0].events[0].id = "MUTE".into();
        assert!(known.work(0).is_none());
    }
}
