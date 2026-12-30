//! Functions that need to know how deep a key is.
use egui::{Rect, Sense, Ui, UiBuilder, pos2, vec2};
use serde_json::json;
use umbra_keyboard::codec::{Action, Item, Slot, item_keys};

use super::keys::choices;
use super::link::Known;
use super::travel::measure;
use super::{Job, Page, THIRD, columns, names, title};
use crate::theme::*;
use crate::widgets::*;

/// In the order of `names::ADVANCED`: the short text of the list, and the whole explanation.
const ABOUT: [(&str, &str); 5] = [
    (
        "Duas teclas opostas juntas: qual vale?",
        "Escolha 2 teclas, como A e D. Com as duas apertadas, o teclado decide qual vale: no jogo, dá para trocar de lado na hora, sem soltar a outra.",
    ),
    (
        "Entre duas, vale a que estiver mais funda",
        "Escolha 2 teclas. Vale a que estiver mais afundada; se as duas forem até o fundo, as duas valem.",
    ),
    (
        "Tocar faz uma coisa, segurar faz outra",
        "Uma tecla com duas funções. Exemplo: Caps Lock com um toque rápido vira Esc e, segurando, vira Ctrl.",
    ),
    (
        "Um toque liga, outro desliga",
        "Um toque rápido deixa a tecla apertada sozinha, e outro solta. Segurando, ela funciona normal. Exemplo: andar no jogo sem segurar W.",
    ),
    (
        "Até 4 ações, conforme a profundidade",
        "Até 4 teclas numa só, cada uma num momento do aperto. Exemplo: apertar um pouco é W, e ir até o fundo é Shift, para correr.",
    ),
];
const SOCD: usize = 0;
const RS: usize = 1;
const MT: usize = 2;
const TGL: usize = 3;

const PRIORITIES: [(&str, &str); 4] = [
    ("last", "A última que apertei"),
    ("neutral", "Nenhuma: elas se anulam"),
    ("first", "Sempre a primeira"),
    ("second", "Sempre a segunda"),
];
const MOMENTS: [&str; 4] = ["Ao descer", "No fundo", "Saindo dele", "Ao soltar"];

/// The keys that these functions can press.
const GROUPS: [(&str, &[&str]); 6] = [
    ("Letras", &["Letras", "Números", "Símbolos"]),
    ("Edição", &["Edição", "Navegação"]),
    ("Modificadores", &["Modificadores"]),
    ("Teclas F", &["Funções F"]),
    ("Numérico", &["Teclado numérico"]),
    ("Mouse", &["Mouse"]),
];

#[derive(Clone, Default)]
struct Step {
    id: Option<String>,
    moments: [bool; 4],
    /// Pressed from the first moment to the last one.
    hold: bool,
}

/// What a list of keys is open for.
#[derive(Clone, Copy, PartialEq)]
pub enum Field {
    Tap,
    Hold,
    Step(usize),
}

/// The function being made.
pub struct Draft {
    kind: usize,
    pub keys: Vec<usize>,
    ids: Vec<Option<String>>,
    priority: usize,
    ms: i64,
    tap: Option<String>,
    hold: Option<String>,
    shallow: f64,
    deep: f64,
    steps: [Step; 4],
    pub picking: Option<Field>,
    tab: usize,
}

impl Draft {
    fn new(kind: usize) -> Self {
        Self {
            kind,
            keys: Vec::new(),
            ids: Vec::new(),
            priority: 0,
            ms: 200,
            tap: None,
            hold: None,
            shallow: 1.0,
            deep: 3.0,
            steps: Default::default(),
            picking: None,
            tab: 0,
        }
    }

    fn wanted(&self) -> usize {
        if self.kind <= RS { 2 } else { 1 }
    }

    fn field(&mut self, field: Field) -> &mut Option<String> {
        match field {
            Field::Tap => &mut self.tap,
            Field::Hold => &mut self.hold,
            Field::Step(i) => &mut self.steps[i].id,
        }
    }

    /// Adds a key, or takes it out. `id` is what it came doing.
    fn choose(&mut self, index: usize, id: Option<String>) {
        if let Some(at) = self.keys.iter().position(|key| *key == index) {
            self.keys.remove(at);
            self.ids.remove(at);
        } else {
            if self.keys.len() == self.wanted() {
                self.keys.remove(0);
                self.ids.remove(0);
            }
            self.keys.push(index);
            self.ids.push(id);
        }
        if self.wanted() == 1 {
            self.tap = self.ids.first().cloned().flatten();
        }
    }

