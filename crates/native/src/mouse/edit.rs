//! What is being changed, until it is sent to the mouse.
use std::time::{Duration, Instant};

use egui::{Align2, Area, CornerRadius, Id, Key, Order as Layer, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use serde_json::{Value, json};

use super::macros::Recorder;
use super::sensor::Meter;
use super::settings::{Button, Macro, Settings};
use crate::devices::{Answer, EXPORT, IMPORT, Light, News, Order};
use crate::names;
use crate::theme::*;
use crate::widgets::{Kind, button_in, field_in};

/// The list of functions that is open for a button.
#[derive(Clone, Copy, PartialEq)]
pub enum Group {
    Keys,
    /// One of `names::GROUPS`.
    Functions(usize),
    Macros,
}

/// Where the keys the person presses go, instead of moving through the screen.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Listen {
    #[default]
    Off,
    Combination,
    Macro,
}

pub struct Press {
    pub key: u8,
    pub down: bool,
    pub at: Instant,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Then {
    SelectProfile(usize),
    CreateProfile,
    RenameProfile,
    DeleteProfile,
    DeleteMacro,
}

/// Something to confirm, or to name.
pub struct Question {
    pub text: String,
    pub name: Option<String>,
    pub yes: &'static str,
    pub then: Then,
    /// Not on the screen yet.
    pub fresh: bool,
}

impl Question {
    pub fn new(text: impl Into<String>, yes: &'static str, then: Then) -> Self {
        Self {
            text: text.into(),
            name: None,
            yes,
            then,
            fresh: true,
        }
    }

    pub fn named(self, name: String) -> Self {
        Self { name: Some(name), ..self }
    }
}

struct Notice {
    text: String,
    good: bool,
    until: Instant,
}

#[derive(Default)]
pub struct Edit {
    pub draft: Settings,
    /// The draft came from what is saved. Before that, nothing can be changed.
    pub loaded: bool,
    pub group: Option<Group>,
    /// The macro on the screen.
    pub chosen: Option<String>,
    /// The list of keys to add to the macro is open.
    pub picking: bool,
    /// The DPI stage whose color is being chosen.
    pub coloring: Option<usize>,
    pub listen: Listen,
    /// Ctrl, Shift, Alt and Win while a combination is being pressed.
    held: u8,
    pub recorder: Recorder,
    pub meter: Meter,
    pub question: Option<Question>,
    /// The mouse is receiving the settings.
    pub busy: bool,
    notice: Option<Notice>,
    pub keys: Vec<Press>,
    pub orders: Vec<Order>,
    /// The section to open next.
    pub go: Option<usize>,
}

impl Edit {
    pub fn order(&mut self, path: &'static str, body: Value) {
        self.orders.push(Order { path, body });
    }

    pub fn say(&mut self, text: impl Into<String>, good: bool) {
        self.notice = Some(Notice {
            text: text.into(),
            good,
            until: Instant::now() + Duration::from_secs(5),
        });
    }

    /// The profile that is saved, the first time it is known.
    pub fn follow(&mut self, news: &News) {
        if !self.loaded && !news.mouse.profiles.is_empty() {
            self.loaded = true;
            self.load(news);
        }
    }

    fn load(&mut self, news: &News) {
        if let Some(saved) = &news.mouse.saved {
            self.replace(saved.clone());
        }
    }

    fn replace(&mut self, settings: Settings) {
        self.rest();
        self.draft = settings;
        self.chosen = self.draft.macros.first().map(|one| one.id.clone());
    }

    /// Closes what was open and stops listening to the keyboard.
    pub fn rest(&mut self) {
        (self.group, self.picking, self.coloring) = (None, false, None);
        self.meter.on = false;
        self.quiet();
    }

    pub fn quiet(&mut self) {
        self.listen = Listen::Off;
        self.held = 0;
        self.keys.clear();
    }

    pub fn macro_on_screen(&mut self) -> Option<&mut Macro> {
        let chosen = self.chosen.as_ref()?;
        self.draft.macros.iter_mut().find(|one| one.id == *chosen)
    }

