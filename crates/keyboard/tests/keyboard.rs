use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use umbra_core::{Module, hex};
use umbra_keyboard::codec::*;
use umbra_keyboard::controller::Controller;
use umbra_keyboard::device::*;
use umbra_keyboard::{Data, Error, Panel, Result};

fn info() -> Info {
    serde_json::from_value(json!({
        "key_slots": 75, "macro_bytes": 1024, "travel_bytes": 750, "advanced_bytes": 1024,
        "light_max": 4, "speed_max": 4, "step_mm": 0.1, "travel_max": 35, "press_max": 33, "press_min": 5,
        "rapid_max": 31, "rapid_min": 1, "deadzone_max": 10, "default_press": 20, "default_release": 20,
        "default_rapid_on": 0, "default_rapid_press": 1, "default_rapid_release": 1, "default_deadzone": 0,
    }))
    .unwrap()
}

// One key as read from the real keyboard: 0.5 mm, rapid trigger on at 0.1 mm.
const KEY_TRAVEL: [u8; 10] = [0x05, 0x00, 0x14, 0x00, 0x01, 0x40, 0x01, 0x00, 0x00, 0x00];

fn default_keys() -> Vec<u8> {
    (0..75).flat_map(|i| [0x10, 0, 4 + i % 26]).collect()
}

fn key(id: &str) -> Action {
    Action::Key { id: id.into() }
}

fn item_strings(items: &[Item]) -> Vec<String> {
    let mut all: Vec<String> = items.iter().map(|i| serde_json::to_string(i).unwrap()).collect();
    all.sort();
    all
}

// ---- packets

#[test]
fn packet_layout_and_checksum() {
    let p = build_packet(SET_KEYS, 0x0138, &[1, 2], None).unwrap();
    assert_eq!(p.len(), 63);
    assert_eq!(p[..4], [0x18, 0x38, 0x01, 2]);
    assert_eq!(p[7..9], [1, 2]);
    let zeroed: u32 = p
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != 4 && *i != 5)
        .map(|(_, &b)| b as u32)
        .sum();
    assert_eq!(p[4] as u32 | (p[5] as u32) << 8, zeroed);
}

#[test]
fn firmware_commands_are_refused() {
    for command in [0x20, 0xB1, 0xB4, 0xB5, 0xB6, 0xB7] {
        assert!(matches!(build_packet(command, 0, &[], None), Err(Error::Device(_))), "{command:#x}");
    }
}

// ---- keys

#[test]
fn every_catalog_key_round_trips() {
    for entry in &catalog().entries {
        let raw = key_bytes(&key(&entry.id)).unwrap();
        assert_eq!(key_bytes(&key_action(raw)).unwrap(), raw, "{}", entry.id);
    }
}

#[test]
fn known_bytes_from_the_keyboard() {
    assert_eq!(key_action([0x10, 0, 0x29]), key("Escape"));
    assert_eq!(key_action([0x10, 0x02, 0]), key("ShiftLeft"));
    assert_eq!(key_action([0x60, 1, 0]), key("WakeUp"));
    // What the keyboard writes by itself in its Mac mode.
    assert_eq!(key_action([0x70, 0x04, 0]), key("AltLeft"));
    assert_eq!(key_action([0x70, 0x08, 0]), key("MetaLeft"));
    assert_eq!(key_action([0x70, 0xE6, 0]), key("AltRight"));
    assert_eq!(key_action([0x60, 0xFF, 0]), key("WakeUp"));
}

#[test]
fn combo_and_macro() {
    let combo = Action::Combo {
        mods: vec!["ControlLeft".into(), "ShiftLeft".into()],
        id: "KeyS".into(),
    };
    assert_eq!(key_bytes(&combo).unwrap(), [0x70, 0x03, 0x16]);
    assert_eq!(key_action([0x70, 0x03, 0x16]), combo);
    for action in [
        Action::Macro {
            index: 1,
            mode: "hold".into(),
            count: None,
        },
        Action::Macro {
            index: 0,
            mode: "count".into(),
            count: Some(5),
        },
    ] {
        assert_eq!(key_action(key_bytes(&action).unwrap()), action);
    }
}

// ---- actuation

#[test]
fn travel_decode() {
    let k = &decode_travel(&KEY_TRAVEL, &info())[0];
    assert_eq!(
        (&k["press"], &k["rapid"], &k["rapid_press"]),
        (&json!(0.5), &json!(true), &json!(0.1))
    );
}

