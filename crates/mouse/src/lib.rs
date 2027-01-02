//! Attack Shark V6, through its 2.4 GHz receiver (1d57:fa60).
pub mod protocol;
pub mod store;
pub mod vendor;

use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread::{sleep, spawn};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use umbra_core::{Module, Notify, Reply, Result, data_dir, hex};
use umbra_hid::{Access, Handle, Interface, describe, open, read, set_feature};

const VID: u16 = 0x1D57;
const PID: u16 = 0xFA60;
const NO_ACK: i32 = -1;

/// The receiver: tracks whether the mouse is awake and its battery, and writes settings.
pub struct Mouse {
    plugged: AtomicBool,
    battery: AtomicI32,
    last_seen: AtomicU64, // milliseconds since `born`, +1; 0 = never
    born: Instant,
    wanted_ack: AtomicI32,
    ack: (Mutex<bool>, Condvar),
    write_lock: Mutex<()>,
    notify: OnceLock<Notify>,
}

fn interface(usage_page: u16) -> Option<Interface> {
    describe(VID, PID).into_iter().find(|d| d.usage_page == usage_page)
}

fn padded(packet: &[u8], size: usize) -> Vec<u8> {
    let mut out = packet.to_vec();
    out.resize(size.max(packet.len()), 0);
    out
}

impl Mouse {
    pub fn start() -> Arc<Self> {
        let mouse = Arc::new(Self {
            plugged: AtomicBool::new(false),
            battery: AtomicI32::new(-1),
            last_seen: AtomicU64::new(0),
            born: Instant::now(),
            wanted_ack: AtomicI32::new(NO_ACK),
            ack: (Mutex::new(false), Condvar::new()),
            write_lock: Mutex::new(()),
            notify: OnceLock::new(),
        });
        let listener = mouse.clone();
        spawn(move || listener.listen());
        mouse
    }

    pub fn plugged(&self) -> bool {
        self.plugged.load(Relaxed)
    }

    pub fn battery(&self) -> Option<i32> {
        Some(self.battery.load(Relaxed)).filter(|b| *b >= 0)
    }

    /// The mouse talked to the receiver recently (it sleeps when idle).
    pub fn awake(&self) -> bool {
        let seen = self.last_seen.load(Relaxed);
        self.plugged() && seen > 0 && self.born.elapsed().as_millis() as u64 + 1 - seen < 8000
    }

    /// Follows the status channel, reconnecting after unplug.
    fn listen(&self) {
        loop {
            let channel = interface(0x0A).and_then(|i| open(&i.path, Access::Read).map(|h| (h, i.input_len)));
            let Some((handle, length)) = channel else {
                self.lost();
                sleep(Duration::from_millis(1500));
                continue;
            };
            self.plugged.store(true, Relaxed);
            self.changed();
            while let Some(report) = read(&handle, length) {
                self.hear(&report);
            }
            drop(handle);
            self.lost();
            sleep(Duration::from_secs(1));
        }
    }

    fn lost(&self) {
        self.battery.store(-1, Relaxed);
        if self.plugged.swap(false, Relaxed) {
            self.changed();
        }
    }

    fn changed(&self) {
        if let Some(notify) = self.notify.get() {
            notify();
        }
    }

    /// `03 <model> <event> <a> <b>`
    fn hear(&self, report: &[u8]) {
        if report.len() < 5 || report[..2] != [0x03, protocol::MODEL] {
            return;
        }
        let before = (self.awake(), self.battery());
        self.last_seen.store(self.born.elapsed().as_millis() as u64 + 1, Relaxed);
        let (event, a, b) = (report[2], report[3], report[4]);
        if let Some(level) = protocol::battery(report) {
            self.battery.store(level, Relaxed);
        } else if event == 0x50 && a == 0 && b as i32 == self.wanted_ack.load(Relaxed) {
            *self.ack.0.lock().unwrap() = true;
            self.ack.1.notify_all();
        }
        if before != (self.awake(), self.battery()) {
            self.changed();
        }
    }

    /// Sends one setting and waits for the mouse to confirm it. `Ok(false)` if it never did.
    pub fn write(&self, report: &[u8]) -> Result<bool> {
        protocol::allowed(report)?;
        let is_macro = report[0] == 0x09;
        let packets = if is_macro {
            protocol::macro_chunks(report)
        } else {
            vec![report.to_vec()]
        };
        let _one_at_a_time = self.write_lock.lock().unwrap();
        let Some(info) = interface(0x0B) else { return Ok(false) };
        let Some(handle) = open(&info.path, Access::ReadWrite) else {
            return Ok(false);
        };
        self.wanted_ack.store(report[0] as i32, Relaxed);
        let sent = self.send(&handle, info.feature_len, &packets, is_macro);
        self.wanted_ack.store(NO_ACK, Relaxed);
        Ok(sent)
    }

