//! What is being changed, until it is sent to the mouse.
use egui::{Align2, CornerRadius, Rect, Ui, pos2, vec2};
use serde_json::{Value, json};

use super::sensor::Meter;
use super::settings::{Button, Settings};
use crate::devices::{Answer, Device, EXPORT, IMPORT, Light, News, Order};
use crate::dialog::{self, Notice, Question};
use crate::steps::{Holding, Listen, Press};
use crate::studio::Studio;
use crate::theme::*;
use crate::widgets::{Kind, button_in};

/// The list of functions that is open for a button.
#[derive(Clone, Copy, PartialEq)]
pub enum Group {
    Keys,
    /// One of `names::GROUPS`.
    Functions(usize),
    Macros,
}

#[derive(Clone, PartialEq)]
pub enum Then {
    SelectProfile(usize),
    CreateProfile,
    RenameProfile,
    DeleteProfile,
    DeleteMacro(String),
    /// Closes the macro without saving it.
    LeaveMacro,
    /// And the program too.
    Close,
}

#[derive(Default)]
pub struct Edit {
    pub draft: Settings,
    /// The draft came from what is saved. Before that, nothing can be changed.
    pub loaded: bool,
    /// The one open in the menu.
    pub section: usize,
    pub group: Option<Group>,
    /// The macro being made or changed, and which one it is.
    pub studio: Option<(String, Studio)>,
    /// The buttons of the macro under the pointer, in the list.
    pub pointed: Vec<usize>,
    /// The DPI stage whose color is being chosen.
    pub coloring: Option<usize>,
    pub listen: Listen,
    held: Holding,
    pub meter: Meter,
    pub question: Option<Question<Then>>,
    /// The mouse is receiving the settings.
    pub busy: bool,
    notice: Notice,
    pub keys: Vec<Press>,
    pub orders: Vec<Order>,
    /// The section to open next.
    pub go: Option<usize>,
    /// The person wants to close the program, even with a macro that is not saved.
    pub close: bool,
}

impl Edit {
    pub fn order(&mut self, path: &'static str, body: Value) {
        let to = Device::Mouse;
        self.orders.push(Order { to, path, body });
    }

    pub fn say(&mut self, text: impl Into<String>, good: bool) {
        self.notice.say(text, good);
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
        self.studio = None;
        self.draft = settings;
    }

    /// Closes what was open and stops listening to the keyboard. A macro that is not saved waits for the person.
    pub fn rest(&mut self) {
        (self.group, self.coloring) = (None, None);
        self.meter.on = false;
        self.quiet();
    }

    pub fn quiet(&mut self) {
        self.listen = Listen::Off;
        self.held = Holding::default();
        self.keys.clear();
        if let Some((_, studio)) = &mut self.studio {
            studio.stop();
        }
    }

    pub fn listening(&self) -> bool {
        self.listen != Listen::Off || self.studio.as_ref().is_some_and(|(_, studio)| studio.recording)
    }

    /// There is a macro with changes that are only on the screen.
    pub fn macro_unsaved(&self) -> bool {
        self.studio.as_ref().is_some_and(|(_, studio)| studio.dirty())
    }

    pub fn unsaved(&self, news: &News) -> bool {
        self.macro_unsaved() || news.mouse.saved.as_ref().is_some_and(|saved| *saved != self.draft)
    }