#[test]
fn travel_edit_touches_only_the_chosen_key() {
    let area = edit_travel(&KEY_TRAVEL.repeat(3), &info(), &[1], &json!({"press": 1.5, "rapid": false})).unwrap();
    assert_eq!(area[..10], KEY_TRAVEL);
    assert_eq!(area[20..], KEY_TRAVEL);
    let k = &decode_travel(&area, &info())[1];
    assert_eq!(
        (&k["press"], &k["rapid"], &k["rapid_press"]),
        (&json!(1.5), &json!(false), &json!(0.1))
    );
}

#[test]
fn travel_limits() {
    let area = edit_travel(&KEY_TRAVEL, &info(), &[0], &json!({"press": 9, "rapid_press": 0})).unwrap();
    let k = &decode_travel(&area, &info())[0];
    assert_eq!((&k["press"], &k["rapid_press"]), (&json!(3.3), &json!(0.1)));
    let area = edit_travel(&area, &info(), &[0], &json!({"deadzone": 1.0})).unwrap();
    assert_eq!(decode_travel(&area, &info())[0]["press"], json!(2.5));
}

// ---- lights

#[test]
fn settings_read_and_change() {
    let mut raw = vec![0x00, 0x10, 0x04, 0x04, 0x01, 0x00, 0x00, 0xff, 0x00, 0x03, 0x00, 0x00, 0x00];
    raw.resize(64, 0);
    let s = decode_settings(&raw, &info());
    assert_eq!(
        (&s["mode"], &s["brightness"], &s["speed"], &s["color"], &s["nkro"], &s["winlock"]),
        (&json!(16), &json!(4), &json!(0), &json!("#00ff00"), &json!(true), &json!(false))
    );
    let new = edit_settings(&raw, &info(), &json!({"mode": 10, "color": "#112233", "speed": 3, "winlock": true})).unwrap();
    let s = decode_settings(&new, &info());
    assert_eq!(
        (&s["mode"], &s["color"], &s["speed"], &s["winlock"]),
        (&json!(10), &json!("#112233"), &json!(3), &json!(true))
    );
    assert_eq!(new[14..], raw[14..]);
}

// ---- advanced keys

fn items() -> Vec<Item> {
    serde_json::from_value(json!([
        {"type": "mt", "key": 30, "ms": 200, "hold": "ControlLeft", "tap": "Escape"},
        {"type": "tgl", "key": 31, "ms": 150, "id": "KeyW"},
        {"type": "socd", "keys": [32, 33], "ids": ["KeyA", "KeyD"], "priority": "neutral"},
        {"type": "rs", "keys": [34, 35], "ids": ["KeyW", "KeyS"]},
        {"type": "dks", "key": 36, "shallow": 1.0, "deep": 3.0, "slots": [{"id": "KeyQ", "spans": [[0, 0], [2, 3]]}, {"id": "KeyE", "spans": [[1, 2]]}]},
    ]))
    .unwrap()
}

#[test]
fn advanced_round_trip() {
    let (storage, keymap) = encode_advanced(&items(), &default_keys(), &default_keys(), &info()).unwrap();
    assert_eq!(storage.len(), 1024);
    assert_eq!(item_strings(&decode_advanced(&storage, &keymap, &info())), item_strings(&items()));
}

#[test]
fn record_bytes_match_the_official_software() {
    let (storage, keymap) = encode_advanced(&items()[..1], &default_keys(), &default_keys(), &info()).unwrap();
    assert_eq!(storage[..8], [0x81, 6, 200, 0, 2, 0x01, 1, 0x29]);
    assert_eq!(keymap[90..93], [0x81, 0, 0]);
}

#[test]
fn removing_restores_the_key() {
    let (_, keymap) = encode_advanced(&items(), &default_keys(), &default_keys(), &info()).unwrap();
    let (storage, keymap) = encode_advanced(&[], &keymap, &default_keys(), &info()).unwrap();
    assert_eq!(keymap, default_keys());
    assert_eq!(storage, vec![0; 1024]);
}

#[test]
fn one_key_cannot_have_two_functions() {
    let twice = [items()[0].clone(), items()[0].clone()];
    assert!(encode_advanced(&twice, &default_keys(), &default_keys(), &info()).is_err());
}

#[test]
fn incomplete_key_is_an_error_not_a_silent_save() {
    let half: Vec<Item> = serde_json::from_value(json!([{"type": "mt", "key": 1, "ms": 200, "hold": "KeyA"}])).unwrap();
    assert!(encode_advanced(&half, &default_keys(), &default_keys(), &info()).is_err());
}

// ---- macros

