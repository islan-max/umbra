//! What the program asks and what it says.
use std::time::{Duration, Instant};

use egui::{Area, Color32, CornerRadius, Id, Key, Order as Layer, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

use crate::theme::*;
use crate::widgets::{Kind, button_in, field_in};

/// Something to confirm, or to name. `then` is what happens after a yes.
pub struct Question<T> {
    pub text: String,
    pub name: Option<String>,
    yes: &'static str,
    pub then: T,
    /// Not on the screen yet.
    fresh: bool,
}

impl<T> Question<T> {
    pub fn new(text: impl Into<String>, yes: &'static str, then: T) -> Self {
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

    fn show(&mut self, ui: &mut Ui, sheet: Rect, round: CornerRadius) -> Option<bool> {
        let mut answer = None;
        Area::new(Id::new("question"))
            .order(Layer::Foreground)
            .fixed_pos(sheet.min)
            .show(ui.ctx(), |ui| {
                ui.allocate_rect(sheet, Sense::click_and_drag());
                ui.painter().rect_filled(sheet, round, Color32::from_black_alpha(170));
                let width = 360.0;
                let galley = ui.painter().layout(self.text.clone(), semibold(14.0), TEXT, width - 40.0);
                let height = galley.size().y.max(19.0) + if self.name.is_some() { 139.0 } else { 93.0 };
                let card = Rect::from_center_size(sheet.center(), vec2(width, height));
                ui.painter().rect(card, 14, WINDOW, Stroke::new(1.0, BORDER), StrokeKind::Inside);
                let inside = card.shrink(20.0);
                ui.painter().galley(inside.min, galley, TEXT);
                if let Some(name) = &mut self.name {
                    let place = Rect::from_min_size(pos2(inside.left(), inside.bottom() - 86.0), vec2(inside.width(), 34.0));
                    let field = field_in(ui, place, name, 40);
                    if self.fresh {
                        field.request_focus();
                    }
                } else if self.fresh
                    && let Some(focused) = ui.memory(|memory| memory.focused())
                {
                    ui.memory_mut(|memory| memory.surrender_focus(focused));
                }
                // The Enter that opened the question does not answer it.
                let fresh = std::mem::take(&mut self.fresh);
                let pressed = |ui: &Ui, key| !fresh && ui.input(|input| input.key_pressed(key));
                let half = vec2((inside.width() - 8.0) / 2.0, 32.0);
                let left = Rect::from_min_size(pos2(inside.left(), inside.bottom() - 32.0), half);
                if button_in(ui, left, "Cancelar", Kind::Plain) || pressed(ui, Key::Escape) {
                    answer = Some(false);
                }
                let named = self.name.as_ref().is_none_or(|name| !name.trim().is_empty());
                let kind = if named { Kind::Strong } else { Kind::Disabled };
                let right = left.translate(vec2(half.x + 8.0, 0.0));
                let enter = named && pressed(ui, Key::Enter);
                if button_in(ui, right, self.yes, kind) || enter {
                    answer = Some(true);
                }
            });
        answer
    }
}

/// Shows the question over the sheet. Gives it back once the person says yes.
pub fn ask<T>(question: &mut Option<Question<T>>, ui: &mut Ui, sheet: Rect, round: CornerRadius) -> Option<Question<T>> {
    let yes = question.as_mut()?.show(ui, sheet, round)?;
    question.take().filter(|_| yes)
}

/// Says how something went, and goes away by itself.
#[derive(Default)]
pub struct Notice(Option<(String, bool, Instant)>);

impl Notice {
    pub fn say(&mut self, text: impl Into<String>, good: bool) {
        self.0 = Some((text.into(), good, Instant::now() + Duration::from_secs(5)));
    }

    pub fn clear(&mut self) {
        self.0 = None;
    }

    pub fn now(&mut self, ui: &Ui) -> Option<(&str, Color32)> {
        let now = Instant::now();
        self.0.take_if(|(.., until)| *until <= now);
        let (text, good, until) = self.0.as_ref()?;
        ui.ctx().request_repaint_after(*until - now);
        Some((text, if *good { GREEN } else { RED }))
    }
}
