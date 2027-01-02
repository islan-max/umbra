//! Pichau VirgoPro magnetic keyboard.
pub mod backup;
pub mod codec;
pub mod controller;
pub mod device;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::{fmt, fs};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use umbra_core::{Module, Notify, Reply, data_dir};

use codec::{Action, Item, Macro, MacroEvent};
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

/// What the keyboard does not keep about a macro: its name, and how it repeats while no key plays it.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct Note {
    pub name: String,
    pub mode: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<u32>,
}

/// What is saved in the computer, because the keyboard has no place for it.
#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default)]
struct Notes {
    color: String,
    /// By the number of each macro.
    macros: Vec<Note>,
}

/// The keyboard page's backend.
pub struct Panel {
    controller: Controller,
    notes: Mutex<Notes>,
    file: PathBuf,
}

impl Panel {
    pub fn new() -> Self {
        let controller = Controller::new(Arc::new(Keyboard::new()), data_dir().join("keyboard-backups"));
        Self::with(controller, data_dir().join("keyboard.json"))
    }

    pub fn with(controller: Controller, file: PathBuf) -> Self {
        let saved = fs::read(&file).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok());
        Self {
            controller,
            notes: Mutex::new(saved.unwrap_or_default()),
            file,
        }
    }

    fn notes(&self) -> MutexGuard<'_, Notes> {
        self.notes.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The one of the person's keyboard, which it does not tell.
    pub fn color(&self) -> &'static str {
        let notes = self.notes();
        COLORS.into_iter().find(|name| notes.color == *name).unwrap_or(COLORS[0])
    }

    /// What is in the memory only changes if the file did.
    fn note(&self, change: impl FnOnce(&mut Notes)) -> Result<()> {
        let mut notes = self.notes();
        let mut new = notes.clone();
        change(&mut new);
        let fail = |e: std::io::Error| Error::Invalid(format!("não consegui salvar: {e}"));
        if let Some(folder) = self.file.parent() {
            fs::create_dir_all(folder).map_err(fail)?;
        }
        let temp = self.file.with_extension("tmp");
        fs::write(&temp, json!(new).to_string()).map_err(fail)?;
        fs::rename(temp, &self.file).map_err(fail)?;
        *notes = new;
        Ok(())
    }

    fn set_color(&self, body: &[u8]) -> Result<Value> {
        let asked = parse::<Value>(body)?;
        let Some(color) = COLORS.into_iter().find(|name| asked["color"] == *name) else {
            return Err(Error::Invalid("cor desconhecida".into()));
        };
        self.note(|notes| notes.color = color.into())?;
        Ok(json!({ "color": color }))
    }

    fn set_macro(&self, body: &[u8]) -> Result<()> {
        let MacroRequest { index, events, note, keys } = parse(body)?;
        let gone = events.is_empty();
        self.controller.set_macro(index, Macro { events }, &note.mode, note.count, &keys)?;
        self.note(|notes| {
            notes.macros.resize(notes.macros.len().max(index + 1), Note::default());
            notes.macros[index] = if gone { Note::default() } else { note };
        })
    }

    /// Puts back what a backup has. A macro that came from it does not have the name of the one that was there.
    fn restore(&self, name: &str) -> Result<()> {
        let before = self.controller.state()?["macros"].take();
        let restored = self.controller.restore(name);
        let after = self.controller.state()?["macros"].take();
        if before != after {
            self.note(|notes| {
                for (index, note) in notes.macros.iter_mut().enumerate() {
                    if before[index] != after[index] {
                        *note = Note::default();
                    }
                }
            })?;
        }
        restored
    }

    fn state(&self) -> Result<Value> {
        let mut state = self.controller.state()?;
        state["notes"] = json!(self.notes().macros);
        Ok(state)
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

#[derive(Deserialize)]
struct MacroRequest {
    index: usize,
    events: Vec<MacroEvent>,
    note: Note,
    /// The ones that play it.
    keys: Vec<usize>,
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
            "api/macro" => self.set_macro(body)?,
            "api/reset" => c.reset(field("section")?.as_str().unwrap_or(""))?,
            "api/backup" => {
                c.save_backup()?;
            }
            "api/restore" => self.restore(field("name")?.as_str().unwrap_or(""))?,
            "api/reload" => c.reload()?,
            _ => return Err(Error::Invalid("not found".into())),
        }
        self.state()
    }
}

impl Module for Panel {
    fn on_change(&self, notify: Notify) {
        self.controller.on_live(notify);
    }

    fn handle(&self, method: &str, path: &str, body: &[u8]) -> Reply {
        let result = match (method, path) {
            ("GET", "api/state") => self.state(),
            ("GET", "api/live") => Ok(self.controller.live()),
            ("GET", "api/color") => Ok(json!({ "color": self.color() })),
            ("POST", "api/color") => self.set_color(body),
            (
                "POST",
                "api/live" | "api/key" | "api/travel" | "api/settings" | "api/colors" | "api/advanced" | "api/macro" | "api/reset"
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
