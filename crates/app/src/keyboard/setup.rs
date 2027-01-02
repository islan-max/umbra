//! General options, copies of everything, and what the keyboard is.
use egui::{Rect, Ui};
use serde_json::json;
use umbra_keyboard::COLORS;

use super::board::Finish;
use super::link::{COLOR, Known};
use super::travel::number;
use super::{Job, Page, THIRD, columns};
use crate::widgets::*;

/// The name of a copy, as "26/12/2026 12:46". Anything else stays as it is.
fn when(file: &str) -> String {
    let name = file.trim_end_matches(".json");
    let mut parts = name.rsplitn(3, '-');
    let (time, day) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let digits = |text: &str, count| text.len() == count && text.bytes().all(|b| b.is_ascii_digit());
    if !digits(time, 6) || !digits(day, 8) {
        return name.into();
    }
    let first = if parts.next() == Some("original") { " (original)" } else { "" };
    format!("{}/{}/{} {}:{}{first}", &day[6..], &day[4..6], &day[..4], &time[..2], &time[2..4])
}

impl Page {
    pub(super) fn setup_options(&mut self, ui: &mut Ui, strip: Rect, known: &Known) {
        let [first, second, third] = columns(strip, [THIRD; 3]);
        block(ui, first, "options", |ui| {
            let (mut all, mut locked) = (self.lights.now.nkro, self.lights.now.winlock);
            switch(ui, "Várias teclas juntas", "O PC recebe todas as apertadas", &mut all);
            switch(ui, "Travar a tecla Windows", "Para não sair do jogo", &mut locked);
            if all != self.lights.now.nkro {
                self.lights.now.nkro = all;
                self.set("nkro", all);
            }
            if locked != self.lights.now.winlock {
                self.lights.now.winlock = locked;
                self.set("winlock", locked);
            }
            ui.add_space(6.0);
            group(ui, "Cor do meu teclado");
            let now = self.finish();
            if let Some(i) = segments(ui, &Finish::ALL.map(|(_, name)| name), |i| Finish::ALL[i].0 == now) {
                self.finish = Some(Finish::ALL[i].0);
                self.order(COLOR, json!({ "color": COLORS[i] }), Job::Color);
            }
        });
        block(ui, second, "copies", |ui| {
            note(
                ui,
                "Uma cópia de tudo é salva sozinha antes da primeira mudança. Clique numa para voltar a ela.",
            );
            let kind = if self.idle() { Kind::Plain } else { Kind::Disabled };
            if buttons(ui, [("Salvar uma cópia agora", kind)]).is_some() {
                self.order("api/backup", json!({}), Job::Write("Cópia salva."));
            }
            for file in &known.backups {
                if row(ui, &when(file), "Restaurar", "") {
                    self.ask(
                        format!(
                            "Voltar o teclado para como estava em {}? Teclas, luzes, macros e sensibilidade mudam.",
                            when(file)
                        ),
                        "Restaurar",
                        "api/restore",
                        json!({ "name": file }),
                        "Cópia restaurada.",
                    );
                }
            }
        });
        block(ui, third, "about", |ui| {
            let info = &known.info;
            let depth = number(info.travel_max as f64 * info.step_mm);
            row(ui, "Modelo", "Pichau VirgoPro", "");
            row(ui, "Firmware", &info.firmware, "");
            row(ui, "Curso das teclas", &format!("{depth} mm"), "");
            ui.add_space(6.0);
            let kind = if self.idle() { Kind::Plain } else { Kind::Disabled };
            if buttons(ui, [("Ler o teclado de novo", kind)]).is_some() {
                self.order("api/reload", json!({}), Job::Write("Leitura feita."));
            }
            note(
                ui,
                "O Umbra não atualiza o firmware: se der errado, o teclado para. Isso é no site oficial.",
            );
        });
    }
}

#[cfg(test)]
mod tests {
    use super::when;

    #[test]
    fn copies_are_named_by_their_day() {
        assert_eq!(when("antes-de-mudar-20261224-124659.json"), "24/12/2026 12:46");
        assert_eq!(when("original-20261211-074026.json"), "11/12/2026 07:40 (original)");
        assert_eq!(when("meu.json"), "meu");
        assert_eq!(when("çé-1.json"), "çé-1");
    }
}
