//! Where a macro is made or changed: what it does, how it repeats and what starts it. The one on the screen is a copy,
//! and only takes the place of the saved one when the person saves it.
use std::collections::BTreeSet;
use std::time::Instant;

use egui::{Align2, Color32, CursorIcon, Id, Key, Modifiers, Painter, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2};
use umbra_core::{Mode, Step};

use crate::names;
use crate::steps::{self, PAUSE, Press, Words, step};
use crate::theme::*;
use crate::widgets::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Work {
    pub name: String,
    pub mode: Mode,
    pub times: u32,
    pub events: Vec<Step>,
    /// The buttons or the keys that play it.
    pub places: BTreeSet<usize>,
}

impl Work {
    pub fn new(name: String) -> Self {
        Self {
            name,
            mode: Mode::Times,
            times: 1,
            events: Vec::new(),
            places: BTreeSet::new(),
        }
    }

    /// In a few words, such as "2 passos · 1,25 s · toca 1 vez".
    pub fn about(&self, words: &Words) -> String {
        let count = match self.events.len() {
            0 => return "Nada gravado ainda".into(),
            1 => "1 passo".into(),
            count => format!("{count} passos"),
        };
        let repeats = match (self.mode, self.times) {
            (Mode::Times, 1) => "toca 1 vez".into(),
            (Mode::Times, times) => format!("toca {times} vezes"),
            (Mode::Toggle, _) => words.toggle.0.to_lowercase(),
            (Mode::Hold, _) => "enquanto segura".into(),
        };
        format!("{count} · {} · {repeats}", lasts(&self.events))
    }
}

/// How long the steps take, to be read.
fn lasts(events: &[Step]) -> String {
    match events.iter().map(|step| step.delay).sum::<u32>() {
        time @ 0..1000 => format!("{time} ms"),
        time => {
            let time = format!("{:.2}", f64::from(time) / 1000.0);
            format!("{} s", time.trim_end_matches('0').trim_end_matches('.')).replace('.', ",")
        }
    }
}

/// How much room the macros have in the device.
pub struct Memory<F> {
    /// How much is taken with these steps in the macro.
    pub used: F,
    pub room: usize,
    /// The longest pause of a step, in milliseconds.
    pub longest: u32,
}

/// What the editor says about the device it is for.
pub struct About<'a> {
    pub words: &'a Words,
    /// The keys it can play. The clicks are keys too.
    pub knows: fn(u8) -> bool,
    /// Why it can not be saved as it is.
    pub problem: Option<String>,
    /// What the button that saves says, and what happens then.
    pub save: &'a str,
    pub hint: &'a str,
    /// Something else is being saved, or asked.
    pub busy: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wish {
    Back,
    Save,
    Delete,
}

pub struct Studio {
    pub work: Work,
    /// As it was when it was opened.
    first: Work,
    /// It was never saved.
    pub new: bool,
    pub recording: bool,
    /// The list of keys to add is open.
    picking: bool,
    /// The same pause between all the steps, instead of the rhythm of the person.
    even: bool,
    held: Vec<u8>,
    last: Option<Instant>,
}

impl Studio {
    pub fn new(work: Work, new: bool) -> Self {
        Self {
            first: work.clone(),
            work,
            new,
            recording: false,
            picking: false,
            even: false,
            held: Vec::new(),
            last: None,
        }
    }

    /// There is something that would be lost.
    pub fn dirty(&self) -> bool {
        self.work != self.first
    }

    fn record(&mut self) {
        self.held.clear();
        (self.recording, self.picking, self.last) = (true, false, None);
    }

    /// No key stays pressed in the end.
    pub fn stop(&mut self) {
        self.recording = false;
        let held = std::mem::take(&mut self.held);
        self.work.events.extend(held.into_iter().map(|key| step(key, false)));
    }