    /// What goes to the keyboard, or what is missing.
    fn item(&self) -> Result<Item, &'static str> {
        let key = match (self.keys.len(), self.wanted()) {
            (0, 1) => return Err("Clique na tecla no desenho"),
            (0, _) => return Err("Clique nas duas teclas no desenho"),
            (1, 2) => return Err("Falta clicar na outra tecla"),
            _ => self.keys[0],
        };
        let ms = self.ms;
        if self.kind <= RS {
            let (keys, ids) = ([key, self.keys[1]], [self.ids[0].clone(), self.ids[1].clone()]);
            let priority = PRIORITIES[self.priority].0.into();
            return Ok(match self.kind {
                SOCD => Item::Socd { keys, ids, priority },
                _ => Item::Rs { keys, ids },
            });
        }
        let (tap, hold) = (self.tap.clone(), self.hold.clone());
        match self.kind {
            MT if hold.is_none() => Err("Falta escolher o que segurar faz"),
            MT if tap.is_none() => Err("Falta escolher o que o toque faz"),
            MT => Ok(Item::Mt { key, ms, hold, tap }),
            TGL if tap.is_none() => Err("Falta escolher a tecla que fica ligada"),
            TGL => Ok(Item::Tgl { key, ms, id: tap }),
            _ => {
                let slots: Vec<_> = self.steps.iter().filter_map(Step::slot).collect();
                if slots.is_empty() {
                    return Err("Falta escolher uma tecla e o momento dela");
                }
                if self.deep <= self.shallow {
                    return Err("O fundo precisa ficar abaixo do primeiro ponto");
                }
                let (shallow, deep) = (self.shallow, self.deep);
                Ok(Item::Dks { key, shallow, deep, slots })
            }
        }
    }
}

impl Step {
    fn slot(&self) -> Option<Slot> {
        let on: Vec<u8> = (0..4).filter(|i| self.moments[*i as usize]).collect();
        let (first, last) = (*on.first()?, *on.last()?);
        let spans = if self.hold {
            vec![[first, last]]
        } else {
            on.iter().map(|moment| [*moment; 2]).collect()
        };
        Some(Slot {
            id: Some(self.id.clone()?),
            spans,
        })
    }
}

impl Page {
    /// A click on a key while a function is being made.
    pub(super) fn pick(&mut self, known: &Known, index: usize) {
        let Some(draft) = &mut self.advanced else { return };
        let id = match known.default_keys.get(index) {
            Some(Action::Key { id }) => Some(id.clone()),
            _ => None,
        };
        if id.as_deref() == Some("WakeUp") {
            return self.notice.say("A tecla Fn não aceita função avançada.", false);
        }
        if let Some(field) = draft.picking.take() {
            *draft.field(field) = id;
        } else if known.advanced.iter().any(|item| item_keys(item).contains(&index)) {
            self.notice
                .say("Essa tecla já tem uma função avançada. Remova a antiga primeiro.", false);
        } else {
            draft.choose(index, id);
        }
    }

    pub(super) fn advanced_options(&mut self, ui: &mut Ui, strip: Rect, known: &Known) {
        match &self.advanced {
            None => self.advanced_list(ui, strip, known),
            Some(draft) if draft.picking.is_some() => self.advanced_key(ui, strip),
            Some(_) => self.advanced_editor(ui, strip, known),
        }
    }

