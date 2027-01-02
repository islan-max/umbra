//! Settings model: defaults, validation, profiles saved in `mouse.json`.
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use umbra_core::{Result, hex};

use crate::{protocol, vendor};

const COLORS: [&str; 8] = [
    "#ff0000", "#00ff00", "#0000ff", "#ffff00", "#00ffff", "#ff00ff", "#ff4000", "#ffffff",
];
const DEFAULT_DPI: [u32; 8] = [800, 1600, 2400, 3200, 8000, 25000, 25000, 25000];

pub fn defaults() -> Value {
    let stages: Vec<Value> = (0..8)
        .map(|i| json!({ "dpi": DEFAULT_DPI[i], "on": i < 6, "color": COLORS[i] }))
        .collect();
    let buttons: Vec<Value> = protocol::BUTTON_DEFAULTS.iter().map(|a| json!({ "action": a })).collect();
    json!({
        "polling": 1000, "debounce": 8, "sleep": 10, "deep_sleep": 10, "ripple": true, "angle_snap": false,
        "dpi": { "active": 1, "stages": stages }, "buttons": buttons, "macros": [],
    })
}

/// Every packet these settings need, in sending order. Fails on invalid input.
pub fn reports(settings: &Value) -> Result<Vec<(String, Vec<u8>)>> {
    use protocol::{flag, list, number, text};
    let dpi = settings.get("dpi").ok_or("campo ausente: dpi")?;
    let buttons = list(settings, "buttons")?;
    let mut out = vec![
        (
            "dpi".to_string(),
            protocol::dpi_report(
                list(dpi, "stages")?,
                number(dpi, "active")? as usize,
                flag(settings, "angle_snap")?,
                flag(settings, "ripple")?,
            )?,
        ),
        (
            "power".into(),
            protocol::power_report(
                number(settings, "sleep")?,
                number(settings, "deep_sleep")? as i64,
                number(settings, "debounce")? as i64,
                [0; 3],
            )?,
        ),
        ("polling".into(), protocol::polling_report(number(settings, "polling")? as u32)?),
        ("buttons".into(), protocol::buttons_report(buttons)?),
    ];
    let macros = list(settings, "macros")?;
    for (index, button) in buttons.iter().enumerate() {
        if text(button, "action")? != "macro" {
            continue;
        }
        let wanted = button.get("macro");
        let found = macros.iter().find(|m| m.get("id") == wanted && wanted.is_some());
        let m = found.ok_or("a button points to a macro that does not exist")?;
        let repeat = m.get("repeat").and_then(Value::as_f64).unwrap_or(1.0);
        let number = protocol::BUTTON_NUMBERS[index];
        out.push((
            format!("macro{number}"),
            protocol::macro_report(number, text(m, "mode")?, repeat, list(m, "events")?)?,
        ));
    }
    Ok(out)
}

#[derive(Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    pub settings: Value,
}

#[derive(Serialize, Deserialize)]
pub struct Data {
    pub profiles: Vec<Profile>,
    pub active: usize,
    #[serde(default)]
    pub applied: BTreeMap<String, String>,
    #[serde(default)]
    pub applied_settings: Option<Value>,
    #[serde(default = "white")]
    pub color: String,
    /// Mouse that confirmed `applied`.
    #[serde(default)]
    pub model: u8,
}

fn white() -> String {
    "white".into()
}

pub struct Store {
    path: PathBuf,
    pub data: Data,
}

impl Store {
    pub fn open(path: PathBuf) -> Self {
        let saved = fs::read(&path).ok().and_then(|bytes| serde_json::from_slice::<Data>(&bytes).ok());
        let mut data = saved.filter(|d| d.active < d.profiles.len()).unwrap_or_else(first_run);
        if data.model != protocol::MODEL {
            data.applied.clear(); // this mouse has not received any of it
            data.applied_settings = None;
            data.model = protocol::MODEL;
        }
        Self { path, data }
    }

    pub fn save(&self) -> Result<()> {
        let fail = |e: std::io::Error| format!("não consegui salvar: {e}");
        if let Some(folder) = self.path.parent() {
            fs::create_dir_all(folder).map_err(fail)?;
        }
        let temp = self.path.with_extension("tmp");
        fs::write(&temp, serde_json::to_vec_pretty(&self.data).map_err(|e| e.to_string())?).map_err(fail)?;
        fs::rename(temp, &self.path).map_err(fail)
    }

    pub fn current(&self) -> &Profile {
        &self.data.profiles[self.data.active]
    }

    /// Saves to the current profile. The mouse only gets it when something is applied.
    pub fn keep(&mut self, settings: Value) -> Result<()> {
        reports(&settings)?; // what is saved can always be sent later
        self.data.profiles[self.data.active].settings = settings;
        self.save()
    }

    pub fn profile_action(&mut self, op: &str, index: Option<usize>, name: Option<&str>, settings: Option<Value>) -> Result<()> {
        let name = name.filter(|n| !n.is_empty()).map(|n| n.chars().take(40).collect::<String>());
        let data = &mut self.data;
        match op {
            "select" if index.is_some_and(|i| i < data.profiles.len()) => data.active = index.unwrap_or(0),
            "create" => {
                let settings = settings.unwrap_or_else(|| data.profiles[data.active].settings.clone());
                reports(&settings)?; // reject broken imports
                data.profiles.push(Profile {
                    name: name.unwrap_or_else(|| "Novo perfil".into()),
                    settings,
                });
                data.active = data.profiles.len() - 1;
            }
            "rename" if name.is_some() => data.profiles[data.active].name = name.unwrap_or_default(),
            "delete" if data.profiles.len() > 1 => {
                data.profiles.remove(data.active);
                data.active = 0;
            }
            _ => return Err("invalid profile operation".into()),
        }
        self.save()
    }
}

fn first_run() -> Data {
    let imported = vendor::read_settings();
    let settings = imported.clone().unwrap_or_else(defaults);
    // What the original program saved is what the mouse already has.
    let applied = match (&imported, reports(&settings)) {
        (Some(_), Ok(all)) => all.into_iter().map(|(name, bytes)| (name, hex(&bytes))).collect(),
        _ => BTreeMap::new(),
    };
    Data {
        profiles: vec![Profile {
            name: "Meu perfil".into(),
            settings,
        }],
        active: 0,
        applied,
        applied_settings: imported,
        color: white(),
        model: protocol::MODEL,
    }
}