    /// Says no when there is no more room.
    pub fn hear(&mut self, press: &Press, memory: &Memory<impl Fn(&[Step]) -> usize>) -> bool {
        let held = self.held.iter().position(|key| *key == press.key);
        if !self.recording || press.down == held.is_some() {
            return true;
        }
        // Every key that goes down needs room to go up too, and the next pause can take the double.
        let ahead = 4 * (self.held.len() + 2) + 4;
        if press.down && (memory.used)(&self.work.events) + ahead > memory.room {
            self.stop();
            return false;
        }
        match held {
            Some(at) => _ = self.held.remove(at),
            None => self.held.push(press.key),
        }
        if let (Some(last), Some(step), false) = (self.last.replace(press.at), self.work.events.last_mut(), self.even) {
            step.delay = (press.at.duration_since(last).as_millis() as u32).clamp(1, memory.longest);
        }
        self.work.events.push(step(press.key, press.down));
        true
    }

    /// The whole sheet. `places` draws what can play it.
    pub fn draw(
        &mut self,
        ui: &mut Ui,
        sheet: Rect,
        about: &About,
        memory: &Memory<impl Fn(&[Step]) -> usize>,
        places: impl FnOnce(&mut Ui, &mut Work),
    ) -> Option<Wish> {
        let mut wish = None;
        let pressed = |ui: &Ui, mods, key| !about.busy && ui.input_mut(|input| input.consume_key(mods, key));
        if !self.recording && pressed(ui, Modifiers::NONE, Key::Escape) {
            match self.picking {
                true => self.picking = false,
                false => wish = Some(Wish::Back),
            }
        }
        if self.head(ui, sheet, about.words) {
            wish = Some(Wish::Back);
        }

        let bottom = sheet.bottom() - 62.0;
        let inside = Rect::from_min_max(sheet.min + vec2(PAD, 74.0), pos2(sheet.right() - PAD, bottom));
        let gap = 44.0;
        let wide = (inside.width() - gap) / 2.0;
        let p = ui.painter();
        p.vline(inside.center().x, (inside.top() + 20.0)..=(bottom - 16.0), Stroke::new(1.0, LINE));
        p.hline(sheet.x_range().shrink(PAD), bottom, Stroke::new(1.0, LINE));
        self.sequence(ui, part(inside, 0.0, wide), about, memory);
        let right = part(inside, wide + gap, wide).with_max_y(bottom - 8.0);
        block(ui, right, "studio right", |ui| {
            number(ui, "2", "Como repete");
            steps::repeats(ui, about.words, &mut self.work.mode, &mut self.work.times);
            number(ui, "3", &format!("Qual {} toca", about.words.place));
            places(ui, &mut self.work);
        });

        let problem = match &about.problem {
            _ if self.recording => None,
            None if self.work.events.is_empty() => Some("Grave ou adicione pelo menos um toque para salvar."),
            None if (memory.used)(&self.work.events) > memory.room => Some("Não cabe na memória: tire alguns passos."),
            problem => problem.as_deref(),
        };
        let line = Rect::from_min_max(pos2(inside.left(), bottom + 15.0), pos2(inside.right(), bottom + 47.0));
        let ready = self.dirty() && problem.is_none() && !about.busy;
        let save = part(line, line.width() - 172.0, 172.0);
        let kind = if ready { Kind::Strong } else { Kind::Disabled };
        if button_in(ui, save, about.save, kind) || ready && pressed(ui, Modifiers::COMMAND, Key::S) {
            wish = Some(Wish::Save);
        }
        let back = part(line, line.width() - 172.0 - 8.0 - 104.0, 104.0);
        if button_in(ui, back, if self.dirty() { "Cancelar" } else { "Voltar" }, Kind::Plain) {
            wish = Some(Wish::Back);
        }
        let mut left = line.left();
        if !self.new {
            let kind = if about.busy { Kind::Disabled } else { Kind::Danger };
            if button_in(ui, part(line, 0.0, 84.0), "Excluir", kind) {
                wish = Some(Wish::Delete);
            }
            left += 100.0;
        }
        let hint = problem.unwrap_or(about.hint);
        let hint = ui
            .painter()
            .layout(hint.into(), text(12.5), DIM, (back.left() - 16.0 - left).max(40.0));
        ui.painter().galley(pos2(left, line.center().y - hint.size().y / 2.0), hint, DIM);
        if wish.is_some() {
            self.stop();
        }
        wish
    }