    fn advanced_list(&mut self, ui: &mut Ui, strip: Rect, known: &Known) {
        let [first, second] = columns(strip, [0.5; 2]);
        block(ui, first, "kinds", |ui| {
            for (i, ((_, name), (about, _))) in names::ADVANCED.iter().zip(ABOUT).enumerate() {
                if row(ui, name, about, OPEN) {
                    self.advanced = Some(Draft::new(i));
                    self.notice.clear();
                }
            }
        });
        block(ui, second, "now", |ui| {
            title(ui, "No teclado agora", "", 0.0);
            if known.advanced.is_empty() {
                return note(ui, "Nenhuma ainda. Escolha uma ao lado para criar.");
            }
            for (i, item) in known.advanced.iter().enumerate() {
                let keys: Vec<_> = item_keys(item).into_iter().map(|key| self.printed(key)).collect();
                let (kind, about) = names::advanced(item);
                let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::hover());
                let room = area.width() - 104.0;
                let name = format!("{} · {kind}", names::list(&keys));
                for (y, words, font, color) in [(14.0, name, semibold(14.0), TEXT), (33.0, about, text(12.5), DIM)] {
                    let galley = fitted(ui.painter(), &words, font, color, room);
                    let at = pos2(area.left(), area.top() + y - galley.size().y / 2.0);
                    ui.painter().galley(at, galley, color);
                }
                let place = Rect::from_min_size(pos2(area.right() - 88.0, area.top() + 8.0), vec2(88.0, 30.0));
                let kind = if self.idle() { Kind::Danger } else { Kind::Disabled };
                if button_in(ui, place, "Remover", kind) {
                    let mut items = known.advanced.clone();
                    items.remove(i);
                    self.order("api/advanced", json!({ "items": items }), Job::Write("Função removida."));
                }
            }
        });
    }

    fn advanced_key(&mut self, ui: &mut Ui, strip: Rect) {
        let Some(draft) = &mut self.advanced else { return };
        let Some(field) = draft.picking else { return };
        let mut head = ui.new_child(UiBuilder::new().max_rect(strip).id_salt("head"));
        let right = title(&mut head, "Escolha a tecla", "Aqui ou no desenho", 100.0);
        if button_in(&mut head, right.shrink2(vec2(0.0, 1.0)), "Voltar", Kind::Plain) {
            draft.picking = None;
        }
        let rest = strip.with_min_y(strip.top() + 44.0);
        let mut head = ui.new_child(UiBuilder::new().max_rect(rest).id_salt("tabs"));
        if let Some(i) = segments(&mut head, &GROUPS.map(|(name, _)| name), |i| i == draft.tab) {
            draft.tab = i;
        }
        let tab = draft.tab;
        block(ui, rest.with_min_y(rest.top() + 36.0), ("choices", tab), |ui| {
            if let Some(id) = choices(ui, GROUPS[tab].1, draft.field(field).as_deref()) {
                *draft.field(field) = Some(id.into());
                draft.picking = None;
            }
        });
    }

    fn advanced_editor(&mut self, ui: &mut Ui, strip: Rect, known: &Known) {
        let idle = self.idle();
        let keys = self.advanced.iter().flat_map(|draft| &draft.keys);
        let chosen: Vec<_> = keys.map(|key| self.printed(*key)).collect();
        let Some(draft) = &mut self.advanced else { return };
        let (name, about) = (names::ADVANCED[draft.kind].1, ABOUT[draft.kind].1);
        let item = draft.item();
        let state = match &item {
            Err(missing) => (*missing).into(),
            Ok(_) if chosen.len() == 2 => format!("Teclas {}", names::list(&chosen)),
            Ok(_) => format!("Tecla {}", chosen[0]),
        };
        let mut head = ui.new_child(UiBuilder::new().max_rect(strip).id_salt("head"));
        let right = title(&mut head, name, &state, 260.0).shrink2(vec2(0.0, 1.0));
        let close = button_in(&mut head, right.with_max_x(right.left() + 96.0), "Cancelar", Kind::Plain);
        let kind = if item.is_ok() && idle { Kind::Strong } else { Kind::Disabled };
        let save = button_in(&mut head, right.with_min_x(right.left() + 104.0), "Salvar no teclado", kind);

        let rest = strip.with_min_y(strip.top() + 44.0);
        let deep = draft.kind > TGL;
        let [first, second, third] = columns(rest, if deep { [0.29, 0.35, 0.36] } else { [THIRD; 3] });
        let info = &known.info;
        block(ui, first, "about", |ui| {
            note(ui, about);
            if deep {
                let step = info.step_mm;
                measure(ui, "Primeiro ponto", &mut draft.shallow, [5, info.travel_max - 1], step);
                measure(ui, "Fundo", &mut draft.deep, [6, info.travel_max], step);
            }
        });
        match draft.kind {
            SOCD => {
                block(ui, second, "priority", |ui| {
                    for (i, (_, name)) in PRIORITIES.iter().enumerate() {
                        if row(ui, name, "", if draft.priority == i { CHECK } else { "" }) {
                            draft.priority = i;
                        }
                    }
                });
                block(ui, third, "warning", |ui| {
                    group(ui, "Cuidado em jogos online");
                    note(
                        ui,
                        "O CS2 expulsa da partida quem usa isso nos servidores oficiais, e outros jogos podem ter regra parecida.",
                    );
                });
            }
            RS => {}
            MT | TGL => {
                let name = |id: &Option<String>| id.as_deref().map_or("Escolher", names::label);
                block(ui, second, "functions", |ui| {
                    if draft.kind == TGL {
                        if row(ui, "Tecla que fica ligada", name(&draft.tap), OPEN) {
                            draft.picking = Some(Field::Tap);
                        }
                        return;
                    }
                    if row(ui, "Tocar rápido", name(&draft.tap), OPEN) {
                        draft.picking = Some(Field::Tap);
                    }
                    if row(ui, "Segurar", name(&draft.hold), OPEN) {
                        draft.picking = Some(Field::Hold);
                    }
                });
                block(ui, third, "time", |ui| {
                    let at = (draft.ms - 50) as f32 / 950.0;
                    if let Some(new) = slider(ui, "Vira segurar depois de", &format!("{} ms", draft.ms), at) {
                        draft.ms = 50 + (new * 95.0).round() as i64 * 10;
                    }
                });
            }
            _ => block(ui, second.union(third), "steps", |ui| {
                for (i, step) in draft.steps.iter_mut().enumerate() {
                    let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::hover());
                    let line = line.with_max_y(line.bottom() - 6.0);
                    let narrow = line.width() < 560.0;
                    let (left, right) = if narrow { (100.0, 44.0) } else { (128.0, 88.0) };
                    let name = step.id.as_deref().map_or("Escolher tecla", names::label);
                    if button_in(ui, line.with_max_x(line.left() + left), name, Kind::Plain) {
                        draft.picking = Some(Field::Step(i));
                    }
                    let place = line.with_min_x(line.left() + left + 8.0).with_max_x(line.right() - right - 8.0);
                    let mut moments = ui.new_child(UiBuilder::new().max_rect(place).id_salt(i));
                    if let Some(moment) = segments(&mut moments, &MOMENTS, |moment| step.moments[moment]) {
                        step.moments[moment] ^= true;
                    }
                    let many = step.moments.iter().filter(|on| **on).count() > 1;
                    step.hold &= many;
                    let place = line.with_min_x(line.right() - right);
                    let color = if many { DIM } else { GRAY };
                    let at = place.left_center() + vec2(4.0, 0.0);
                    if !narrow {
                        ui.painter().text(at, egui::Align2::LEFT_CENTER, "Manter", text(12.5), color);
                    }
                    if switch_in(ui, place, step.hold, many) {
                        step.hold ^= true;
                    }
                }
                note(
                    ui,
                    "Marque quando cada tecla dispara. A chave no fim da linha mantém ela apertada do primeiro ao último momento.",
                );
            }),
        }
        if close {
            self.advanced = None;
        } else if save && let Ok(item) = item {
            let items: Vec<_> = known.advanced.iter().cloned().chain([item]).collect();
            self.order("api/advanced", json!({ "items": items }), Job::Finish("Função salva no teclado."));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use umbra_keyboard::codec::{Info, encode_advanced};

    fn info() -> Info {
        Info {
            step_mm: 0.1,
            travel_max: 35,
            advanced_bytes: 1024,
            ..Default::default()
        }
    }

    fn accepted(item: Item) -> bool {
        let keymap = [0x10, 0, 4].repeat(80);
        encode_advanced(&[item], &keymap, &keymap, &info()).is_ok()
    }

    #[test]
    fn the_keyboard_takes_every_key_that_can_be_chosen() {
        for entry in GROUPS.iter().flat_map(|(_, groups)| *groups).flat_map(|group| names::of(group)) {
            let id = Some(entry.id.clone());
            assert!(accepted(Item::Tgl { key: 0, ms: 200, id }), "{}", entry.id);
        }
    }

    #[test]
    fn each_function_says_what_is_missing_until_it_is_ready() {
        let id = |name: &str| Some(name.to_owned());
        for kind in 0..5 {
            let mut draft = Draft::new(kind);
            assert!(draft.item().is_err());
            draft.choose(31, id("KeyA"));
            if kind <= RS {
                assert_eq!(draft.item(), Err("Falta clicar na outra tecla"));
                draft.choose(33, id("KeyD"));
                draft.choose(32, id("KeyS")); // the oldest leaves
                assert_eq!(draft.keys, [33, 32]);
            }
            if kind == MT {
                assert_eq!(draft.item(), Err("Falta escolher o que segurar faz"));
                draft.hold = id("ControlLeft");
            }
            if kind > TGL {
                draft.steps[1].id = id("ShiftLeft");
                assert!(draft.item().is_err());
                draft.steps[1].moments = [true, false, true, false];
                draft.steps[1].hold = true;
            }
            let item = draft.item().unwrap();
            if let Item::Dks { slots, .. } = &item {
                assert_eq!(slots[0].spans, [[0, 2]]);
            }
            assert!(accepted(item));
        }
    }
}