#[test]
fn macros_round_trip_and_header() {
    let ev = |id: &str, down, delay| MacroEvent {
        id: id.into(),
        down,
        delay,
    };
    let macros = vec![
        Macro {
            events: vec![
                ev("ShiftLeft", true, 10),
                ev("KeyA", true, 300),
                ev("KeyA", false, 1),
                ev("ShiftLeft", false, 1),
            ],
        },
        Macro { events: vec![] },
    ];
    let area = encode_macros(&macros, 1024).unwrap();
    assert_eq!(area[..6], [0xAA, 0x55, 0, 4, 2, 0]);
    assert_eq!(area[8..10], [12, 0]);
    assert_eq!(area[16..20], [10, 0, 0x02, 0x82]);
    assert_eq!(decode_macros(&area), macros);
}

#[test]
fn blank_memory_has_no_macros() {
    assert!(decode_macros(&[0; 1024]).is_empty());
}

#[test]
fn live_value_arrives_in_two_halves() {
    let mut d = TravelDecoder::default();
    d.feed(&[16, 0x40 | 20]);
    assert!(d.values.is_empty());
    d.feed(&[16, 0x40]);
    assert_eq!(d.values.get(&16), Some(&20));
}

// ---- the controller, against a keyboard that lives in memory

struct Fake {
    memory: Mutex<HashMap<u8, Vec<u8>>>,
    ignore_writes: AtomicBool,
}

impl Link for Fake {
    fn connected(&self) -> bool {
        true
    }
    fn open(&self, _: Arc<Mutex<TravelDecoder>>) -> Result<()> {
        Ok(())
    }
    fn info(&self) -> Option<Info> {
        Some(info())
    }
    fn read(&self, command: u8, size: usize) -> Result<Vec<u8>> {
        Ok(self.memory.lock().unwrap()[&command][..size].to_vec())
    }
    fn write(&self, command: u8, data: &[u8]) -> Result<()> {
        if !self.ignore_writes.load(SeqCst) {
            self.memory.lock().unwrap().insert(command - 1, data.to_vec()); // every SET is GET + 1
        }
        Ok(())
    }
    fn command(&self, _: u8, _: &[u8]) -> Result<()> {
        Ok(())
    }
}

fn setup() -> (Arc<Fake>, Controller) {
    let memory = HashMap::from([
        (GET_SETTINGS, vec![0; 64]),
        (GET_KEYS, default_keys()),
        (GET_FN, vec![0; 225]),
        (GET_COLORS, vec![0; 225]),
        (GET_TRAVEL, KEY_TRAVEL.repeat(75)),
        (GET_ADVANCED, vec![0; 1024]),
        (GET_MACROS, vec![0; 1024]),
    ]);
    let fake = Arc::new(Fake {
        memory: Mutex::new(memory),
        ignore_writes: AtomicBool::new(false),
    });
    let mut data = Data::new();
    for (name, get) in [
        ("settings", GET_SETTINGS),
        ("keys", GET_KEYS),
        ("fn_keys", GET_FN),
        ("colors", GET_COLORS),
        ("travel", GET_TRAVEL),
        ("advanced", GET_ADVANCED),
        ("macros", GET_MACROS),
    ] {
        data.insert(name, fake.memory.lock().unwrap()[&get].clone());
    }
    data.insert("default_keys", default_keys());
    data.insert("fn_default", vec![0; 225]);
    let controller = Controller::with_data(fake.clone(), "unused".into(), info(), data);
    (fake, controller)
}

fn memory(fake: &Fake, get: u8) -> Vec<u8> {
    fake.memory.lock().unwrap()[&get].clone()
}

#[test]
fn remap_and_restore() {
    let (fake, c) = setup();
    c.set_key("base", 5, Some(key("Escape"))).unwrap();
    assert_eq!(memory(&fake, GET_KEYS)[15..18], [0x10, 0, 0x29]);
    c.set_key("base", 5, None).unwrap();
    assert_eq!(memory(&fake, GET_KEYS), default_keys());
}

#[test]
fn remapping_an_advanced_key_removes_the_whole_pair() {
    let (fake, c) = setup();
    let pair: Vec<Item> =
        serde_json::from_value(json!([{"type": "socd", "keys": [32, 33], "ids": ["KeyA", "KeyD"], "priority": "last"}])).unwrap();
    c.set_advanced(&pair).unwrap();
    c.set_key("base", 32, Some(key("KeyZ"))).unwrap();
    assert_eq!(memory(&fake, GET_ADVANCED), vec![0; 1024]);
    assert_eq!(memory(&fake, GET_KEYS)[99..102], default_keys()[99..102]);
}

