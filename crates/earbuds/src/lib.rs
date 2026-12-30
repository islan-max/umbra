//! Kaidi KNC-4226 earbuds. They offer no settings: everything here comes from Windows, and nothing is sent to them.
mod watch;

use serde::Serialize;
use serde_json::json;
use umbra_core::{Module, Notify, Reply};

use watch::Watch;

/// How they introduce themselves over Bluetooth. Windows names each of their services after it.
const NAME: &str = "KNC4226";

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct State {
    pub connected: bool,
    /// In percent. They tell it to Windows in tens.
    pub battery: Option<u8>,
}

pub struct Panel {
    watch: Watch,
}

impl Panel {
    pub fn new() -> Self {
        Self { watch: Watch::new(NAME) }
    }

    pub fn state(&self) -> State {
        self.watch.state()
    }
}

impl Default for Panel {
    fn default() -> Self {
        Self::new()
    }
}

impl Module for Panel {
    fn handle(&self, method: &str, path: &str, _: &[u8]) -> Reply {
        match (method, path) {
            ("GET", "api/state") => Reply::ok(json!(self.state())),
            _ => Reply::not_found(),
        }
    }

    fn on_change(&self, notify: Notify) {
        self.watch.on_change(notify);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_is_nothing_to_change() {
        let panel = Panel::new();
        assert_eq!(panel.handle("POST", "api/state", b"{}").status, 404);
        let reply = panel.handle("GET", "api/state", &[]);
        assert!(reply.status == 200 && reply.body["connected"].is_boolean());
    }
}
