//! What the screen calls the keys and what they do.
use umbra_keyboard::codec::{Action, Entry, Item, catalog};

/// The kinds of advanced key, in the order of the screen.
pub const ADVANCED: [(&str, &str); 5] = [("socd", "SOCD"), ("rs", "RS"), ("mt", "Mod-Tap"), ("tgl", "Toggle"), ("dks", "DKS")];

pub fn label(id: &str) -> &'static str {
    catalog().get(id).map_or("?", |entry| &entry.label)
}

/// Short enough for a key.
pub fn short(id: &str) -> &'static str {
    match id {
        "CapsLock" => "Caps",
        "ShiftLeft" | "ShiftRight" => "Shift",
        "ControlLeft" | "ControlRight" => "Ctrl",
        "MetaLeft" | "MetaRight" => "Win",
        "AltRight" => "AltGr",
        "PrintScreen" => "PrtSc",
        "ScrollLock" => "ScrLk",
        "Delete" => "Del",
        "Insert" => "Ins",
        "Disabled" => "—",
        "PLAY" => "Tocar",
        "PREV" => "Anterior",
        "NEXT" => "Próxima",
        "VOL_DEC" => "Vol −",
        "VOL_ADD" => "Vol +",
        "MS_LEFT" => "Clique E",
        "MS_RIGHT" => "Clique D",
        "MS_MIDDLE" => "Meio",
        "MS_BACK_KEY" => "Voltar",
        "MS_FORWORD_KEY" => "Avançar",
        "Calc" => "Calc",
        "WEB_COMPUTER" => "PC",
        _ => label(id),
    }
}

fn kind(id: &str) -> &'static str {
    ADVANCED.iter().find(|(known, _)| *known == id).map_or("?", |(_, name)| name)
}

pub fn on_key(action: &Action) -> String {
    match action {
        Action::Key { id } => short(id).into(),
        Action::Combo { mods, id } => {
            let names = mods.iter().chain([id]).map(|id| short(id));
            names.collect::<Vec<_>>().join("+")
        }
        Action::Macro { index, .. } => format!("M{}", index + 1),
        Action::Advanced { r#type } => kind(r#type).into(),
        Action::Empty => String::new(),
        Action::Unknown { .. } => "?".into(),
    }
}

/// The same, but a combination that would never fit is only called one.
pub fn tag(action: &Action) -> String {
    match action {
        Action::Combo { mods, .. } if mods.len() > 1 => "Atalho".into(),
        _ => on_key(action),
    }
}

pub fn action(action: &Action) -> String {
    match action {
        Action::Key { id } => label(id).into(),
        Action::Macro { index, .. } => format!("Macro {}", index + 1),
        Action::Advanced { r#type } => format!("função avançada {}", kind(r#type)),
        Action::Empty => "nada".into(),
        Action::Unknown { raw } => format!("código {raw}"),
        _ => on_key(action),
    }
}

/// The names of some keys: "W, A, S e D".
pub fn list(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} e {last}", first.join(", ")),
    }
}

/// The entries of some groups of the catalog, in the same order.
pub fn of(group: &str) -> impl Iterator<Item = &'static Entry> {
    catalog().entries.iter().filter(move |entry| entry.group == group)
}

/// The key with this number in the USB standard, as the window hears it.
pub fn heard(number: u8) -> Option<&'static str> {
    let raw = match number {
        0xE0..=0xE7 => [0x10, 1 << (number - 0xE0), 0],
        _ => [0x10, 0, number],
    };
    catalog().id_of(raw)
}

/// The opposite: `None` for what is not a key a person can press.
pub fn number(id: &str) -> Option<u8> {
    (0..=u8::MAX).find(|number| heard(*number) == Some(id))
}

/// What an advanced key does, in one line.
pub fn advanced(item: &Item) -> (&'static str, String) {
    let id = |id: &Option<String>| id.as_deref().map_or("nada", label);
    match item {
        Item::Socd { priority, .. } => (
            kind("socd"),
            match priority.as_str() {
                "last" => "a última apertada vale",
                "neutral" => "as duas se anulam",
                "first" => "a primeira sempre vence",
                _ => "a segunda sempre vence",
            }
            .into(),
        ),
        Item::Rs { .. } => (kind("rs"), "vale a mais funda".into()),
        Item::Mt { ms, hold, tap, .. } => (kind("mt"), format!("tocar: {}; segurar {ms} ms: {}", id(tap), id(hold))),
        Item::Tgl { id: key, .. } => (kind("tgl"), format!("liga e desliga {}", id(key))),
        Item::Dks { slots, .. } => {
            let names: Vec<_> = slots.iter().filter_map(|slot| slot.id.as_deref()).map(label).collect();
            (kind("dks"), names.join(", "))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_have_the_names_people_use() {
        let combo = Action::Combo {
            mods: vec!["ControlLeft".into(), "ShiftLeft".into()],
            id: "Escape".into(),
        };
        assert_eq!((on_key(&combo), action(&combo)), ("Ctrl+Shift+Esc".into(), "Ctrl+Shift+Esc".into()));
        assert_eq!(
            (heard(0x04), heard(0xE1), heard(0xE6)),
            (Some("KeyA"), Some("ShiftLeft"), Some("AltRight"))
        );
        assert_eq!(list(&["W".into(), "A".into(), "S".into()]), "W, A e S");
    }
}