    /// What is being done, and whether it is saved. Says if the person goes back.
    fn head(&self, ui: &mut Ui, sheet: Rect, words: &Words) -> bool {
        let title = if self.new { "Criando uma macro" } else { "Editando a macro" };
        let p = ui.painter().clone();
        let at = sheet.min + vec2(PAD, 30.0);
        p.text(at, Align2::LEFT_CENTER, "\u{E76B}", icon(13.0), DIM);
        let title = p.text(at + vec2(22.0, 0.0), Align2::LEFT_CENTER, title, semibold(22.0), TEXT);
        let about = fitted(&p, &self.work.about(words), text(13.0), DIM, sheet.width() - 2.0 * PAD - 22.0);
        p.galley(at + vec2(22.0, 26.0 - about.size().y / 2.0), about, DIM);

        let (state, color) = match (self.recording, self.dirty(), self.new) {
            (true, ..) => ("Gravando", RED),
            (_, _, true) => ("Nova, ainda não salva", YELLOW),
            (_, true, _) => ("Mudanças não salvas", YELLOW),
            _ => ("Salva", GREEN),
        };
        let state = p.layout_no_wrap(state.into(), semibold(12.5), color);
        let pill = Rect::from_min_size(
            pos2(sheet.right() - PAD - state.size().x - 34.0, at.y - 14.0),
            vec2(state.size().x + 34.0, 28.0),
        );
        p.rect(
            pill,
            14,
            color.gamma_multiply(0.12),
            Stroke::new(1.0, color.gamma_multiply(0.45)),
            StrokeKind::Inside,
        );
        p.circle_filled(pill.left_center() + vec2(14.0, 0.0), 3.5, color);
        p.galley(pill.min + vec2(23.0, 14.0 - state.size().y / 2.0), state, color);

        let area = Rect::from_min_max(at - vec2(10.0, 17.0), pos2(title.right() + 8.0, at.y + 17.0));
        let back = ui.interact(area, Id::new("back"), Sense::click());
        if back.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        back.clicked()
    }