#[test]
fn deleting_a_macro_frees_the_keys_that_used_it() {
    let (fake, c) = setup();
    c.set_macros(&[Macro {
        events: vec![MacroEvent {
            id: "KeyA".into(),
            down: true,
            delay: 5,
        }],
    }])
    .unwrap();
    c.set_key(
        "base",
        3,
        Some(Action::Macro {
            index: 0,
            mode: "once".into(),
            count: None,
        }),
    )
    .unwrap();
    c.set_macros(&[]).unwrap();
    assert_eq!(memory(&fake, GET_KEYS), default_keys());
}

#[test]
fn a_change_the_keyboard_ignores_is_reported() {
    let (fake, c) = setup();
    fake.ignore_writes.store(true, SeqCst);
    assert!(matches!(c.set_colors(&[0], "#ff0000"), Err(Error::Device(_))));
}

// ---- the same bytes the Python version produced

fn golden() -> Value {
    serde_json::from_str(include_str!("../../../tests/golden/keyboard.json")).unwrap()
}

fn from<T: serde::de::DeserializeOwned>(v: &Value) -> T {
    serde_json::from_value(v.clone()).unwrap()
}

#[test]
fn catalog_and_actions_match_python() {
    let g = golden();
    let ours: Vec<Value> = catalog().entries.iter().map(|e| json!([e.id, e.label, e.group, e.raw])).collect();
    assert_eq!(g["catalog"], json!(ours));
    for pair in g["actions"].as_array().unwrap() {
        assert_eq!(hex(&key_bytes(&from(&pair[0])).unwrap()), pair[1]);
    }
    for (raw, action) in g["raw_actions"].as_object().unwrap() {
        let b = umbra_core::unhex(raw).unwrap();
        assert_eq!(serde_json::to_value(key_action([b[0], b[1], b[2]])).unwrap(), *action, "{raw}");
    }
}

#[test]
fn travel_settings_and_info_match_python() {
    let g = golden();
    let info: Info = from(&g["info"]);
    let raw = KEY_TRAVEL.repeat(75);
    assert_eq!(g["travel_decode"], json!(decode_travel(&raw, &info)[..2]));
    let edits = [
        (
            vec![1, 2],
            json!({"press": 1.5, "release": 0.7, "rapid": true, "rapid_press": 0.25, "rapid_release": 3.3, "deadzone": 0.4}),
        ),
        (vec![0], json!({"press": 9, "rapid_press": 0})),
        (vec![5], json!({"deadzone": 1.0})),
        (vec![74], json!({"rapid": false})),
        (vec![3], json!({"press": 3.3, "deadzone": 1.0})),
    ];
    for (n, (indexes, changes)) in edits.iter().enumerate() {
        assert_eq!(
            g["travel_edit"][n],
            hex(&edit_travel(&raw, &info, indexes, changes).unwrap()),
            "edit {n}"
        );
    }
    assert_eq!(g["travel_default"], hex(&default_travel(&info, 750)));
    let mut settings = vec![0x00, 0x10, 0x04, 0x04, 0x01, 0x00, 0x00, 0xff, 0x00, 0x03, 0x00, 0x00, 0x00];
    settings.resize(64, 0);
    assert_eq!(g["settings_decode"], decode_settings(&settings, &info));
    let changes = json!({"mode": 17, "brightness": 2, "color": "#aabbcc", "speed": 1, "direction": 1, "multicolor": true, "gradient": 3, "winlock": true, "nkro": false});
    assert_eq!(g["settings_edit"], hex(&edit_settings(&settings, &info, &changes).unwrap()));
    let parsed = parse_info(&umbra_core::unhex(g["info_raw"].as_str().unwrap()).unwrap()).unwrap();
    assert_eq!(g["info_parsed"], serde_json::to_value(parsed).unwrap());
}