    pub fn unsaved(&self, news: &News) -> bool {
        news.mouse.saved.as_ref().is_some_and(|saved| *saved != self.draft)
    }

    /// The keys pressed since the last picture.
    pub fn hear(&mut self, selected: Option<usize>) {
        for press in std::mem::take(&mut self.keys) {
            match (self.listen, selected) {
                (Listen::Macro, _) => self.record(press),
                (Listen::Combination, _) if names::HOLDERS.contains(&press.key) => {
                    let bit = 1 << ((press.key - names::HOLDERS.start) % 4);
                    self.held = if press.down { self.held | bit } else { self.held & !bit };
                }
                (Listen::Combination, Some(button)) if press.down => {
                    self.draft.buttons[button] = Button::keys(self.held, press.key);
                    self.quiet();
                    return;
                }
                _ => {}
            }
        }
    }

    pub fn receive(&mut self, answer: Answer, news: &News) {
        let failed = |what: &str, why: &str| format!("{what}: {why}.");
        let path = answer.order.path;
        if path == "api/apply" {
            self.busy = false;
        }
        let result = match answer.result {
            Ok(result) => result,
            Err(why) => {
                let what = if path == "api/apply" {
                    "Não deu para aplicar"
                } else {
                    "Não deu certo"
                };
                return self.say(failed(what, &why), false);
            }
        };
        match path {
            "api/apply" if result["ok"] == true => self.say("O mouse confirmou. Tudo aplicado.", true),
            "api/apply" => self.say("O mouse não respondeu. Mexa nele para acordar e tente de novo.", false),
            "api/profile" if answer.order.body["op"] != "rename" => self.load(news),
            IMPORT if !result.is_null() => {
                self.load(news);
                self.say("Perfil importado.", true);
            }
            EXPORT if !result.is_null() => self.say("Perfil exportado.", true),
            "api/defaults" | "api/import" => match Settings::read(&result["settings"]) {
                Some(settings) => {
                    self.replace(settings);
                    self.say("Carregado. Aplique para enviar ao mouse.", true);
                }
                None => self.say("Não consegui ler o arquivo do programa original.", false),
            },
            _ => {}
        }
    }

    fn apply(&mut self) {
        self.quiet();
        if let Some(problem) = self.draft.problem() {
            return self.say(problem, false);
        }
        self.busy = true;
        self.notice = None;
        self.order("api/apply", json!({ "settings": self.draft }));
    }

    /// The end of the menu: what is missing in the mouse, and the button that sends it.
    pub fn footer(&mut self, ui: &mut Ui, side: Rect, news: &News) {
        let applied = news.mouse.applied.as_ref();
        let dirty = self.loaded && applied != Some(&self.draft);
        let plugged = news.statuses[0].light != Light::Off;
        let area = Rect::from_min_max(pos2(side.left() + 18.0, side.top()), side.max - vec2(18.0, 14.0));
        let line = |up: f32| Rect::from_min_size(pos2(area.left(), area.bottom() - up), vec2(area.width(), 32.0));

        let ready = dirty && plugged && !self.busy;
        let name = if self.busy { "Enviando…" } else { "Aplicar" };
        if button_in(ui, line(32.0), name, if ready { Kind::Strong } else { Kind::Disabled }) {
            self.apply();
        }
        let undo = dirty && !self.busy && applied.is_some();
        if undo && button_in(ui, line(72.0), "Descartar", Kind::Plain) {
            self.replace(applied.expect("checked above").clone());
        }

        let now = Instant::now();
        self.notice.take_if(|notice| notice.until <= now);
        let (about, color) = match &self.notice {
            Some(notice) => {
                ui.ctx().request_repaint_after(notice.until - now);
                (notice.text.as_str(), if notice.good { GREEN } else { RED })
            }
            None if dirty && plugged && !self.busy => ("Alterações ainda não estão no mouse", DIM),
            None if dirty && !self.busy => ("Conecte o receptor para aplicar", DIM),
            None => return,
        };
        let galley = ui.painter().layout(about.into(), text(12.5), color, area.width());
        let bottom = if undo { line(72.0) } else { line(32.0) }.top() - 10.0;
        ui.painter().galley(pos2(area.left(), bottom - galley.size().y), galley, color);
    }

