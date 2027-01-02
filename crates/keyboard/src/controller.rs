//! What the app can do with the keyboard. Every change is read back and checked.
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use umbra_core::{Notify, Result as Plain, unhex};

use crate::codec::{self, Action, Info, Item, Macro, TravelDecoder};
use crate::device::*;
use crate::{Data, Error, Result, backup};

/// What the keys do, and what they do with Fn held.
const LAYERS: [(&str, &str); 2] = [("base", "keys"), ("fn", "fn_keys")];

/// section -> (read command, write command)
const SECTIONS: [(&str, u8, u8); 7] = [
    ("settings", GET_SETTINGS, SET_SETTINGS),
    ("keys", GET_KEYS, SET_KEYS),
    ("fn_keys", GET_FN, SET_FN),
    ("colors", GET_COLORS, SET_COLORS),
    ("travel", GET_TRAVEL, SET_TRAVEL),
    ("advanced", GET_ADVANCED, SET_ADVANCED),
    ("macros", GET_MACROS, SET_MACROS),
];

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Off,
    Test,
    Calibration,
}

struct Inner {
    data: Option<Data>,
    info: Option<Info>,
    saved_before_change: bool,
    last_try: Option<Instant>,
}

pub struct Controller {
    link: Arc<dyn Link>,
    backups: PathBuf,
    inner: Mutex<Inner>,
    travel: Arc<Mutex<TravelDecoder>>,
    live: Mutex<Mode>,
}

fn bad<T>(message: &str) -> Result<T> {
    Err(Error::Invalid(message.into()))
}

fn snapshot(link: &dyn Link) -> Result<(Info, Data)> {
    let info = link.info().ok_or_else(|| Error::Device("teclado sem descrição".into()))?;
    let keys = info.key_slots * 3;
    let mut data = Data::new();
    for (name, command, size) in [
        ("settings", GET_SETTINGS, 64),
        ("default_keys", GET_DEFAULT_KEYS, keys),
        ("keys", GET_KEYS, keys),
        ("fn_default", GET_FN_DEFAULT, keys),
        ("fn_keys", GET_FN, keys),
        ("colors", GET_COLORS, keys),
        ("travel", GET_TRAVEL, info.travel_bytes),
        ("advanced", GET_ADVANCED, info.advanced_bytes),
        ("macros", GET_MACROS, info.macro_bytes),
    ] {
        data.insert(name, link.read(command, size)?);
    }
    Ok((info, data))
}

impl Controller {
    pub fn new(link: Arc<dyn Link>, backups: PathBuf) -> Self {
        let inner = Inner {
            data: None,
            info: None,
            saved_before_change: false,
            last_try: None,
        };
        Self {
            link,
            backups,
            inner: Mutex::new(inner),
            travel: Arc::default(),
            live: Mutex::new(Mode::Off),
        }
    }

    /// Tests that start from a keyboard whose memory is already known.
    pub fn with_data(link: Arc<dyn Link>, backups: PathBuf, info: Info, data: Data) -> Self {
        let controller = Self::new(link, backups);
        *controller.inner.lock().unwrap() = Inner {
            data: Some(data),
            info: Some(info),
            saved_before_change: true,
            last_try: None,
        };
        controller
    }

    // ------------------------------------------------------------ connection
    fn connect(&self, g: &mut Inner) -> Result<()> {
        if self.link.connected() && g.data.is_some() {
            return Ok(());
        }
        if g.last_try.is_some_and(|t| t.elapsed() < Duration::from_millis(1500)) {
            return Err(Error::Device("teclado não encontrado".into()));
        }
        g.last_try = Some(Instant::now());
        g.data = None;
        self.link.open(self.travel.clone())?;
        let (info, data) = snapshot(&*self.link)?;
        (g.info, g.data, g.last_try) = (Some(info), Some(data), None);
        Ok(())
    }

