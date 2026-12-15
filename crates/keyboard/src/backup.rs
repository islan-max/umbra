//! Everything stored on the keyboard, saved to `keyboard-backups/`. Read-only on the device.
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};
use umbra_core::hex;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;

use crate::codec::Info;
use crate::{Data, Error, Result};

fn timestamp() -> String {
    let t = unsafe {
        let mut t = std::mem::zeroed();
        GetLocalTime(&mut t);
        t
    };
    format!(
        "{:04}{:02}{:02}-{:02}{:02}{:02}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    )
}

pub fn save(dir: &Path, label: &str, info: &Info, data: &Data) -> Result<PathBuf> {
    let io = |e: std::io::Error| Error::Device(format!("não consegui salvar o backup: {e}"));
    fs::create_dir_all(dir).map_err(io)?;
    let path = dir.join(format!("{label}-{}.json", timestamp()));
    let mut file = Map::new();
    file.insert("info".into(), json!(info));
    for (name, bytes) in data {
        file.insert((*name).into(), Value::String(hex(bytes)));
    }
    fs::write(
        &path,
        serde_json::to_vec_pretty(&Value::Object(file)).map_err(|e| Error::Invalid(e.to_string()))?,
    )
    .map_err(io)?;
    Ok(path)
}

/// Newest first.
pub fn list(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.ends_with(".json"))
        .collect();
    names.sort_by(|a, b| b.cmp(a));
    names
}

pub fn read(dir: &Path, name: &str) -> Result<Value> {
    if Path::new(name).file_name().and_then(|n| n.to_str()) != Some(name) || !name.ends_with(".json") {
        return Err(Error::Invalid("backup não encontrado".into()));
    }
    let bytes = fs::read(dir.join(name)).map_err(|_| Error::Invalid("backup não encontrado".into()))?;
    serde_json::from_slice(&bytes).map_err(|_| Error::Invalid("backup ilegível".into()))
}