    /// The name, the recorder and the steps.
    fn sequence(&mut self, ui: &mut Ui, column: Rect, about: &About, memory: &Memory<impl Fn(&[Step]) -> usize>) {
        let mut ui = ui.new_child(UiBuilder::new().max_rect(column).id_salt("sequence"));
        let ui = &mut ui;
        number(ui, "1", "O que ela faz");
        let (line, _) = ui.allocate_exact_size(vec2(column.width(), 40.0), Sense::hover());
        let line = line.with_max_y(line.top() + 34.0);
        ui.painter().text(line.left_center(), Align2::LEFT_CENTER, "Nome", text(13.5), DIM);
        field_in(ui, line.with_min_x(line.left() + 52.0), &mut self.work.name, 30);

        let empty = self.work.events.is_empty();
        let record = match (self.recording, empty) {
            (true, _) => ("Parar", Kind::Danger),
            (_, true) => ("Gravar", Kind::Strong),
            _ => ("Gravar mais", Kind::Plain),
        };
        let clear = if empty { Kind::Disabled } else { Kind::Plain };
        let pick = if self.picking { "Pronto" } else { "Adicionar tecla" };
        match buttons(ui, [record, (pick, Kind::Plain), ("Limpar", clear)]) {
            Some(0) if self.recording => self.stop(),
            Some(0) => self.record(),
            Some(1) => {
                self.stop();
                self.picking = !self.picking;
            }
            Some(_) => {
                self.held.clear();
                self.work.events.clear();
                self.last = None;
            }
            None => {}
        }
        ui.add_space(4.0);
        let (stage, _) = ui.allocate_exact_size(vec2(column.width(), 84.0), Sense::hover());
        self.stage(ui, stage, about);
        if self.recording && (about.knows)(*names::CLICKS.start()) {
            for click in steps::clicks(ui, stage) {
                self.hear(&click, memory);
            }
        }

        let foot = Rect::from_min_max(pos2(column.left(), column.bottom() - 30.0), column.max);
        let rest = Rect::from_min_max(pos2(column.left(), stage.bottom()), pos2(column.right(), foot.top() - 4.0));
        if self.picking {
            return block(ui, rest.union(foot).shrink2(vec2(0.0, 4.0)), "pick", |ui| {
                ui.add_space(10.0);
                note(ui, "Cada tecla que você clicar entra no fim, apertada e solta.");
                let all = names::CLICKS.chain(names::keys()).chain(names::HOLDERS);
                let all: Vec<u8> = all.filter(|key| (about.knows)(*key)).collect();
                let labels: Vec<_> = all.iter().map(|key| names::key(*key)).collect();
                if let Some(i) = chips(ui, labels.iter().map(String::as_str), |_| false) {
                    self.work.events.extend([true, false].map(|down| step(all[i], down)));
                }
            });
        }
        block(ui, rest, "steps", |ui| {
            if empty {
                ui.add_space(12.0);
                return note(
                    ui,
                    "Cada tecla tem dois passos: apertar e soltar. Depois de gravar, dá para mudar as esperas aqui.",
                );
            }
            ui.add_space(8.0);
            if !self.recording {
                let rhythm = |even: bool| if even { "Tudo com 10 ms" } else { "Com o meu ritmo" };
                if let Some(i) = segments(ui, &[rhythm(false), rhythm(true)], |i| (i == 1) == self.even) {
                    self.even = i == 1;
                    if self.even {
                        self.work.events.iter_mut().for_each(|step| step.delay = PAUSE);
                    }
                }
            }
            steps::list(ui, &mut self.work.events, memory.longest);
            if self.recording {
                // The newest step is always on the screen.
                let end = ui.cursor().min;
                ui.scroll_to_rect(Rect::from_min_size(end, vec2(1.0, 1.0)), None);
            }
        });
        let used = (memory.used)(&self.work.events);
        let p = ui.painter();
        let full = used > memory.room;
        let bar = Rect::from_min_size(foot.min + vec2(0.0, 12.0), vec2(foot.width() - 148.0, 4.0));
        p.rect_filled(bar, 2, BORDER);
        let part = (used as f32 / memory.room.max(1) as f32).min(1.0);
        p.rect_filled(
            bar.with_max_x(bar.left() + bar.width() * part),
            2,
            if full { RED } else { tint(ui) },
        );
        let words = format!("Memória: {:.0}% usada", 100.0 * used as f32 / memory.room.max(1) as f32);
        p.text(pos2(foot.right(), bar.center().y), Align2::RIGHT_CENTER, words, text(12.0), DIM);
    }

    /// The steps along the time, or what to do to have some.
    fn stage(&self, ui: &Ui, area: Rect, about: &About) {
        let p = ui.painter();
        let border = if self.recording { RED } else { BORDER };
        p.rect(area, 12, CARD, Stroke::new(1.0, border), StrokeKind::Inside);
        let events = &self.work.events;
        let say = |title: &str, about: &str, color: Color32| {
            let title = fitted(p, title, semibold(15.0), color, area.width() - 24.0);
            p.galley(
                area.center() - vec2(title.size().x / 2.0, 10.0 + title.size().y / 2.0),
                title,
                color,
            );
            let about = fitted(p, about, text(12.5), DIM, area.width() - 24.0);
            p.galley(area.center() + vec2(-about.size().x / 2.0, 13.0 - about.size().y / 2.0), about, DIM);
        };
        match (self.recording, events.last()) {
            (true, last) => {
                let now = last.map_or("Gravando…".into(), |step| {
                    let way = if step.down { "apertou" } else { "soltou" };
                    format!("{} {way}", names::key(step.key))
                });
                let how = match (about.knows)(*names::CLICKS.start()) {
                    true => "Digite, ou clique aqui dentro",
                    false => "Digite a sequência no teclado",
                };
                say(&now, how, TEXT);
            }
            (_, None) => say("Nada gravado ainda", "Clique em Gravar e faça a sequência uma vez", TEXT),
            _ => timeline(p, area.shrink2(vec2(14.0, 10.0)), events, tint(ui)),
        }
    }
}

