//! Pichau VirgoPro magnetic keyboard.
pub mod backup;
pub mod codec;
pub mod controller;
pub mod device;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::{fmt, fs};

use serde::Deserialize;
use serde_json::{Value, json};
use umbra_core::{Module, Notify, Reply, data_dir};

use codec::{Action, Item, Macro};
use controller::Controller;
use device::Keyboard;

/// Everything stored on the keyboard, by section name.
pub type Data = BTreeMap<&'static str, Vec<u8>>;

#[derive(Debug)]
pub enum Error {
    /// The keyboard is missing or did not answer.
    Device(String),
    /// The request itself was wrong.
    Invalid(String),
}

impl From<String> for Error {
    fn from(message: String) -> Self {
        Self::Invalid(message)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let (Self::Device(m) | Self::Invalid(m)) = self;
        f.write_str(m)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// The ones it is sold in.
pub const COLORS: [&str; 3] = ["black", "white", "grey"];

/// The keyboard page's backend.
pub struct Panel {
    controller: Controller,
    /// The color of the person's keyboard, which it does not tell, and where it is saved.
    color: Mutex<&'static str>,
    notes: PathBuf,
}

impl Panel {
    pub fn new() -> Self {
        let controller = Controller::new(Arc::new(Keyboard::new()), data_dir().join("keyboard-backups"));
        Self::with(controller, data_dir().join("keyboard.json"))
    }

    pub fn with(controller: Controller, notes: PathBuf) -> Self {
        let saved: Value = fs::read(&notes)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let color = COLORS.into_iter().find(|name| saved["color"] == *name).unwrap_or(COLORS[0]);
        Self {
            controller,
            color: Mutex::new(color),
            notes,
        }
    }

    pub fn color(&self) -> &'static str {
        *self.color.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn set_color(&self, body: &[u8]) -> Result<Value> {
        let asked = parse::<Value>(body)?;
        let Some(color) = COLORS.into_iter().find(|name| asked["color"] == *name) else {
            return Err(Error::Invalid("cor desconhecida".into()));
        };
        let fail = |e: std::io::Error| Error::Invalid(format!("não consegui salvar: {e}"));
        if let Some(folder) = self.notes.parent() {
            fs::create_dir_all(folder).map_err(fail)?;
        }
        let temp = self.notes.with_extension("tmp");
        fs::write(&temp, json!({ "color": color }).to_string()).map_err(fail)?;
        fs::rename(temp, &self.notes).map_err(fail)?;
        *self.color.lock().unwrap_or_else(PoisonError::into_inner) = color;
        Ok(json!({ "color": color }))
    }
}

impl Default for Panel {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Deserialize)]
struct KeyRequest {
    layer: String,
    index: usize,
    action: Option<Action>,
}

fn parse<'a, T: Deserialize<'a>>(body: &'a [u8]) -> Result<T> {
    serde_json::from_slice(if body.is_empty() { b"{}" } else { body }).map_err(|e| Error::Invalid(e.to_string()))
}

impl Panel {
    fn act(&self, path: &str, body: &[u8]) -> Result<Value> {
        let c = &self.controller;
        let field = |name: &str| -> Result<Value> { Ok(parse::<Value>(body)?.get(name).cloned().unwrap_or(Value::Null)) };
        match path {
            "api/live" => return c.set_live(field("mode")?.as_str().unwrap_or("")).map(|_| json!({})),
            "api/key" => {
                let r: KeyRequest = parse(body)?;
                c.set_key(&r.layer, r.index, r.action)?;
            }
            "api/travel" => {
                let keys: Vec<usize> = serde_json::from_value(field("keys")?).map_err(|e| Error::Invalid(e.to_string()))?;
                c.set_travel(&keys, &field("changes")?)?;
            }
            "api/settings" => c.set_settings(&field("changes")?)?,
            "api/colors" => {
                let keys: Vec<usize> = serde_json::from_value(field("keys")?).map_err(|e| Error::Invalid(e.to_string()))?;
                c.set_colors(&keys, field("color")?.as_str().unwrap_or(""))?;
            }
            "api/advanced" => {
                let items: Vec<Item> = serde_json::from_value(field("items")?).map_err(|e| Error::Invalid(e.to_string()))?;
                c.set_advanced(&items)?;
            }
            "api/macros" => {
                let macros: Vec<Macro> = serde_json::from_value(field("macros")?).map_err(|e| Error::Invalid(e.to_string()))?;
                c.set_macros(&macros)?;
            }
            "api/reset" => c.reset(field("section")?.as_str().unwrap_or(""))?,
            "api/backup" => {
                c.save_backup()?;
            }
            "api/restore" => c.restore(field("name")?.as_str().unwrap_or(""))?,
            "api/reload" => c.reload()?,
            _ => return Err(Error::Invalid("not found".into())),
        }
        c.state()
    }
}

impl Module for Panel {
    fn on_change(&self, notify: Notify) {
        self.controller.on_live(notify);
    }

    fn handle(&self, method: &str, path: &str, body: &[u8]) -> Reply {
        let result = match (method, path) {
            ("GET", "api/state") => self.controller.state(),
            ("GET", "api/live") => Ok(self.controller.live()),
            ("GET", "api/color") => Ok(json!({ "color": self.color() })),
            ("POST", "api/color") => self.set_color(body),
            (
                "POST",
                "api/live" | "api/key" | "api/travel" | "api/settings" | "api/colors" | "api/advanced" | "api/macros" | "api/reset"
                | "api/backup" | "api/restore" | "api/reload",
            ) if body.len() <= 500_000 => self.act(path, body),
            _ => return Reply::not_found(),
        };
        match result {
            Ok(body) => Reply::ok(body),
            Err(Error::Device(message)) => Reply::error(503, message),
            Err(Error::Invalid(message)) => Reply::error(400, message),
        }
    }
}
