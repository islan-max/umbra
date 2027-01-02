use serde_json::{Value, json};
use umbra_core::hex;
use umbra_mouse::protocol::*;
use umbra_mouse::store::{Store, defaults, reports};

fn checksum_ok(report: &[u8], start: usize, end: usize) -> bool {
    ((report[end] as u32) << 8 | report[end + 1] as u32) == report[start..end].iter().map(|&b| b as u32).sum::<u32>() & 0xFFFF
}

fn buttons(default: &[&str]) -> Vec<Value> {
    default.iter().map(|a| json!({ "action": a })).collect()
}

fn macro_events_sample() -> Vec<Value> {
    vec![
        json!({"key": 4, "down": true, "delay": 10}),
        json!({"key": 4, "down": false, "delay": 250}),
        json!({"key": 0xE1, "down": true, "delay": 127}),
        json!({"key": 5, "down": true, "delay": 128}),
        json!({"key": 5, "down": false, "delay": 25000}),
        json!({"key": 6, "down": false, "delay": 99999}),
    ]
}

#[test]
fn polling_1000hz_matches_published_example() {
    assert_eq!(polling_report(1000).unwrap(), [0x06, 0x09, 0x01, 0x01, 0xFE, 0, 0, 0, 0]);
}

#[test]
fn power_report_matches_published_example() {
    let got = power_report(0.5, 10, 8, [0, 255, 0]).unwrap();
    assert_eq!(
        got,
        [
            0x05, 0x0F, 0x01, 0x00, 0x03, 0xA8, 0x00, 0xFF, 0x00, 0x01, 0x04, 0x01, 0xAF, 0x00, 0x00
        ]
    );
}

#[test]
fn dpi_codes_match_published_factory_values() {
    let got: Vec<u8> = [800, 1600, 2400, 3200, 5000, 22000].map(|d| encode_dpi(d).0).to_vec();
    assert_eq!(got, [0x12, 0x25, 0x38, 0x4B, 0x75, 0x81]);
    assert_eq!(encode_dpi(22000), (0x81, 1, true, false));
    assert_eq!(encode_dpi(25000), (0xC7, 0, false, true));
}

#[test]
fn every_dpi_step_encodes() {
    for dpi in (DPI_MIN..=DPI_MAX).step_by(50) {
        encode_dpi(dpi);
    }
}

#[test]
fn dpi_report_layout() {
    let all = reports(&defaults()).unwrap();
    let report = &all[0].1;
    assert_eq!(report.len(), 56);
    assert_eq!(report[..6], [0x04, 0x38, 0x01, 0, 1, 0x3F]);
    assert_eq!(report[24], 2);
    assert_eq!(report[25..28], [255, 0, 0]);
    assert!(checksum_ok(report, 3, 50));
}

#[test]
fn disabled_active_stage_is_rejected() {
    let mut s = defaults();
    s["dpi"]["active"] = json!(7);
    assert!(reports(&s).is_err());
}

#[test]
fn buttons_report_with_a_keyboard_key() {
    let mut b = buttons(&BUTTON_DEFAULTS);
    b[3] = json!({"action": "key", "key": 0x28, "mods": 0});
    let report = buttons_report(&b).unwrap();
    assert_eq!(report.len(), 59);
    assert_eq!(report[..6], [0x08, 0x3B, 0x01, 0x02, 0, 0]);
    assert_eq!(report[15..18], [0x11, 0x00, 0x28]);
    assert_eq!(report[51..57], [0x0A, 0, 0, 0x09, 0, 0]);
    assert!(checksum_ok(&report, 3, 57));
}

#[test]
fn default_buttons_match_the_vendor_factory_layout() {
    let report = buttons_report(&buttons(&BUTTON_DEFAULTS)).unwrap();
    let first: Vec<u8> = report[3..24].chunks(3).map(|slot| slot[0]).collect();
    // left, right, middle, back, forward, dpi, led loop
    assert_eq!(first, [0x02, 0x03, 0x04, 0x05, 0x06, 0x0D, 0x3C]);
}

