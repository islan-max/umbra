//! What every device module has in common.
use std::path::PathBuf;

use serde_json::{Value, json};

pub type Result<T> = std::result::Result<T, String>;

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn unhex(text: &str) -> Result<Vec<u8>> {
    if !text.len().is_multiple_of(2) || !text.is_ascii() {
        return Err("hexadecimal inválido".into());
    }
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).map_err(|_| "hexadecimal inválido".to_string()))
        .collect()
}

/// An answer to one request from the interface.
pub struct Reply {
    pub status: u16,
    pub body: Value,
}

impl Reply {
    pub fn ok(body: Value) -> Self {
        Self { status: 200, body }
    }

    pub fn error(status: u16, message: impl ToString) -> Self {
        Self {
            status,
            body: json!({ "error": message.to_string() }),
        }
    }

    pub fn not_found() -> Self {
        Self::error(404, "not found")
    }

    /// 400 for bad input, so the interface shows the reason.
    pub fn from(result: Result<Value>) -> Self {
        result.map_or_else(|message| Self::error(400, message), Self::ok)
    }
}

pub type Notify = Box<dyn Fn() + Send + Sync>;

/// A device the interface can talk to. `path` is relative to the module, e.g. `api/state`.
pub trait Module: Send + Sync {
    fn handle(&self, method: &str, path: &str, body: &[u8]) -> Reply;

    /// `notify` is called whenever the state changes on its own, such as the battery.
    fn on_change(&self, _notify: Notify) {}

    /// Called about once a second while the window is open.
    fn tick(&self) {}

    /// Called when the window closes: leave the device in a normal state.
    fn stop(&self) {}
}

/// Where profiles and backups live: `UMBRA_DATA`, or the `data` folder next to the executable.
/// Running from a source checkout (`target/release`), the checkout's own `data` folder is used.
pub fn data_dir() -> PathBuf {
    if let Some(path) = std::env::var_os("UMBRA_DATA") {
        return path.into();
    }
    let Some(folder) = std::env::current_exe().ok().and_then(|exe| exe.parent().map(|p| p.to_path_buf())) else {
        return "data".into();
    };
    let beside = folder.join("data");
    let checkout = folder
        .ancestors()
        .skip(1)
        .take(3)
        .find(|dir| dir.join("Cargo.toml").is_file())
        .map(|dir| dir.join("data"));
    match checkout {
        Some(data) if !beside.exists() => data,
        _ => beside,
    }
}
