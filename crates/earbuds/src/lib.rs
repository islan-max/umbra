//! Kaidi KNC-4226 earbuds. They offer no settings: everything here comes from Windows, and nothing is sent to them.
mod radio;

use std::sync::Mutex;

use serde::Serialize;
use serde_json::json;
use umbra_core::{Module, Notify, Reply};

use radio::Watch;

/// How they introduce themselves over Bluetooth.
const NAME: &str = "KNC4226";

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct State {
    /// This computer already met them.
    pub paired: bool,
    pub connected: bool,
}

/// Several can have the same name, such as an old pairing: the connected one counts.
fn state(known: impl Iterator<Item = (String, bool)>) -> State {
    known
        .filter(|(name, _)| name == NAME)
        .fold(State::default(), |state, (_, connected)| State {
            paired: true,
            connected: state.connected || connected,
        })
}

#[derive(Default)]
pub struct Panel {
    watch: Mutex<Option<Watch>>,
}

impl Panel {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn state(&self) -> State {
        if let Some(watch) = &mut *self.watch.lock().unwrap() {
            watch.listen();
        }
        state(radio::known().into_iter())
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
        *self.watch.lock().unwrap() = Some(Watch::new(notify));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known(list: &[(&str, bool)]) -> State {
        state(list.iter().map(|(name, connected)| (name.to_string(), *connected)))
    }

    #[test]
    fn only_these_earbuds_count() {
        let (paired, connected) = (true, true);
        assert_eq!(known(&[]), State::default());
        assert_eq!(known(&[("HAVIT LIFE NC02H", true)]), State::default());
        let away = known(&[("HAVIT LIFE NC02H", true), (NAME, false)]);
        assert_eq!(away, State { paired, connected: false });
        assert_eq!(known(&[(NAME, true), (NAME, false)]), State { paired, connected });
    }

    #[test]
    fn there_is_nothing_to_change() {
        let panel = Panel::new();
        assert_eq!(panel.handle("POST", "api/state", b"{}").status, 404);
        let reply = panel.handle("GET", "api/state", &[]);
        assert!(reply.status == 200 && reply.body["connected"].is_boolean());
    }
}
