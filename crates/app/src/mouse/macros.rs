//! Sequences of keys and clicks, recorded in the mouse.
use std::time::{SystemTime, UNIX_EPOCH};

use egui::{Align2, CursorIcon, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use serde_json::json;
use umbra_mouse::protocol::MACRO_BYTES;

use super::BUTTONS;
use super::edit::{Edit, Then};
use super::settings::{Button, Macro, Settings, Step, bytes};
use crate::devices::{Light, News};
use crate::dialog::Question;
use crate::names;
use crate::steps::{self, Press};
use crate::studio::{self, About, Memory, Studio, Wish, Work};
use crate::theme::*;
use crate::widgets::*;

fn memory() -> Memory<fn(&[Step]) -> usize> {
    Memory {
        used: bytes,
        room: MACRO_BYTES,
    }
}

/// Puts a macro in the settings, or takes it out, and changes only the buttons that play it.
fn put(settings: &mut Settings, id: &str, work: Option<&Work>) {
    let at = settings.macros.iter().position(|one| one.id == id);
    match (work, at) {
        (Some(work), at) => {
            let one = Macro {
                id: id.into(),
                name: work.name.clone(),
                mode: work.mode,
                repeat: work.times,
                events: work.events.clone(),
            };
            match at {
                Some(at) => settings.macros[at] = one,
                None => settings.macros.push(one),
            }
        }
        (None, Some(at)) => _ = settings.macros.remove(at),
        (None, None) => {}
    }
    for (i, button) in settings.buttons.iter_mut().enumerate() {
        match work.is_some_and(|work| work.places.contains(&i)) {
            true => *button = Button::of_macro(id),
            false if button.plays(id) => *button = Button::factory(i),
            false => {}
        }
    }
}

impl Settings {
    fn work(&self, one: &Macro) -> Work {
        Work {
            name: one.name.clone(),
            mode: one.mode,
            times: one.repeat,
            events: one.events.clone(),
            places: (0..self.buttons.len()).filter(|i| self.buttons[*i].plays(&one.id)).collect(),
        }
    }
}

impl Edit {
    /// Opens a new macro, that can already have a button.
    pub fn add_macro(&mut self, button: Option<usize>) {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        self.quiet();
        let taken = |name: &String| self.draft.macros.iter().any(|one| one.name == *name);
        let name = (1..).map(|i| format!("Macro {i}")).find(|name| !taken(name));
        let mut work = Work::new(name.unwrap_or_default());
        work.places.extend(button);
        self.studio = Some((format!("m{:x}", now.as_millis()), Studio::new(work, true)));
    }

    fn open_macro(&mut self, id: &str) {
        self.quiet();
        if let Some(one) = self.draft.macros.iter().find(|one| one.id == id) {
            self.studio = Some((id.into(), Studio::new(self.draft.work(one), false)));
        }
    }

    /// Changes one macro in what is saved and on the screen. The mouse only has to know if a button plays it.
    fn store(&mut self, id: &str, work: Option<&Work>, news: &News) -> bool {
        let saved = news.mouse.saved.as_ref().unwrap_or(&self.draft);
        let mut next = saved.clone();
        put(&mut next, id, work);
        if let Some(problem) = next.problem() {
            self.say(problem, false);
            return false;
        }
        let plugged = news.statuses[0].light != Light::Off;
        let path = if plugged && next.sent() != saved.sent() {
            self.busy = true;
            "api/apply"
        } else {
            "api/save"
        };
        put(&mut self.draft, id, work);
        self.order(path, json!({ "settings": next }));
        true
    }

    pub fn delete_macro(&mut self, id: &str, news: &News) {
        if self.store(id, None, news) {
            self.studio = None;
        }
    }

    fn save_macro(&mut self, news: &News) {
        let Some((id, studio)) = self.studio.take() else { return };
        let mut work = studio.work.clone();
        work.name = match work.name.trim() {
            "" => "Sem nome".into(),
            name => name.into(),
        };
        if !self.store(&id, Some(&work), news) {
            self.studio = Some((id, studio));
        }
    }

    pub fn record(&mut self, press: &Press) {
        if let Some((_, studio)) = &mut self.studio
            && !studio.hear(press, &memory())
        {
            self.say("A memória dessa macro encheu.", false);
        }
    }

    /// The saved macros, in the column at the right.
    pub fn macro_options(&mut self, ui: &mut Ui) {
        self.pointed.clear();
        if buttons(ui, [("Nova macro", Kind::Strong)]).is_some() {
            self.add_macro(None);
        }
        ui.add_space(8.0);
        let width = ui.available_width();
        if self.draft.macros.is_empty() {
            let (area, _) = ui.allocate_exact_size(vec2(width, 104.0), Sense::hover());
            let about = "Grave uma sequência de teclas e cliques uma vez, e um botão só repete tudo para você.";
            return studio::none(ui, area, about);
        }
        let mut wish = None;
        for one in &self.draft.macros {
            let work = self.draft.work(one);
            let places: Vec<_> = work.places.iter().map(|i| BUTTONS[*i].0).collect();
            let (area, _) = ui.allocate_exact_size(vec2(width, studio::SAVED), Sense::hover());
            let about = work.about(&steps::BUTTON);
            let (clicked, hovered) = studio::saved(ui, area, &one.name, &about, &places.join(", "));
            wish = clicked.map(|clicked| (one.id.clone(), clicked)).or(wish);
            if hovered {
                self.pointed = work.places.into_iter().collect();
            }
            ui.add_space(8.0);
        }
        match wish {
            Some((id, Wish::Delete)) => self.ask_to_delete(&id),
            Some((id, _)) => self.open_macro(&id),
            None => {}
        }
    }

    fn ask_to_delete(&mut self, id: &str) {
        let Some(one) = self.draft.macros.iter().find(|one| one.id == id) else {
            return;
        };
        let places: Vec<_> = self.draft.work(one).places.iter().map(|i| BUTTONS[*i].0).collect();
        let text = match places.is_empty() {
            true => format!("Excluir a macro \"{}\"?", one.name),
            false => format!(
                "Excluir a macro \"{}\"? Ela está em: {}. O botão volta ao que era de fábrica.",
                one.name,
                places.join(", ")
            ),
        };
        self.question = Some(Question::new(text, "Excluir", Then::DeleteMacro(id.into())));
    }

    pub fn ask_to_close(&mut self) {
        let text = "Fechar o Umbra sem salvar a macro? O que você mudou nela se perde.";
        self.question = Some(Question::new(text, "Fechar sem salvar", Then::Close));
    }

    /// The macro that is open, over the whole sheet.
    pub fn macro_studio(&mut self, ui: &mut Ui, sheet: Rect, news: &News) {
        let Some((id, studio)) = &mut self.studio else { return };
        let plugged = news.statuses[0].light != Light::Off;
        let saved = news.mouse.saved.as_ref().unwrap_or(&self.draft);
        let mut next = saved.clone();
        put(&mut next, id, Some(&studio.work));
        let used = !studio.work.places.is_empty() || next.sent() != saved.sent();
        let (save, hint) = match (used, plugged) {
            (true, true) if !studio.dirty() => ("Salvar e usar", "Já está no mouse, pronta para usar."),
            (false, _) if !studio.dirty() => ("Salvar", "Guardada no computador. Marque um botão para usar."),
            (false, _) => ("Salvar", "Sem botão marcado, ela fica guardada no computador para usar depois."),
            (true, true) => ("Salvar e usar", "Vai para o mouse na hora e fica salva no perfil."),
            (true, false) => ("Salvar", "O mouse está desligado: fica salva, e é só aplicar quando ele voltar."),
        };
        let about = About {
            words: &steps::BUTTON,
            clicks: true,
            longest: 25000,
            problem: next.problem().filter(|_| !studio.work.events.is_empty()),
            save,
            hint,
            busy: self.busy || self.question.is_some(),
        };
        let wish = studio.draw(ui, sheet, &about, &memory(), |ui, work| places(ui, work, id, &self.draft));
        let id = id.clone();
        match wish {
            Some(Wish::Save) => self.save_macro(news),
            Some(Wish::Delete) => self.ask_to_delete(&id),
            Some(Wish::Back) if self.macro_unsaved() => {
                let text = "Sair sem salvar? O que você mudou nesta macro se perde.";
                self.question = Some(Question::new(text, "Sair sem salvar", Then::LeaveMacro));
            }
            Some(Wish::Back) => self.studio = None,
            None => {}
        }
    }
}

/// The buttons of the mouse, two in each line, with what each one does today.
fn places(ui: &mut Ui, work: &mut Work, id: &str, draft: &Settings) {
    const GAP: f32 = 8.0;
    let (start, wide) = (ui.cursor().min, (ui.available_width() - GAP) / 2.0);
    for (i, (name, ..)) in BUTTONS.iter().enumerate() {
        let corner = start + vec2((wide + GAP) * (i % 2) as f32, (50.0 + GAP) * (i / 2) as f32);
        let area = Rect::from_min_size(corner, vec2(wide, 50.0));
        let response = ui.interact(area, ui.id().with(("place", i)), Sense::click());
        let on = work.places.contains(&i);
        let chosen = ui.animate_bool_with_time(response.id.with("on"), on, 0.14);
        let hot = hover(ui, &response);
        if response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let accent = tint(ui);
        let p = ui.painter();
        let border = BORDER.lerp_to_gamma(GRAY, hot).lerp_to_gamma(accent, chosen);
        let fill = CARD.lerp_to_gamma(CARD_HOVER, hot.max(chosen));
        p.rect(area, 10, fill, Stroke::new(1.0 + 0.5 * chosen, border), StrokeKind::Inside);
        let now = match &draft.buttons[i] {
            _ if on => "Toca esta macro".into(),
            button if button.plays(id) => format!("Volta a ser: {}", names::button(&Button::factory(i), draft)),
            button => format!("Hoje: {}", names::button(button, draft)),
        };
        for (words, font, color, y) in [
            (*name, semibold(13.0), TEXT, 17.0),
            (&now, text(12.0), DIM.lerp_to_gamma(accent, chosen), 34.0),
        ] {
            let line = fitted(p, words, font, color, wide - 42.0);
            p.galley(area.min + vec2(12.0, y - line.size().y / 2.0), line, color);
        }
        if on {
            let at = pos2(area.right() - 18.0, area.center().y);
            p.text(at, Align2::CENTER_CENTER, CHECK, icon(13.0), accent);
        }
        if response.clicked() && !work.places.remove(&i) {
            work.places.insert(i);
        }
    }
    ui.allocate_space(vec2(2.0 * wide + GAP, 3.0 * (50.0 + GAP)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::steps::step;

    fn news() -> News {
        let mut news = News::default();
        news.statuses[0].light = Light::On;
        news.mouse.saved = Some(Settings::default());
        news
    }

    /// An open macro with something in it.
    fn filled(edit: &mut Edit, button: Option<usize>) -> String {
        edit.add_macro(button);
        let (id, studio) = edit.studio.as_mut().unwrap();
        studio.work.events = vec![step(4, true), step(4, false)];
        id.clone()
    }

    #[test]
    fn a_macro_is_saved_without_a_button() {
        let (mut edit, news) = (Edit::default(), news());
        edit.draft.polling = 125; // not applied yet, and it has nothing to do with the macro
        let id = filled(&mut edit, None);
        edit.save_macro(&news);
        let order = edit.orders.remove(0);
        assert_eq!(order.path, "api/save");
        let sent = Settings::read(&order.body["settings"]).unwrap();
        assert_eq!((sent.macros.len(), sent.polling), (1, 1000));
        assert_eq!((edit.draft.macros.len(), edit.draft.polling), (1, 125));
        assert!(edit.studio.is_none() && !edit.busy);
        // The mouse has nothing new to receive.
        assert_eq!(sent.sent(), Settings::default());
        assert!(sent.macro_of(&Button::of_macro(&id)).is_some());
    }

    #[test]
    fn a_macro_with_a_button_goes_to_the_mouse() {
        let (mut edit, mut news) = (Edit::default(), news());
        let id = filled(&mut edit, Some(3));
        edit.save_macro(&news);
        let order = edit.orders.remove(0);
        assert_eq!(order.path, "api/apply");
        let sent = Settings::read(&order.body["settings"]).unwrap();
        assert!(edit.busy && sent.buttons[3].plays(&id) && edit.draft.buttons[3].plays(&id));
        // Without the mouse it is only saved.
        (edit.busy, news.statuses[0].light) = (false, Light::Off);
        filled(&mut edit, Some(4));
        edit.save_macro(&news);
        assert_eq!(edit.orders.remove(0).path, "api/save");
    }

    #[test]
    fn a_deleted_macro_leaves_its_buttons_as_they_came() {
        let (mut edit, mut news) = (Edit::default(), news());
        let id = filled(&mut edit, Some(4));
        edit.save_macro(&news);
        news.mouse.saved = Some(edit.draft.clone());
        edit.orders.clear();
        edit.delete_macro(&id, &news);
        assert_eq!(edit.draft, Default::default());
        assert_eq!(edit.orders.remove(0).path, "api/apply");
    }

    #[test]
    fn the_left_click_is_never_lost_to_a_macro() {
        let (mut edit, news) = (Edit::default(), news());
        filled(&mut edit, Some(0));
        edit.save_macro(&news);
        assert!(edit.orders.is_empty() && edit.studio.is_some());
    }
}