#[test]
fn macro_uses_the_number_of_its_button() {
    let mut s = defaults();
    s["buttons"][3] = json!({"action": "macro", "macro": "m"});
    s["macros"] = json!([{"id": "m", "mode": "times", "events": [{"key": 4, "down": true, "delay": 10}]}]);
    let all = reports(&s).unwrap();
    let buttons = &all.iter().find(|(name, _)| name == "buttons").unwrap().1;
    assert_eq!(buttons[15..18], [0x12, 0, 5]);
    let (name, report) = all.last().unwrap();
    assert_eq!((name.as_str(), macro_chunks(report)[0][2]), ("macro5", 5));
}

#[test]
fn battery_comes_from_the_v6_only() {
    assert_eq!(battery(&[0x03, 0x24, 0x41, 1, 75]), Some(75));
    assert_eq!(battery(&[0x03, 0x24, 0x41, 2, 90]), Some(100)); // full, still plugged in
    assert_eq!(battery(&[0x03, 0x24, 0x41, 1, 0]), None);
    assert_eq!(battery(&[0x03, 0x24, 0x50, 0, 5]), None);
    assert_eq!(battery(&[0x03, 0xE5, 0x40, 1, 75]), None); // V3 Pro on the same receiver
}

#[test]
fn settings_confirmed_by_another_mouse_are_sent_again() {
    let path = std::env::temp_dir().join(format!("umbra-mouse-{}.json", std::process::id()));
    let saved = json!({
        "profiles": [{"name": "Meu", "settings": defaults()}], "active": 0,
        "applied": {"dpi": "00"}, "applied_settings": defaults(), "color": "black",
    });
    std::fs::write(&path, saved.to_string()).unwrap();
    let mut store = Store::open(path.clone());
    assert!(store.data.applied.is_empty() && store.data.applied_settings.is_none());
    assert_eq!((store.current().name.as_str(), store.data.color.as_str()), ("Meu", "black"));
    store.data.applied.insert("dpi".into(), "00".into());
    store.save().unwrap();
    assert_eq!(Store::open(path.clone()).data.applied.len(), 1);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn what_is_only_saved_does_not_count_as_sent() {
    let path = std::env::temp_dir().join(format!("umbra-mouse-saved-{}.json", std::process::id()));
    let mut store = Store::open(path.clone());
    let (sent, applied) = (store.data.applied.clone(), store.data.applied_settings.clone());
    let mut settings = defaults();
    settings["macros"] = json!([{ "id": "m1", "name": "Depois", "mode": "times", "repeat": 1, "events": macro_events_sample() }]);
    store.keep(settings.clone()).unwrap();
    // A button without its macro could never be sent, so the good one stays.
    let mut broken = settings.clone();
    broken["buttons"][3] = json!({ "action": "macro", "macro": "another" });
    assert!(store.keep(broken).is_err());
    let again = Store::open(path.clone());
    assert_eq!(again.current().settings, settings);
    assert_eq!((again.data.applied, again.data.applied_settings), (sent, applied));
    std::fs::remove_file(path).unwrap();
}

#[test]
fn losing_left_click_is_rejected() {
    assert!(buttons_report(&buttons(&["right"; 6])).is_err());
}

#[test]
fn macro_short_and_long_delays() {
    let (data, units) = macro_events(&[
        json!({"key": 4, "down": true, "delay": 50}),
        json!({"key": 4, "down": false, "delay": 2000}),
    ])
    .unwrap();
    assert_eq!(data, [50, 4, 0x81, 4, 20, 3]);
    assert_eq!(units, 3);
}

#[test]
fn macro_chunks_carry_the_whole_image() {
    let report = macro_report(4, "hold", 1.0, &[json!({"key": 4, "down": true, "delay": 10})]).unwrap();
    assert_eq!(report.len(), 131);
    assert!(checksum_ok(&report, 3, 129));
    let chunks = macro_chunks(&report);
    assert_eq!(
        chunks.iter().map(|c| c[..4].to_vec()).collect::<Vec<_>>(),
        [[9, 0x40, 4, 0], [9, 0x40, 4, 1], [9, 0x0C, 4, 2]]
    );
    assert!(chunks.iter().all(|c| c.len() == 64));
    let joined: Vec<u8> = chunks.iter().flat_map(|c| c[4..].to_vec()).collect();
    assert_eq!(joined[..128], report[3..]);
}

#[test]
fn too_long_macro_is_rejected() {
    assert!(macro_report(1, "times", 1.0, &vec![json!({"key": 4, "down": true, "delay": 10}); 50]).is_err());
}

#[test]
fn macro_button_requires_the_macro() {
    let mut s = defaults();
    s["buttons"][3] = json!({"action": "macro", "macro": "missing"});
    assert!(reports(&s).is_err());
}

#[test]
fn bootloader_report_is_refused() {
    assert!(allowed(&[0x10, 0, 0]).is_err());
    assert!(allowed(&[]).is_err());
    assert!(ALLOWED_REPORTS.iter().all(|&id| allowed(&[id]).is_ok()));
}

// ---- the same bytes the Python version sent, with the buttons in the V6 order

fn golden() -> Value {
    serde_json::from_str(include_str!("../../../tests/golden/mouse.json")).unwrap()
}

#[test]
fn dpi_table_matches_python() {
    for (dpi, expected) in golden()["dpi_steps"].as_object().unwrap() {
        let dpi: i64 = dpi.parse().unwrap();
        let (code, doubled, high, top) = encode_dpi(dpi);
        let got = json!([snap_dpi(dpi), dpi_slider(dpi), code, doubled, high as u8, top as u8]);
        assert_eq!(&got, expected, "dpi {dpi}");
    }
}

#[test]
fn defaults_and_variants_match_python() {
    let g = golden();
    for (name, data) in reports(&defaults()).unwrap() {
        assert_eq!(g["defaults"][&name], hex(&data), "{name}");
    }
    let mut s = defaults();
    let wanted = [(0, true, false), (3, false, true), (5, true, true)];
    for (i, (active, angle, ripple)) in wanted.into_iter().enumerate() {
        for (n, dpi) in [50, 1000, 10050, 20000, 20100, 24000, 24500, 25000].into_iter().enumerate() {
            s["dpi"]["stages"][n]["dpi"] = json!(dpi);
            s["dpi"]["stages"][n]["on"] = json!(true);
        }
        let stages = s["dpi"]["stages"].as_array().unwrap();
        assert_eq!(g["dpi_variants"][i], hex(&dpi_report(stages, active, angle, ripple).unwrap()));
    }
}

#[test]
fn power_polling_and_actions_match_python() {
    let g = golden();
    for (key, expected) in g["power"].as_object().unwrap() {
        let p: Vec<&str> = key.split('_').collect();
        let got = power_report(p[0].parse().unwrap(), p[1].parse().unwrap(), p[2].parse().unwrap(), [0; 3]).unwrap();
        assert_eq!(expected, &hex(&got), "{key}");
    }
    for (hz, expected) in g["polling"].as_object().unwrap() {
        assert_eq!(expected, &hex(&polling_report(hz.parse().unwrap()).unwrap()), "{hz}");
    }
    for (name, expected) in g["actions"].as_object().unwrap() {
        let b = [
            json!({"action": "left"}),
            json!({"action": "right"}),
            json!({"action": "middle"}),
            json!({"action": name}),
            json!({"action": "back"}),
            json!({"action": "dpi_cycle"}),
        ];
        assert_eq!(expected, &hex(&buttons_report(&b).unwrap()), "{name}");
    }
    let b = [
        json!({"action": "left"}),
        json!({"action": "key", "mods": 5, "key": 6}),
        json!({"action": "macro"}),
        json!({"action": "key", "mods": 0, "key": 40}),
        json!({"action": "macro"}),
        json!({"action": "off"}),
    ];
    assert_eq!(g["buttons_key_macro"], hex(&buttons_report(&b).unwrap()));
}

#[test]
fn macros_match_python() {
    let g = golden();
    let ev = macro_events_sample();
    for (mode, expected) in g["macro"].as_object().unwrap() {
        assert_eq!(expected, &hex(&macro_report(3, mode, 7.0, &ev).unwrap()), "{mode}");
    }
    let chunks: Vec<String> = macro_chunks(&macro_report(3, "hold", 7.0, &ev).unwrap())
        .iter()
        .map(|c| hex(c))
        .collect();
    assert_eq!(g["macro_chunks"], json!(chunks));
    let (data, units) = macro_events(&ev).unwrap();
    assert_eq!(g["macro_events"], json!([hex(&data), units]));
}