    /// The keys pressed since the last picture.
    pub fn hear(&mut self, selected: Option<usize>) {
        for press in std::mem::take(&mut self.keys) {
            self.record(&press);
            if let (Listen::Combination, Some(button)) = (self.listen, selected)
                && let Some((mods, key)) = self.held.hear(&press)
            {
                self.draft.buttons[button] = Button::keys(mods, key);
                self.quiet();
                return;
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
                let what = match path {
                    "api/apply" => "Não deu para aplicar",
                    "api/save" => "Não deu para salvar",
                    _ => "Não deu certo",
                };
                return self.say(failed(what, &why), false);
            }
        };
        match path {
            "api/apply" if result["ok"] == true => self.say("O mouse confirmou. Tudo aplicado.", true),
            "api/apply" => self.say("O mouse não respondeu. Mexa nele para acordar e tente de novo.", false),
            "api/save" => self.say("Salvo no computador.", true),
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
        self.notice.clear();
        self.order("api/apply", json!({ "settings": self.draft }));
    }

    /// The end of the menu: what is missing in the mouse, and the button that sends it.
    pub fn footer(&mut self, ui: &mut Ui, side: Rect, news: &News) {
        let applied = news.mouse.applied.as_ref();
        let dirty = self.loaded && applied.map(Settings::sent) != Some(self.draft.sent());
        let plugged = news.statuses[0].light != Light::Off;
        let area = Rect::from_min_max(pos2(side.left() + 18.0, side.top()), side.max - vec2(18.0, 14.0));
        let line = |up: f32| Rect::from_min_size(pos2(area.left(), area.bottom() - up), vec2(area.width(), 32.0));

        // The macro on the screen has its own buttons.
        if self.studio.is_some() && self.section == super::MACROS {
            if let Some((about, color)) = self.notice.now(ui) {
                let galley = ui.painter().layout(about.into(), text(12.5), color, area.width());
                let corner = pos2(area.left(), area.bottom() - galley.size().y);
                ui.painter().galley(corner, galley, color);
            }
            return;
        }
        let ready = dirty && plugged && !self.busy;
        let name = if self.busy { "Enviando…" } else { "Aplicar" };
        if button_in(ui, line(32.0), name, if ready { Kind::Strong } else { Kind::Disabled }) {
            self.apply();
        }
        let undo = dirty && !self.busy && applied.is_some();
        if undo && button_in(ui, line(72.0), "Descartar", Kind::Plain) {
            // The macros are saved apart, and stay.
            let macros = news.mouse.saved.as_ref().map(|saved| saved.macros.clone());
            let mut back = applied.expect("checked above").clone();
            for one in macros.into_iter().flatten() {
                if !back.macros.iter().any(|known| known.id == one.id) {
                    back.macros.push(one);
                }
            }
            self.replace(back);
        }

        let notice = self.notice.now(ui);
        let answer = notice.is_some();
        let (about, color) = match notice {
            Some(notice) => notice,
            None if dirty && plugged && !self.busy => ("Alterações ainda não estão no mouse", DIM),
            None if dirty && !self.busy => ("Conecte o receptor para aplicar", DIM),
            None => return,
        };
        let galley = ui.painter().layout(about.into(), text(12.5), color, area.width());
        let bottom = if undo { line(72.0) } else { line(32.0) }.top() - 10.0;
        let place = Rect::from_min_size(pos2(area.left(), bottom - galley.size().y), galley.size());
        // In a small window the menu comes down to here: the buttons say enough, and only an answer goes over it.
        if place.top() < area.top() {
            if !answer {
                return;
            }
            ui.painter().rect_filled(place.expand2(vec2(10.0, 6.0)), 7, WINDOW);
        }
        ui.painter().galley(place.min, galley, color);
    }

    /// The question, over everything else in the sheet.
    pub fn ask(&mut self, ui: &mut Ui, sheet: Rect, round: CornerRadius, news: &News) {
        if let Some(question) = dialog::ask(&mut self.question, ui, sheet, round) {
            self.agreed(question, news);
        }
    }

    fn agreed(&mut self, question: Question<Then>, news: &News) {
        let name = question.name.unwrap_or_default().trim().to_string();
        match question.then {
            Then::SelectProfile(index) => self.select_profile(index),
            Then::CreateProfile => match self.draft.problem() {
                Some(problem) => self.say(problem, false),
                None => self.order("api/profile", json!({ "op": "create", "name": name, "settings": self.draft })),
            },
            Then::RenameProfile => self.order("api/profile", json!({ "op": "rename", "name": name })),
            Then::DeleteProfile => self.order("api/profile", json!({ "op": "delete" })),
            Then::DeleteMacro(id) => self.delete_macro(&id, news),
            Then::LeaveMacro => self.studio = None,
            Then::Close => self.close = true,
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
