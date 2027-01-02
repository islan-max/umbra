//! What the keyboard says, from a thread of its own.
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, sync_channel};
use std::thread::{sleep, spawn};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use umbra_core::Module;
use umbra_keyboard::codec::{Action, Info, Item, Macro};
use umbra_keyboard::{Note, Panel, device};

use crate::Event;
use crate::devices::Order;

pub const STATE: &str = "api/state";
pub const LIVE: &str = "api/live";
pub const COLOR: &str = "api/color";

/// Everything the keyboard keeps. The lists have one entry for each key, by its position.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Known {
    pub info: Info,
    pub keys: Vec<Action>,
    pub default_keys: Vec<Action>,
    pub fn_keys: Vec<Action>,
    pub fn_default: Vec<Action>,
    pub fn_supported: bool,
    pub travel: Vec<Travel>,
    pub settings: Settings,
    pub colors: Vec<String>,
    pub advanced: Vec<Item>,
    pub macros: Vec<Macro>,
    /// What the computer knows about each macro.
    #[serde(default)]
    pub notes: Vec<Note>,
    pub backups: Vec<String>,
}

/// How a key answers to the finger, in millimeters.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct Travel {
    pub press: f64,
    pub release: f64,
    pub rapid: bool,
    pub rapid_press: f64,
    pub rapid_release: f64,
    pub deadzone: f64,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Settings {
    pub mode: u8,
    pub brightness: i64,
    pub speed: i64,
    pub direction: u8,
    pub multicolor: bool,
    pub color: String,
    pub gradient: u8,
    pub winlock: bool,
    pub nkro: bool,
}

/// How deep each key is, in millimeters, and the ones that were calibrated.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Live {
    pub values: BTreeMap<usize, f64>,
    pub calibrated: BTreeSet<usize>,
}

pub struct Answer {
    /// `None` when there is nothing new to know.
    pub result: Result<Option<Arc<Known>>, String>,
    /// The one in `umbra_keyboard::COLORS` the person chose.
    pub color: &'static str,
}

/// Several messages of the keyboard become one picture.
const GATHER: Duration = Duration::from_millis(8);
/// Windows announces the keyboard before it is ready to talk, and the module waits between two tries.
const READY: Duration = Duration::from_millis(1600);
const TRIES: usize = 3;

fn start(tell: impl Fn(Event) + Send + 'static) -> Arc<Panel> {
    let panel = Arc::new(Panel::new());
    // Room for one: while it is not read, the keyboard has nothing to add.
    let (ring, rung) = sync_channel(1);
    panel.on_change(Box::new(move || {
        let _ = ring.try_send(());
    }));
    let live = panel.clone();
    spawn(move || {
        for () in rung {
            sleep(GATHER);
            if let Ok(live) = serde_json::from_value(live.handle("GET", LIVE, &[]).body) {
                tell(Event::Depth(Box::new(live)));
            }
        }
    });
    panel
}

fn read(state: Value) -> Result<Option<Arc<Known>>, String> {
    match state["connected"].as_bool() {
        Some(true) => {
            let mut known: Known = serde_json::from_value(state).map_err(|e| e.to_string())?;
            // The newest first; the names end with the day and the time.
            let time = |name: &String| name.get(name.len().saturating_sub(20)..).unwrap_or("").to_owned();
            known.backups.sort_by_key(|name| std::cmp::Reverse(time(name)));
            Ok(Some(Arc::new(known)))
        }
        Some(false) => Err(state["error"].as_str().unwrap_or("erro").into()),
        None => Ok(None),
    }
}

fn ask(panel: &Panel, order: &Order) -> Result<Option<Arc<Known>>, String> {
    if order.path == STATE {
        for _ in 1..TRIES {
            let state = read(panel.handle("GET", STATE, &[]).body);
            if state.is_ok() || !device::plugged() {
                return state;
            }
            sleep(READY);
        }
        return read(panel.handle("GET", STATE, &[]).body);
    }
    if order.path == COLOR && order.body.is_null() {
        return Ok(None); // it goes in every answer
    }
    let reply = panel.handle("POST", order.path, order.body.to_string().as_bytes());
    match reply.status {
        200 => read(reply.body),
        _ => Err(reply.body["error"].as_str().unwrap_or("erro").into()),
    }
}

