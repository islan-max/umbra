//! The settings of a profile, as they are saved.
use serde::{Deserialize, Serialize};
use serde_json::Value;
pub use umbra_core::{Mode, Step};
use umbra_mouse::protocol::{BUTTON_DEFAULTS, MACRO_BYTES, dpi_slider, snap_dpi};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    pub polling: u32,
    pub debounce: u32,
    pub sleep: f64,
    pub deep_sleep: u32,
    pub ripple: bool,
    pub angle_snap: bool,
    pub dpi: Dpi,
    pub buttons: [Button; 6],
    pub macros: Vec<Macro>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Dpi {
    pub active: usize,
    pub stages: [Stage; 8],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stage {
    pub dpi: u32,
    pub on: bool,
    /// `#rrggbb`
    pub color: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Button {
    pub action: String,
    /// Only for the action `key`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mods: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<u8>,
    /// Only for the action `macro`: which one.
    #[serde(default, rename = "macro", skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Macro {
    pub id: String,
    pub name: String,
    pub mode: Mode,
    pub repeat: u32,
    pub events: Vec<Step>,
}

impl Default for Settings {
    fn default() -> Self {
        Self::read(&umbra_mouse::store::defaults()).expect("factory settings")
    }
}

impl Settings {
    pub fn read(saved: &Value) -> Option<Self> {
        Self::deserialize(saved).ok()
    }

    pub fn macro_of(&self, button: &Button) -> Option<&Macro> {
        self.macros.iter().find(|one| Some(&one.id) == button.id.as_ref())
    }

    /// What reaches the mouse: a macro that no button plays stays in the computer, and so do the names.
    pub fn sent(&self) -> Self {
        let mut sent = self.clone();
        sent.macros.retain(|one| self.buttons.iter().any(|button| button.plays(&one.id)));
        sent.macros.sort_by(|a, b| a.id.cmp(&b.id));
        sent.macros.iter_mut().for_each(|one| one.name.clear());
        sent
    }

    /// Why the mouse could not take these settings.
    pub fn problem(&self) -> Option<String> {
        if !self.buttons.iter().any(|button| button.action == "left") {
            return Some("Um dos botões precisa continuar como clique esquerdo.".into());
        }
        for button in self.buttons.iter().filter(|button| button.action == "macro") {
            match self.macro_of(button) {
                Some(one) if one.bytes() > MACRO_BYTES => return Some(format!("A macro \"{}\" está grande demais.", one.name)),
                Some(one) if !one.events.is_empty() => {}
                _ => return Some("Um botão usa uma macro vazia. Grave algo nela primeiro.".into()),
            }
        }
        None
    }
}

impl Button {
    pub fn new(action: &str) -> Self {
        Self {
            action: action.into(),
            ..Default::default()
        }
    }

    pub fn factory(index: usize) -> Self {
        Self::new(BUTTON_DEFAULTS[index])
    }

    pub fn keys(mods: u8, key: u8) -> Self {
        Self {
            mods: Some(mods),
            key: Some(key),
            ..Self::new("key")
        }
    }

    pub fn plays(&self, id: &str) -> bool {
        self.action == "macro" && self.id.as_deref() == Some(id)
    }

    pub fn of_macro(id: &str) -> Self {
        Self {
            id: Some(id.into()),
            ..Self::new("macro")
        }
    }
}

impl Macro {
    /// How much of the memory of the mouse it takes: long pauses take twice as much.
    pub fn bytes(&self) -> usize {
        bytes(&self.events)
    }
}

pub fn bytes(events: &[Step]) -> usize {
    events.iter().map(|step| if step.delay > 127 { 4 } else { 2 }).sum()
}

/// Where a DPI is on the slider, which has finer steps up to 10000.
pub fn dpi_place(dpi: u32) -> f32 {
    (dpi_slider(dpi.into()) - 1) as f32 / 349.0
}

pub fn dpi_at(place: f32) -> u32 {
    let step = (1.0 + place * 349.0).round() as i64;
    snap_dpi(if step <= 200 { step * 50 } else { (step - 100) * 100 }) as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn saved_settings_come_back_the_same() {
        let mut saved = umbra_mouse::store::defaults();
        saved["sleep"] = json!(0.5);
        saved["buttons"][3] = json!({ "action": "key", "mods": 5, "key": 40 });
        saved["buttons"][4] = json!({ "action": "macro", "macro": "m1" });
        saved["macros"] = json!([{ "id": "m1", "name": "Combo", "mode": "hold", "repeat": 2,
            "events": [{ "key": 4, "down": true, "delay": 10 }, { "key": 4, "down": false, "delay": 200 }] }]);
        let settings = Settings::read(&saved).unwrap();
        let again = serde_json::to_value(&settings).unwrap();
        assert_eq!(again, saved);
        // What goes to the mouse is the same, byte by byte.
        let reports = umbra_mouse::store::reports;
        assert_eq!(reports(&again).unwrap(), reports(&saved).unwrap());
        assert_eq!(settings.macros[0].bytes(), 6);
        assert_eq!(settings.problem(), None);
    }

    #[test]
    fn settings_the_mouse_would_refuse_have_a_reason() {
        let mut settings = Settings::default();
        settings.buttons[0] = Button::new("off");
        assert!(settings.problem().unwrap().contains("clique esquerdo"));
        settings.buttons[1] = Button::new("left");
        settings.buttons[2] = Button::of_macro("gone");
        assert!(settings.problem().unwrap().contains("vazia"));
        let step = Step {
            key: 4,
            down: true,
            delay: 200,
        };
        settings.macros = vec![Macro {
            id: "gone".into(),
            name: "Longa".into(),
            mode: Mode::Times,
            repeat: 1,
            events: vec![step; 25],
        }];
        assert!(settings.problem().unwrap().contains("Longa"));
    }

    #[test]
    fn the_slider_reaches_every_dpi_the_sensor_accepts() {
        assert_eq!((dpi_at(0.0), dpi_at(1.0)), (50, 25000));
        for dpi in [50, 800, 1600, 9950, 10000, 10100, 19900, 20200, 25000] {
            assert_eq!(dpi_at(dpi_place(dpi)), dpi);
        }
    }
}