    fn send(&self, handle: &Handle, size: usize, packets: &[Vec<u8>], is_macro: bool) -> bool {
        set_feature(handle, &padded(&protocol::HANDSHAKE, size));
        sleep(Duration::from_millis(300));
        for _ in 0..8 {
            *self.ack.0.lock().unwrap() = false;
            for packet in packets {
                if !set_feature(handle, &padded(packet, size)) {
                    return false;
                }
                if is_macro {
                    sleep(Duration::from_millis(500));
                }
            }
            let confirmed = self
                .ack
                .1
                .wait_timeout_while(self.ack.0.lock().unwrap(), Duration::from_millis(700), |ok| !*ok)
                .unwrap();
            if *confirmed.0 {
                return true;
            }
        }
        false
    }
}

/// The mouse page's backend: device + saved profiles.
pub struct Panel {
    mouse: Arc<Mouse>,
    store: Mutex<store::Store>,
    sending: Mutex<()>,
}

impl Panel {
    pub fn new() -> Self {
        Self {
            mouse: Mouse::start(),
            store: Mutex::new(store::Store::open(data_dir().join("mouse.json"))),
            sending: Mutex::new(()),
        }
    }

    fn snapshot(&self) -> Value {
        let store = self.store.lock().unwrap();
        json!({
            "plugged": self.mouse.plugged(),
            "awake": self.mouse.awake(),
            "battery": self.mouse.battery(),
            "profiles": store.data.profiles.iter().map(|p| &p.name).collect::<Vec<_>>(),
            "active": store.data.active,
            "settings": store.current().settings,
            "applied": store.data.applied_settings,
            "color": store.data.color,
            "original": vendor::original_program().exists(),
        })
    }

    /// Saves to the current profile and sends only what changed.
    fn apply(&self, settings: Value) -> Result<Value> {
        let wanted = store::reports(&settings)?; // validates everything before sending anything
        let _one_at_a_time = self.sending.lock().unwrap();
        let mut changed = {
            let mut store = self.store.lock().unwrap();
            let index = store.data.active;
            store.data.profiles[index].settings = settings.clone();
            wanted
                .iter()
                .filter(|(name, data)| store.data.applied.get(name) != Some(&hex(data)))
                .map(|(name, _)| name.clone())
                .collect::<Vec<_>>()
        };
        // The mouse can reset the polling rate when the DPI table changes.
        if changed.contains(&"dpi".into()) && !changed.contains(&"polling".into()) {
            changed.push("polling".into());
        }
        let mut failed = None;
        for (name, data) in wanted.iter().filter(|(name, _)| changed.contains(name)) {
            let confirmed = self.mouse.write(data)?;
            let mut store = self.store.lock().unwrap();
            if !confirmed {
                store.data.applied.remove(name);
                failed = Some(name.clone());
                break;
            }
            store.data.applied.insert(name.clone(), hex(data));
            drop(store);
            sleep(Duration::from_millis(300));
        }
        let mut store = self.store.lock().unwrap();
        if failed.is_none() {
            store.data.applied_settings = Some(settings);
        }
        store.save()?;
        Ok(json!({ "ok": failed.is_none(), "failed": failed }))
    }

    fn save(&self, settings: Value) -> Result<Value> {
        let _one_at_a_time = self.sending.lock().unwrap();
        self.store.lock().unwrap().keep(settings)?;
        Ok(json!({}))
    }

    fn profile(&self, body: &Value) -> Result<Value> {
        let _quiet = self.sending.lock().unwrap();
        let op = protocol::text(body, "op")?;
        let index = body.get("index").and_then(Value::as_u64).map(|i| i as usize);
        let name = body.get("name").and_then(Value::as_str);
        self.store
            .lock()
            .unwrap()
            .profile_action(op, index, name, body.get("settings").filter(|s| !s.is_null()).cloned())?;
        Ok(self.snapshot())
    }
}

impl Default for Panel {
    fn default() -> Self {
        Self::new()
    }
}

impl Module for Panel {
    fn on_change(&self, notify: Notify) {
        let _ = self.mouse.notify.set(notify);
    }

    fn handle(&self, method: &str, path: &str, body: &[u8]) -> Reply {
        if method == "GET" && path == "api/state" {
            return Reply::ok(self.snapshot());
        }
        if method != "POST" || body.len() > 500_000 {
            return Reply::not_found();
        }
        let Ok(body) = serde_json::from_slice::<Value>(if body.is_empty() { b"{}" } else { body }) else {
            return Reply::error(400, "json inválido");
        };
        match path {
            "api/apply" => Reply::from(protocol::field(&body, "settings").and_then(|s| self.apply(s.clone()))),
            "api/save" => Reply::from(protocol::field(&body, "settings").and_then(|s| self.save(s.clone()))),
            "api/profile" => Reply::from(self.profile(&body)),
            "api/color" => match body.get("color").and_then(Value::as_str) {
                Some(color @ ("white" | "black")) => {
                    let mut store = self.store.lock().unwrap();
                    store.data.color = color.into();
                    Reply::from(store.save().map(|_| json!({})))
                }
                _ => Reply::not_found(),
            },
            "api/import" => Reply::ok(json!({ "settings": vendor::read_settings() })),
            "api/defaults" => Reply::ok(json!({ "settings": store::defaults() })),
            "api/original" if vendor::original_program().exists() => {
                // Explorer asks for elevation if the program needs it.
                let _ = std::process::Command::new("explorer.exe").arg(vendor::original_program()).spawn();
                Reply::ok(json!({}))
            }
            _ => Reply::not_found(),
        }
    }
}