/// The keyboard is only opened when the first order comes. They are done one at a time.
pub fn serve(orders: Receiver<Order>, tell: impl Fn(Event) + Clone + Send + 'static) {
    let mut panel = None;
    for order in orders {
        let panel = panel.get_or_insert_with(|| start(tell.clone()));
        let result = ask(panel, &order);
        let color = panel.color();
        tell(Event::Keyboard(Box::new(Answer { result, color })));
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::Mutex;
    use umbra_core::unhex;
    use umbra_keyboard::codec::{TravelDecoder, default_travel, encode_advanced, encode_macros};
    use umbra_keyboard::controller::Controller;
    use umbra_keyboard::{Data, Result as Told};

    struct Fake;

    impl device::Link for Fake {
        fn connected(&self) -> bool {
            true
        }
        fn open(&self, _: Arc<Mutex<TravelDecoder>>) -> Told<()> {
            Ok(())
        }
        fn info(&self) -> Option<Info> {
            None
        }
        fn read(&self, _: u8, size: usize) -> Told<Vec<u8>> {
            Ok(vec![0; size])
        }
        fn write(&self, _: u8, _: &[u8]) -> Told<()> {
            Ok(())
        }
        fn command(&self, _: u8, _: &[u8]) -> Told<()> {
            Ok(())
        }
    }

    /// A keyboard as it comes, in the words of the module, with these advanced keys and macros.
    pub fn sample(advanced: &[Item], macros: &[Macro]) -> Answer {
        let golden = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/golden/keyboard.json"));
        let golden: Value = serde_json::from_str(golden).unwrap();
        let info = Info {
            key_slots: 75,
            macro_bytes: 1024,
            advanced_bytes: 1024,
            light_max: 4,
            speed_max: 4,
            step_mm: 0.1,
            travel_max: 35,
            press_min: 5,
            press_max: 33,
            rapid_min: 1,
            rapid_max: 31,
            deadzone_max: 10,
            default_press: 20,
            default_release: 20,
            default_rapid_press: 1,
            default_rapid_release: 1,
            ..Default::default()
        };
        let factory = unhex(golden["default_keys"].as_str().unwrap()).unwrap();
        let (storage, keys) = encode_advanced(advanced, &factory, &factory, &info).unwrap();
        let data = Data::from([
            ("settings", vec![0; 64]),
            ("default_keys", factory),
            ("keys", keys),
            ("fn_default", vec![0; 225]),
            ("fn_keys", vec![0; 225]),
            ("colors", vec![0; 225]),
            ("travel", default_travel(&info, 750)),
            ("advanced", storage),
            ("macros", encode_macros(macros, 1024).unwrap()),
        ]);
        let controller = Controller::with_data(Arc::new(Fake), std::path::PathBuf::new(), info, data);
        let result = read(controller.state().unwrap());
        Answer { result, color: "black" }
    }

    #[test]
    fn the_screen_understands_what_the_module_says() {
        let item = Item::Tgl {
            key: 31,
            ms: 200,
            id: Some("KeyA".into()),
        };
        let known = sample(std::slice::from_ref(&item), &[]).result.unwrap().unwrap();
        assert_eq!((known.keys.len(), known.travel.len(), known.colors.len()), (75, 75, 75));
        assert_eq!(known.advanced, [item]);
        assert_eq!(known.travel[17].press, 2.0);
        assert!(known.keys[17] == known.default_keys[17] && !known.fn_supported);
    }

    #[test]
    fn depths_and_missing_keyboards_are_understood() {
        let live: Live = serde_json::from_value(json!({ "values": { "17": 1.2 }, "calibrated": [31] })).unwrap();
        assert_eq!((live.values[&17], live.calibrated.contains(&31)), (1.2, true));
        assert_eq!(read(json!({ "connected": false, "error": "sem cabo" })), Err("sem cabo".into()));
        assert_eq!(read(json!({})), Ok(None));
    }
}