    fn session(&self) -> Result<MutexGuard<'_, Inner>> {
        let mut g = self.inner.lock().unwrap();
        self.connect(&mut g)?;
        Ok(g)
    }

    pub fn reload(&self) -> Result<()> {
        let mut g = self.session()?;
        let (info, data) = snapshot(&*self.link)?;
        (g.info, g.data) = (Some(info), Some(data));
        Ok(())
    }

    // ------------------------------------------------------------ reading
    pub fn state(&self) -> Result<Value> {
        let mut g = self.inner.lock().unwrap();
        if let Err(Error::Device(error)) = self.connect(&mut g) {
            return Ok(json!({ "connected": false, "error": error }));
        }
        let (Some(info), Some(data)) = (&g.info, &g.data) else {
            return bad("sem dados");
        };
        let actions = |raw: &[u8]| raw.chunks(3).map(|c| codec::key_action([c[0], c[1], c[2]])).collect::<Vec<_>>();
        let colors: Vec<String> = data["colors"]
            .chunks(3)
            .map(|c| format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]))
            .collect();
        Ok(json!({
            "connected": true,
            "info": info,
            "keys": actions(&data["keys"]),
            "defaultKeys": actions(&data["default_keys"]),
            "fnKeys": actions(&data["fn_keys"]),
            "fnDefault": actions(&data["fn_default"]),
            // An all-zero Fn area means the firmware has no editable Fn layer
            // (the official software applies the same test).
            "fnSupported": data["fn_default"].iter().any(|&b| b != 0) || data["fn_keys"].iter().any(|&b| b != 0),
            "travel": codec::decode_travel(&data["travel"], info),
            "settings": codec::decode_settings(&data["settings"], info),
            "colors": colors,
            "advanced": codec::decode_advanced(&data["advanced"], &data["keys"], info),
            "macros": codec::decode_macros(&data["macros"]),
            "backups": backup::list(&self.backups),
        }))
    }

    // ------------------------------------------------------------ writing
    fn data<'a>(&self, g: &'a Inner) -> &'a Data {
        g.data.as_ref().expect("connected")
    }

    fn info(&self, g: &Inner) -> Info {
        g.info.clone().expect("connected")
    }

    /// Writes one section, reads it back, and keeps the cache honest.
    fn put(&self, g: &mut Inner, section: &str, new: Vec<u8>) -> Result<()> {
        if self.data(g)[section] == new {
            return Ok(());
        }
        if !g.saved_before_change {
            self.save_backup_in("antes-de-mudar")?;
            g.saved_before_change = true;
        }
        let (name, get, put) = *SECTIONS
            .iter()
            .find(|(n, ..)| *n == section)
            .ok_or_else(|| Error::Invalid("seção desconhecida".into()))?;
        self.link.write(put, &new)?;
        let stored = self.link.read(get, new.len())?;
        let ok = stored == new;
        g.data.as_mut().expect("connected").insert(name, stored);
        if ok {
            Ok(())
        } else {
            Err(Error::Device(format!("o teclado não guardou a mudança ({section})")))
        }
    }

    /// `action` of `None` restores the factory function of that key.
    pub fn set_key(&self, layer: &str, index: usize, action: Option<Action>) -> Result<()> {
        let mut g = self.session()?;
        self.set_key_in(&mut g, layer, index, action)
    }

    fn set_key_in(&self, g: &mut Inner, layer: &str, index: usize, action: Option<Action>) -> Result<()> {
        let (section, source) = match layer {
            "base" => ("keys", "default_keys"),
            "fn" => ("fn_keys", "fn_default"),
            _ => return bad("camada desconhecida"),
        };
        let info = self.info(g);
        if index >= info.key_slots {
            return bad("tecla inválida");
        }
        if layer == "base" {
            let items = codec::decode_advanced(&self.data(g)["advanced"], &self.data(g)["keys"], &info);
            if items.iter().any(|i| codec::item_keys(i).contains(&index)) {
                let rest = items
                    .into_iter()
                    .filter(|i| !codec::item_keys(i).contains(&index))
                    .collect::<Vec<_>>();
                self.set_advanced_in(g, &rest)?;
            }
        }
        let mut new = self.data(g)[section].clone();
        let bytes = match action {
            None => {
                let from = &self.data(g)[source];
                [from[index * 3], from[index * 3 + 1], from[index * 3 + 2]]
            }
            Some(action) => codec::key_bytes(&action)?,
        };
        new[index * 3..index * 3 + 3].copy_from_slice(&bytes);
        self.put(g, section, new)
    }

    pub fn set_travel(&self, indexes: &[usize], changes: &Value) -> Result<()> {
        let mut g = self.session()?;
        let new = codec::edit_travel(&self.data(&g)["travel"], &self.info(&g), indexes, changes)?;
        self.put(&mut g, "travel", new)
    }

    pub fn set_settings(&self, changes: &Value) -> Result<()> {
        let mut g = self.session()?;
        let new = codec::edit_settings(&self.data(&g)["settings"], &self.info(&g), changes)?;
        self.put(&mut g, "settings", new)
    }

    pub fn set_colors(&self, indexes: &[usize], color: &str) -> Result<()> {
        let mut g = self.session()?;
        let rgb = codec::parse_color(color)?;
        let mut new = self.data(&g)["colors"].clone();
        for &index in indexes {
            if index >= new.len() / 3 {
                return bad("tecla inválida");
            }
            new[index * 3..index * 3 + 3].copy_from_slice(&rgb);
        }
        self.put(&mut g, "colors", new)
    }

    pub fn set_advanced(&self, items: &[Item]) -> Result<()> {
        let mut g = self.session()?;
        self.set_advanced_in(&mut g, items)
    }

    fn set_advanced_in(&self, g: &mut Inner, items: &[Item]) -> Result<()> {
        let data = self.data(g);
        let (storage, keymap) = codec::encode_advanced(items, &data["keys"], &data["default_keys"], &self.info(g))?;
        self.put(g, "advanced", storage)?;
        self.put(g, "keys", keymap)
    }

    pub fn set_macros(&self, macros: &[Macro]) -> Result<()> {
        let mut g = self.session()?;
        self.set_macros_in(&mut g, macros)
    }

    /// Changes one macro, and then `keys` are the ones that play it. Without steps it is gone. With Fn held, the keys
    /// that play it only follow how it repeats.
    pub fn set_macro(&self, index: usize, one: Macro, mode: &str, count: Option<u32>, keys: &[usize]) -> Result<()> {
        let mut g = self.session()?;
        let action = Action::Macro {
            index: index as u32,
            mode: mode.into(),
            count,
        };
        // Nothing is written before all of it makes sense.
        codec::key_bytes(&action)?;
        if keys.iter().any(|key| *key >= self.info(&g).key_slots) {
            return bad("tecla inválida");
        }
        let gone = one.events.is_empty();
        let mut macros = codec::decode_macros(&self.data(&g)["macros"]);
        macros.resize(macros.len().max(index + 1), Macro { events: Vec::new() });
        macros[index] = one;
        self.set_macros_in(&mut g, &macros)?;
        if gone {
            return Ok(());
        }
        for (layer, section) in LAYERS {
            let keymap = self.data(&g)[section].clone();
            for (key, raw) in keymap.as_chunks().0.iter().enumerate() {
                let now = codec::key_action(*raw);
                let plays = matches!(now, Action::Macro { index: other, .. } if other as usize == index);
                let wanted = if layer == "base" { keys.contains(&key) } else { plays };
                if wanted && now != action {
                    self.set_key_in(&mut g, layer, key, Some(action.clone()))?;
                } else if plays && !wanted {
                    self.set_key_in(&mut g, layer, key, None)?;
                }
            }
        }
        Ok(())
    }

    fn set_macros_in(&self, g: &mut Inner, macros: &[Macro]) -> Result<()> {
        let used = macros.iter().rposition(|m| !m.events.is_empty()).map_or(0, |last| last + 1);
        let macros = &macros[..used];
        let area = codec::encode_macros(macros, self.info(g).macro_bytes)?;
        self.put(g, "macros", area)?;
        // Keys that pointed at a macro which no longer exists go back to normal.
        for (layer, section) in LAYERS {
            let keymap = self.data(g)[section].clone();
            for index in 0..keymap.len() / 3 {
                let (type_, number) = (keymap[index * 3], keymap[index * 3 + 1] as usize);
                if (type_ == codec::MACRO_MODE || type_ == codec::MACRO_COUNT) && macros.get(number).is_none_or(|m| m.events.is_empty()) {
                    self.set_key_in(g, layer, index, None)?;
                }
            }
        }
        Ok(())
    }

    /// Puts one section back to factory values.
    pub fn reset(&self, section: &str) -> Result<()> {
        let mut g = self.session()?;
        match section {
            "keys" => {
                let blank = vec![0; self.data(&g)["advanced"].len()];
                self.put(&mut g, "advanced", blank)?;
                let factory = self.data(&g)["default_keys"].clone();
                self.put(&mut g, "keys", factory)
            }
            "fn_keys" => {
                let factory = self.data(&g)["fn_default"].clone();
                self.put(&mut g, "fn_keys", factory)
            }
            "travel" => {
                let factory = codec::default_travel(&self.info(&g), self.data(&g)["travel"].len());
                self.put(&mut g, "travel", factory)
            }
            _ => bad("seção desconhecida"),
        }
    }

    // ------------------------------------------------------------ backups
    fn save_backup_in(&self, label: &str) -> Result<PathBuf> {
        let (info, data) = snapshot(&*self.link)?;
        backup::save(&self.backups, label, &info, &data)
    }

    pub fn save_backup(&self) -> Result<String> {
        let _g = self.session()?;
        let path = self.save_backup_in("manual")?;
        Ok(path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())
    }

    pub fn restore(&self, name: &str) -> Result<()> {
        let mut g = self.session()?;
        let saved = backup::read(&self.backups, name)?;
        let mut wanted = Vec::new();
        for (section, ..) in SECTIONS {
            let text = saved[section]
                .as_str()
                .ok_or_else(|| Error::Invalid("este backup é de outro teclado".into()))?;
            let bytes: Plain<Vec<u8>> = unhex(text);
            let bytes = bytes?;
            if bytes.len() != self.data(&g)[section].len() {
                return bad("este backup é de outro teclado");
            }
            wanted.push((section, bytes));
        }
        // Settings and colors first, then the memory areas keys depend on.
        let order = ["settings", "colors", "travel", "macros", "advanced", "keys", "fn_keys"];
        for section in order {
            if let Some((_, bytes)) = wanted.iter().find(|(s, _)| *s == section) {
                self.put(&mut g, section, bytes.clone())?;
            }
        }
        Ok(())
    }

    // ------------------------------------------------------------ live travel
    /// `off`, `test` (watch key depth) or `calibration`.
    pub fn set_live(&self, mode: &str) -> Result<()> {
        let wanted = match mode {
            "off" => Mode::Off,
            "test" => Mode::Test,
            "calibration" => Mode::Calibration,
            _ => return bad("modo desconhecido"),
        };
        let _g = self.session()?;
        let mut live = self.live.lock().unwrap();
        match *live {
            Mode::Test => self.link.command(TRAVEL_TEST, &[0])?,
            Mode::Calibration => self.link.command(CALIBRATION, &[0])?,
            Mode::Off => {}
        }
        *live = Mode::Off;
        self.travel.lock().unwrap().clear();
        match wanted {
            Mode::Test => {
                self.link.command(CALIBRATION, &[0])?;
                self.link.command(TRAVEL_TEST, &[1])?;
            }
            Mode::Calibration => self.link.command(CALIBRATION, &[1])?,
            Mode::Off => {}
        }
        *live = wanted;
        Ok(())
    }

    /// `notify` is called whenever `live` has something new.
    pub fn on_live(&self, notify: Notify) {
        self.travel.lock().unwrap().bell = Some(notify);
    }

    pub fn live(&self) -> Value {
        let step = self
            .inner
            .try_lock()
            .ok()
            .and_then(|g| g.info.as_ref().map(|i| i.step_mm))
            .unwrap_or(0.1);
        let travel = self.travel.lock().unwrap();
        let values: serde_json::Map<String, Value> = travel
            .values
            .iter()
            .map(|(k, v)| (k.to_string(), json!((*v as f64 * step * 100.0).round() / 100.0)))
            .collect();
        json!({ "values": values, "calibrated": travel.calibrated })
    }
}