/// A title with its place in the order things are done.
fn number(ui: &mut Ui, number: &str, name: &str) {
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::hover());
    let (p, y) = (ui.painter(), area.bottom() - 18.0);
    p.circle_stroke(pos2(area.left() + 10.0, y), 9.5, Stroke::new(1.0, tint(ui)));
    p.text(pos2(area.left() + 10.0, y), Align2::CENTER_CENTER, number, semibold(12.0), tint(ui));
    p.text(pos2(area.left() + 28.0, y), Align2::LEFT_CENTER, name, semibold(15.0), TEXT);
}

/// Each key in a line of its own, with a bar for as long as it is pressed.
fn timeline(p: &Painter, area: Rect, events: &[Step], accent: Color32) {
    const LINES: usize = 4;
    let mut keys: Vec<u8> = Vec::new();
    for step in events {
        if !keys.contains(&step.key) {
            keys.push(step.key);
        }
    }
    let lines = keys.len().min(LINES);
    let high = (area.height() / lines as f32).min(24.0);
    let top = area.center().y - high * lines as f32 / 2.0;
    let names = 74.0_f32.min(area.width() * 0.3);
    let track = area.with_min_x(area.left() + names);
    for line in 0..lines {
        let y = top + high * (line as f32 + 0.5);
        // The last line has all the keys that did not get one.
        let name = match keys.len() > LINES && line == LINES - 1 {
            true => format!("+{} teclas", keys.len() - LINES + 1),
            false => names::key(keys[line]),
        };
        let name = fitted(p, &name, text(11.5), DIM, names - 10.0);
        p.galley(pos2(area.left(), y - name.size().y / 2.0), name, DIM);
        p.hline(track.x_range(), y, Stroke::new(1.0, LINE));
    }
    let whole = events.iter().map(|step| step.delay).sum::<u32>().max(1) as f32;
    let mut time = 0;
    for (i, step) in events.iter().enumerate() {
        if step.down {
            let later = events[i..].iter();
            let held = later.take_while(|other| other.key != step.key || other.down).map(|one| one.delay);
            let held = held.sum::<u32>();
            let line = keys.iter().position(|key| *key == step.key).unwrap_or(0).min(lines - 1);
            let x = |at: u32| track.left() + track.width() * at as f32 / whole;
            let (from, to) = (x(time).min(track.right() - 4.0), x(time + held));
            let y = top + high * (line as f32 + 0.5);
            let bar = Rect::from_min_max(pos2(from, y - high * 0.3), pos2(to.max(from + 4.0), y + high * 0.3));
            p.rect_filled(bar, 2, accent);
        }
        time += step.delay;
    }
}

/// One of the saved macros in a list: it opens, or is deleted.
pub fn saved(ui: &mut Ui, area: Rect, name: &str, about: &str, places: &str) -> (Option<Wish>, bool) {
    let response = ui.interact(area, ui.next_auto_id(), Sense::click());
    ui.skip_ahead_auto_ids(1);
    let hot = hover(ui, &response);
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let p = ui.painter();
    let border = Stroke::new(1.0, BORDER.lerp_to_gamma(GRAY, hot));
    p.rect(area, 12, CARD.lerp_to_gamma(CARD_HOVER, hot), border, StrokeKind::Inside);
    let used = !places.is_empty();
    let places = if used { places } else { "Guardada, sem uso" };
    for (words, font, color, y, left) in [
        (name, semibold(14.5), TEXT, 20.0, 0.0),
        (about, text(12.5), DIM, 41.0, 0.0),
        (places, text(12.5), if used { TEXT } else { DIM }, 61.0, 14.0),
    ] {
        let room = area.width() - 32.0 - left - if y < 30.0 { 24.0 } else { 0.0 };
        let line = fitted(p, words, font, color, room);
        p.galley(area.min + vec2(16.0 + left, y - line.size().y / 2.0), line, color);
    }
    let dot = area.min + vec2(20.0, 61.0);
    if used {
        p.circle_filled(dot, 3.5, tint(ui));
    } else {
        p.circle_stroke(dot, 3.0, Stroke::new(1.0, GRAY));
    }
    let bin = Rect::from_center_size(pos2(area.right() - 22.0, area.top() + 20.0), vec2(28.0, 28.0));
    if glyph_in(ui, bin, "\u{E74D}", 13.0) {
        return (Some(Wish::Delete), response.hovered());
    }
    (response.clicked().then_some(Wish::Back), response.hovered())
}