#[test]
fn advanced_macros_and_packets_match_python() {
    let g = golden();
    let info: Info = from(&g["info"]);
    let default = umbra_core::unhex(g["default_keys"].as_str().unwrap()).unwrap();
    let items: Vec<Item> = from(&g["advanced_items"]);
    let (storage, keymap) = encode_advanced(&items, &default, &default, &info).unwrap();
    assert_eq!(g["advanced_storage"], hex(&storage));
    assert_eq!(g["advanced_keymap"], hex(&keymap));
    assert_eq!(
        g["advanced_decoded"],
        serde_json::to_value(decode_advanced(&storage, &keymap, &info)).unwrap()
    );
    let macros: Vec<Macro> = from(&g["macros_in"]);
    let area = encode_macros(&macros, 1024).unwrap();
    assert_eq!(g["macros_area"], hex(&area));
    assert_eq!(g["macros_decoded"], serde_json::to_value(decode_macros(&area)).unwrap());
    for p in g["packets"].as_array().unwrap() {
        let data = umbra_core::unhex(p[2].as_str().unwrap()).unwrap();
        assert_eq!(
            p[3],
            hex(&build_packet(p[0].as_u64().unwrap() as u8, p[1].as_u64().unwrap() as usize, &data, None).unwrap())
        );
    }
    assert_eq!(g["packet_len"], hex(&build_packet(0x12, 0, &[], Some(56)).unwrap()));
    let mut d = TravelDecoder::default();
    for chunk in [&[16u8, 0x40 | 20][..], &[16, 0x40], &[3, 0x80 | 5, 7, 3, 0x80 | 1], &[5, 36]] {
        d.feed(chunk);
    }
    let values: serde_json::Map<String, Value> = d.values.iter().map(|(k, v)| (k.to_string(), json!(v))).collect();
    assert_eq!(g["travel_live"], json!([values, d.calibrated]));
}

#[test]
fn a_macro_goes_with_its_name_and_its_keys() {
    let folder = std::env::temp_dir().join(format!("umbra-keyboard-macro-{}", std::process::id()));
    let notes = folder.join("keyboard.json");
    let (fake, controller) = setup();
    let panel = Panel::with(controller, notes.clone());
    assert_eq!(panel.handle("POST", "api/color", br#"{"color":"grey"}"#).status, 200);
    let send = |panel: &Panel, body: Value| panel.handle("POST", "api/macro", body.to_string().as_bytes());
    let events = json!([{ "id": "KeyA", "down": true, "delay": 40 }, { "id": "KeyA", "down": false, "delay": 10 }]);
    let note = json!({ "name": "Andar", "mode": "toggle" });

    // The second one, before there is a first.
    let state = send(&panel, json!({ "index": 1, "events": events, "note": note, "keys": [30, 31] })).body;
    let plays = json!({ "kind": "macro", "index": 1, "mode": "toggle" });
    assert_eq!((&state["keys"][30], &state["keys"][31]), (&plays, &plays));
    assert_eq!((&state["macros"][1]["events"], &state["notes"][1]), (&events, &note));

    // Other keys and another way to repeat: the key that left goes back to what it was.
    let note = json!({ "name": "Andar", "mode": "count", "count": 3 });
    let state = send(&panel, json!({ "index": 1, "events": events, "note": note, "keys": [31] })).body;
    assert_eq!(state["keys"][30], state["defaultKeys"][30]);
    assert_eq!(
        state["keys"][31],
        json!({ "kind": "macro", "index": 1, "mode": "count", "count": 3 })
    );

    // Nothing is written when part of it is wrong.
    let before = fake.memory.lock().unwrap().clone();
    for (index, mode, key) in [(1, "count", 200), (64, "once", 30), (1, "sometimes", 30)] {
        let note = json!({ "name": "", "mode": mode });
        assert_eq!(
            send(&panel, json!({ "index": index, "events": events, "note": note, "keys": [key] })).status,
            400
        );
    }
    assert_eq!(*fake.memory.lock().unwrap(), before);

    // The name is still there the next time, with the color.
    let (_, controller) = setup();
    let again = Panel::with(controller, notes);
    assert_eq!(again.handle("GET", "api/state", b"").body["notes"][1]["name"], "Andar");
    assert_eq!(again.color(), "grey");

    let empty = json!({ "index": 1, "events": [], "note": { "name": "", "mode": "once" }, "keys": [] });
    let state = send(&panel, empty).body;
    assert_eq!((&state["keys"][31], &state["macros"]), (&state["defaultKeys"][31], &json!([])));
    assert_eq!(state["notes"][1]["name"], "");
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn the_color_is_saved_and_never_sent_to_the_keyboard() {
    let folder = std::env::temp_dir().join(format!("umbra-keyboard-{}", std::process::id()));
    let notes = folder.join("keyboard.json");
    let (fake, controller) = setup();
    let before = fake.memory.lock().unwrap().clone();
    let panel = Panel::with(controller, notes.clone());
    assert_eq!(panel.color(), "black");
    assert_eq!(panel.handle("POST", "api/color", br#"{"color":"white"}"#).status, 200);
    assert_eq!(panel.handle("POST", "api/color", br#"{"color":"pink"}"#).status, 400);
    assert_eq!(panel.color(), "white");
    assert_eq!(*fake.memory.lock().unwrap(), before);
    assert_eq!(Panel::with(setup().1, notes).color(), "white");
    std::fs::remove_dir_all(folder).unwrap();
}
