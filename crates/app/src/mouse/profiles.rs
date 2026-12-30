//! Profiles, the color of the mouse on the screen, and settings from elsewhere.
use egui::Ui;
use serde_json::json;

use super::edit::{Edit, Then};
use crate::devices::{EXPORT, IMPORT, News};
use crate::dialog::Question;
use crate::widgets::*;

impl Edit {
    pub fn select_profile(&mut self, index: usize) {
        self.order("api/profile", json!({ "op": "select", "index": index }));
    }

    pub fn profile_options(&mut self, ui: &mut Ui, news: &News) {
        let mouse = &news.mouse;
        for (i, name) in mouse.profiles.iter().enumerate() {
            let on = i == mouse.active;
            if row(ui, name, "", if on { CHECK } else { "" }) && !on {
                if self.unsaved(news) {
                    let text = "Descartar o que ainda não foi aplicado?";
                    self.question = Some(Question::new(text, "Descartar", Then::SelectProfile(i)));
                } else {
                    self.select_profile(i);
                }
            }
        }
        ui.add_space(10.0);
        let current = mouse.profiles.get(mouse.active).cloned().unwrap_or_default();
        let delete = if mouse.profiles.len() > 1 { Kind::Danger } else { Kind::Disabled };
        match buttons(ui, [("Novo", Kind::Plain), ("Renomear", Kind::Plain), ("Excluir", delete)]) {
            Some(0) => {
                let name = format!("Perfil {}", mouse.profiles.len() + 1);
                let question = Question::new("Nome do novo perfil", "Criar", Then::CreateProfile);
                self.question = Some(question.named(name));
            }
            Some(1) => {
                let question = Question::new("Novo nome do perfil", "Renomear", Then::RenameProfile);
                self.question = Some(question.named(current.clone()));
            }
            Some(_) => {
                let text = format!("Excluir o perfil \"{current}\"?");
                self.question = Some(Question::new(text, "Excluir", Then::DeleteProfile));
            }
            None => {}
        }
        match buttons(ui, [("Exportar", Kind::Plain), ("Importar", Kind::Plain)]) {
            // A profile the mouse would refuse could not be imported again.
            Some(0) => match self.draft.problem() {
                Some(problem) => self.say(problem, false),
                None => self.order(EXPORT, json!({ "name": current, "settings": self.draft })),
            },
            Some(_) => self.order(IMPORT, json!({})),
            None => {}
        }

        group(ui, "Cor do mouse na tela");
        if let Some(i) = segments(ui, &["Branco", "Preto"], |i| (i == 1) == mouse.black) {
            let color = ["white", "black"][i];
            self.order("api/color", json!({ "color": color }));
        }

        group(ui, "Restaurar");
        if row(ui, "Padrão de fábrica", "Carregar", "") {
            self.order("api/defaults", json!({}));
        }
        if mouse.original {
            if row(ui, "Do programa original", "Puxar", "") {
                self.order("api/import", json!({}));
            }
            if row(ui, "Programa original", "Abrir", "") {
                self.order("api/original", json!({}));
            }
        }
    }
}