pub const SAVED: f32 = 80.0;
pub const LEAVE: &str = "Sair sem salvar? O que você mudou nesta macro se perde.";
pub const CLOSE: &str = "Fechar o Umbra sem salvar a macro? O que você mudou nela se perde.";

/// What a list of macros says while it has none.
pub fn none(ui: &mut Ui, area: Rect, about: &str) {
    let p = ui.painter();
    p.rect(area, 12, Color32::TRANSPARENT, Stroke::new(1.0, BORDER), StrokeKind::Inside);
    let title = pos2(area.center().x, area.top() + 26.0);
    p.text(title, Align2::CENTER_CENTER, "Nenhuma macro ainda", semibold(14.0), TEXT);
    let mut job = egui::text::LayoutJob::simple(about.into(), text(12.5), DIM, area.width() - 32.0);
    job.halign = egui::Align::Center;
    let about = ui.painter().layout_job(job);
    ui.painter().galley(pos2(area.center().x, area.top() + 42.0), about, DIM);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const ROOM: usize = 256;

    fn memory() -> Memory<impl Fn(&[Step]) -> usize> {
        Memory {
            used: |events: &[Step]| events.iter().map(|step| if step.delay > 127 { 4 } else { 2 }).sum(),
            room: ROOM,
            longest: 25000,
        }
    }

    #[test]
    fn a_recording_keeps_the_rhythm_and_lets_go_of_every_key() {
        let start = Instant::now();
        let mut studio = Studio::new(Work::new("Macro 1".into()), true);
        assert!(!studio.dirty());
        studio.record();
        for (key, down, ms) in [
            (0xE1, true, 0),
            (4, true, 40),
            (4, true, 60), // the same key again, that is not a new press
            (4, false, 100),
            (5, false, 120), // it was already down before recording
        ] {
            let at = start + Duration::from_millis(ms);
            assert!(studio.hear(&Press { key, down, at }, &memory()));
        }
        studio.stop();
        let steps: Vec<_> = studio.work.events.iter().map(|one| (one.key, one.down, one.delay)).collect();
        assert_eq!(steps, [(0xE1, true, 40), (4, true, 60), (4, false, PAUSE), (0xE1, false, PAUSE)]);
        assert!(studio.dirty() && !studio.recording);
    }

    #[test]
    fn a_recording_ends_before_the_memory_does() {
        let start = Instant::now();
        let mut studio = Studio::new(Work::new("Macro 1".into()), true);
        studio.record();
        let mut presses = 0;
        loop {
            let at = start + Duration::from_millis(200 * presses);
            let (key, down) = (4 + (presses / 2) as u8, presses % 2 == 0);
            if !studio.hear(&Press { key, down, at }, &memory()) {
                break;
            }
            presses += 1;
        }
        assert!(!studio.recording && presses > 40);
        assert!((memory().used)(&studio.work.events) <= ROOM);
    }

    #[test]
    fn a_macro_is_told_in_a_few_words() {
        let mut work = Work::new("Clique".into());
        assert_eq!(work.about(&steps::BUTTON), "Nada gravado ainda");
        work.events = vec![step(0xF1, true), step(0xF1, false)];
        assert_eq!(work.about(&steps::BUTTON), "2 passos · 20 ms · toca 1 vez");
        (work.events[1].delay, work.mode) = (1250, Mode::Toggle);
        assert_eq!(work.about(&steps::BUTTON), "2 passos · 1,26 s · até apertar algo");
    }
}