    /// The question, over everything else in the sheet.
    pub fn ask(&mut self, ui: &mut Ui, sheet: Rect, round: CornerRadius) {
        let Some(question) = &mut self.question else { return };
        let mut answer = None;
        Area::new(Id::new("question"))
            .order(Layer::Foreground)
            .fixed_pos(sheet.min)
            .show(ui.ctx(), |ui| {
                ui.allocate_rect(sheet, Sense::click_and_drag());
                ui.painter().rect_filled(sheet, round, egui::Color32::from_black_alpha(170));
                let height = if question.name.is_some() { 158.0 } else { 112.0 };
                let card = Rect::from_center_size(sheet.center(), vec2(360.0, height));
                ui.painter().rect(card, 14, WINDOW, Stroke::new(1.0, BORDER), StrokeKind::Inside);
                let inside = card.shrink(20.0);
                let galley = ui.painter().layout(question.text.clone(), semibold(14.0), TEXT, inside.width());
                ui.painter().galley(inside.min, galley, TEXT);
                if let Some(name) = &mut question.name {
                    let place = Rect::from_min_size(inside.min + vec2(0.0, 32.0), vec2(inside.width(), 34.0));
                    let field = field_in(ui, place, name, 40);
                    if question.fresh {
                        field.request_focus();
                    }
                } else if question.fresh
                    && let Some(focused) = ui.memory(|memory| memory.focused())
                {
                    ui.memory_mut(|memory| memory.surrender_focus(focused));
                }
                // The Enter that opened the question does not answer it.
                let fresh = std::mem::take(&mut question.fresh);
                let pressed = |ui: &Ui, key| !fresh && ui.input(|input| input.key_pressed(key));
                let half = vec2((inside.width() - 8.0) / 2.0, 32.0);
                let left = Rect::from_min_size(pos2(inside.left(), inside.bottom() - 32.0), half);
                if button_in(ui, left, "Cancelar", Kind::Plain) || pressed(ui, Key::Escape) {
                    answer = Some(false);
                }
                let named = question.name.as_ref().is_none_or(|name| !name.trim().is_empty());
                let kind = if named { Kind::Strong } else { Kind::Disabled };
                let right = left.translate(vec2(half.x + 8.0, 0.0));
                let enter = named && pressed(ui, Key::Enter);
                if button_in(ui, right, question.yes, kind) || enter {
                    answer = Some(true);
                }
            });
        let Some(yes) = answer else { return };
        let question = self.question.take().expect("checked above");
        if yes {
            self.agreed(question);
        }
    }

    fn agreed(&mut self, question: Question) {
        let name = question.name.unwrap_or_default().trim().to_string();
        match question.then {
            Then::SelectProfile(index) => self.select_profile(index),
            Then::CreateProfile => match self.draft.problem() {
                Some(problem) => self.say(problem, false),
                None => self.order("api/profile", json!({ "op": "create", "name": name, "settings": self.draft })),
            },
            Then::RenameProfile => self.order("api/profile", json!({ "op": "rename", "name": name })),
            Then::DeleteProfile => self.order("api/profile", json!({ "op": "delete" })),
            Then::DeleteMacro => self.delete_macro(),
        }
    }
}

/// Small titles over the lists, aligned with the sheet's own.
pub fn title(ui: &Ui, column: Rect, name: &str, about: &str, back: bool) {
    let p = ui.painter();
    let x = column.left() + PAD;
    let width = column.width() - 2.0 * PAD;
    let shift = if back { 20.0 } else { 0.0 };
    if back {
        p.text(pos2(x, column.top() + 31.0), Align2::LEFT_CENTER, "\u{E76B}", icon(12.0), DIM);
    }
    let name = crate::widgets::fitted(p, name, semibold(16.0), TEXT, width - shift);
    p.galley(pos2(x + shift, column.top() + 30.0 - name.size().y / 2.0), name, TEXT);
    let about = crate::widgets::fitted(p, about, text(13.0), DIM, width);
    p.galley(pos2(x, column.top() + 56.0 - about.size().y / 2.0), about, DIM);
}
