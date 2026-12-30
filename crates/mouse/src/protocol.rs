//! Packets for the Attack Shark V6 (vendor model "ms_17", receiver 1d57:fa60).
//!
//! Layouts were read from the vendor program installed on this PC and agree with
//! the community documentation for the same receiver:
//! <https://github.com/HarukaYamamoto0/attack-shark-x11-driver> (MIT)
//! <https://github.com/higajooj/x11>
//!
//! Only reports 0x04, 0x05, 0x06, 0x08, 0x09 and the 0x0C handshake are ever built.
//! Never add report 0x10: it reboots the firmware into its bootloader.
use serde_json::Value;
use umbra_core::Result;

/// How the mouse names itself in every status message. The receiver is shared by other models.
pub const MODEL: u8 = 0x24;
pub const HANDSHAKE: [u8; 10] = [0x0C, 0x0A, 0x01, 0xFE, 0x01, 0xFE, 0, 0, 0, 0];
pub const ALLOWED_REPORTS: [u8; 5] = [0x04, 0x05, 0x06, 0x08, 0x09];
const POLLING: [(u32, u8); 4] = [(1000, 0x01), (500, 0x02), (250, 0x04), (125, 0x08)];

/// Sensor register code for each slider position 0..220 of the vendor program.
const DPI_CODES: [u8; 221] = {
    const HEX: &[u8] = b"0001020304050608090a0b0c0e0f1011121315161718191b1c1d1e1f20222324\
252627292a2b2c2d2f3031323334363738393a3b3d3e3f40414344454647484a\
4b4c4d4e4f51525354555758595a5b5c5e5f6061626365666768696b6c6d6e6f\
70727374757677797a7b7c7d7f8081828384868788898a8b8d8e8f9091939495\
9697989a9b9c9d9e9fa1a2a3a4a5a7a8a9aaabacaeafb0b1b2b3b5b6b7b8b9bb\
bcbdbebfc0c2c3c4c5c6c7c9cacbcccdcfd0d1d2d3d4d6d7d8d9dadbdddedfe0\
e1e3e4e5e6e7e8eaeb7677797a7b7c7d7f8081828384868788898a8b8d";
    const fn nibble(c: u8) -> u8 {
        if c <= b'9' { c - b'0' } else { c - b'a' + 10 }
    }
    let mut codes = [0u8; 221];
    let mut i = 0;
    while i < 221 {
        codes[i] = nibble(HEX[2 * i]) << 4 | nibble(HEX[2 * i + 1]);
        i += 1;
    }
    codes
};
pub const DPI_MIN: i64 = 50;
pub const DPI_MAX: i64 = 25000;

/// Refuses any report that is not one of the known-safe settings reports.
pub fn allowed(report: &[u8]) -> Result<()> {
    match report.first() {
        Some(id) if ALLOWED_REPORTS.contains(id) => Ok(()),
        Some(id) => Err(format!("report 0x{id:02x} is not allowed")),
        None => Err("empty report".into()),
    }
}

fn checksum(data: &[u8]) -> [u8; 2] {
    let total = data.iter().map(|&b| b as u32).sum::<u32>() & 0xFFFF;
    [(total >> 8) as u8, total as u8]
}

/// Nearest value the sensor accepts: steps of 50 up to 10000, then 100.
pub fn snap_dpi(dpi: i64) -> i64 {
    let dpi = dpi.clamp(DPI_MIN, DPI_MAX);
    let step = if dpi <= 10000 { 50 } else { 100 };
    let mut value = (dpi + step / 2) / step * step;
    // Above 20000 the vendor program only offers steps of 200 until 24000.
    if value > 20000 && value <= 24000 && value % 200 != 0 {
        value += 100;
    }
    value
}

pub fn dpi_slider(dpi: i64) -> i64 {
    let dpi = snap_dpi(dpi);
    if dpi <= 10000 { dpi / 50 } else { dpi / 100 + 100 }
}

/// `(code, doubled, high_range, top_range)` for one DPI stage.
pub fn encode_dpi(dpi: i64) -> (u8, u8, bool, bool) {
    let s = dpi_slider(dpi) as usize;
    if s > 340 {
        let code = if s == 350 { 0xC7 } else { DPI_CODES[(s - 100) * 100 / 150 + 1] };
        (code, 0, false, true)
    } else if s > 300 {
        (DPI_CODES[200 + (s - 300) / 2], 1, true, false)
    } else if s > 220 {
        (DPI_CODES[s - 100], 0, true, false)
    } else {
        (DPI_CODES[s], (s > 200) as u8, false, false)
    }
}

// Helpers for settings kept as plain JSON, like the interface sends them.
pub fn field<'a>(value: &'a Value, name: &str) -> Result<&'a Value> {
    value.get(name).ok_or_else(|| format!("campo ausente: {name}"))
}

pub fn number(value: &Value, name: &str) -> Result<f64> {
    field(value, name)?.as_f64().ok_or_else(|| format!("{name} precisa ser um número"))
}

pub fn flag(value: &Value, name: &str) -> Result<bool> {
    field(value, name)?
        .as_bool()
        .ok_or_else(|| format!("{name} precisa ser verdadeiro ou falso"))
}

pub fn text<'a>(value: &'a Value, name: &str) -> Result<&'a str> {
    field(value, name)?.as_str().ok_or_else(|| format!("{name} precisa ser um texto"))
}

pub fn list<'a>(value: &'a Value, name: &str) -> Result<&'a Vec<Value>> {
    field(value, name)?
        .as_array()
        .ok_or_else(|| format!("{name} precisa ser uma lista"))
}

/// `stages`: 8 objects `{dpi, color "#rrggbb", on}`; `active`: index 0..7.
pub fn dpi_report(stages: &[Value], active: usize, angle_snap: bool, ripple: bool) -> Result<Vec<u8>> {
    if stages.len() != 8 {
        return Err("exactly 8 DPI stages are required".into());
    }
    if active >= 8 || !flag(&stages[active], "on")? {
        return Err("the active DPI stage must be enabled".into());
    }
    let mut r = vec![0u8; 56];
    r[..3].copy_from_slice(&[0x04, 0x38, 0x01]);
    r[3] = angle_snap as u8;
    r[4] = ripple as u8;
    for (i, stage) in stages.iter().enumerate() {
        let (code, doubled, high, top) = encode_dpi(number(stage, "dpi")? as i64);
        r[5] |= (flag(stage, "on")? as u8) << i;
        r[6] |= (high as u8) << i;
        r[7] |= (top as u8) << i;
        r[8 + i] = code;
        r[16 + i] = doubled;
        r[25 + 3 * i..28 + 3 * i].copy_from_slice(&color(text(stage, "color")?)?);
    }
    r[24] = active as u8 + 1;
    r[49] = 0x02;
    let sum = checksum(&r[3..50]);
    r[50..52].copy_from_slice(&sum);
    Ok(r)
}

fn color(text: &str) -> Result<[u8; 3]> {
    let digits = text.trim_start_matches('#');
    let bad = || "color must be #rrggbb".to_string();
    if digits.len() != 6 || !digits.is_ascii() {
        return Err(bad());
    }
    let channel = |i: usize| u8::from_str_radix(&digits[i..i + 2], 16).map_err(|_| bad());
    Ok([channel(0)?, channel(2)?, channel(4)?])
}

/// Sleep timers and debounce. The same report carries the lighting fields,
/// which the vendor program leaves off on this mouse.
pub fn power_report(sleep_min: f64, deep_sleep_min: i64, debounce_ms: i64, rgb: [u8; 3]) -> Result<Vec<u8>> {
    if !(0.5..=30.0).contains(&sleep_min) {
        return Err("sleep must be 0.5 to 30 minutes".into());
    }
    if !(1..=60).contains(&deep_sleep_min) {
        return Err("deep sleep must be 1 to 60 minutes".into());
    }
    if !(4..=50).contains(&debounce_ms) {
        return Err("debounce must be 4 to 50 ms".into());
    }
    let deep = deep_sleep_min as u8;
    let body = [
        0x00,
        (deep & 0xF0) | 0x03,
        ((deep & 0x0F) << 4) | 0x08,
        rgb[0],
        rgb[1],
        rgb[2],
        (sleep_min * 2.0).round_ties_even() as u8,
        (debounce_ms / 2) as u8,
    ];
    let mut r = vec![0x05, 0x0F, 0x01];
    r.extend_from_slice(&body);
    r.extend_from_slice(&checksum(&body));
    r.extend_from_slice(&[0, 0]);
    Ok(r)
}

pub fn polling_report(hz: u32) -> Result<Vec<u8>> {
    let code = POLLING.iter().find(|(rate, _)| *rate == hz).ok_or("invalid polling rate")?.1;
    Ok(vec![0x06, 0x09, 0x01, code, code ^ 0xFF, 0, 0, 0, 0])
}

// ---------------------------------------------------------------- buttons

/// id: (type, a, b), exactly as in the vendor program's table.
const ACTIONS: &[(&str, [u8; 3])] = &[
    ("off", [0x01, 0, 0]),
    ("left", [0x02, 0, 0]),
    ("right", [0x03, 0, 0]),
    ("middle", [0x04, 0, 0]),
    ("back", [0x05, 0, 0]),
    ("forward", [0x06, 0, 0]),
    ("double", [0x07, 0, 0]),
    ("fire", [0x08, 0, 0]),
    ("scroll_up", [0x09, 0, 0]),
    ("scroll_down", [0x0A, 0, 0]),
    ("tilt_left", [0x0B, 0, 0]),
    ("tilt_right", [0x0C, 0, 0]),
    ("dpi_cycle", [0x0D, 0, 0]),
    ("dpi_up", [0x0E, 0, 0]),
    ("dpi_down", [0x0F, 0, 0]),
    ("easy_aim", [0x10, 0, 3]),
    ("media_player", [0x15, 0, 0]),
    ("prev_track", [0x16, 0, 0]),
    ("next_track", [0x17, 0, 0]),
    ("play_pause", [0x18, 0, 0]),
    ("media_stop", [0x19, 0, 0]),
    ("mute", [0x1A, 0, 0]),
    ("volume_up", [0x1B, 0, 0]),
    ("volume_down", [0x1C, 0, 0]),
    ("calculator", [0x1D, 0, 0]),
    ("email", [0x1E, 0, 0]),
    ("browser_forward", [0x20, 0, 0]),
    ("browser_back", [0x21, 0, 0]),
    ("browser_stop", [0x22, 0, 0]),
    ("my_computer", [0x23, 0, 0]),
    ("browser_refresh", [0x24, 0, 0]),
    ("browser_home", [0x25, 0, 0]),
    ("browser_search", [0x26, 0, 0]),
    ("browser_favorites", [0x11, 0x03, 0x12]),
    ("cut", [0x11, 0x01, 0x1B]),
    ("copy", [0x11, 0x01, 0x06]),
    ("paste", [0x11, 0x01, 0x19]),
    ("open", [0x11, 0x01, 0x12]),
    ("new", [0x11, 0x01, 0x11]),
    ("save", [0x11, 0x01, 0x16]),
    ("print", [0x11, 0x01, 0x13]),
    ("find", [0x11, 0x01, 0x09]),
    ("redo", [0x11, 0x01, 0x1C]),
    ("undo", [0x11, 0x01, 0x1D]),
    ("zoom_in", [0x11, 0x01, 0x2E]),
    ("zoom_out", [0x11, 0x01, 0x2D]),
    ("select_all", [0x11, 0x01, 0x04]),
    ("alt_tab", [0x11, 0x04, 0x2B]),
    ("desktop", [0x11, 0x08, 0x07]),
    ("close_window", [0x11, 0x04, 0x3D]),
    ("run", [0x11, 0x08, 0x15]),
    ("lock", [0x11, 0x08, 0x0F]),
    ("screenshot", [0x11, 0x0A, 0x16]),
];
pub const BUTTON_DEFAULTS: [&str; 6] = ["left", "right", "middle", "forward", "back", "dpi_cycle"];
/// Number of each of those buttons inside the mouse, which counts the back side button before the front one.
pub const BUTTON_NUMBERS: [u8; 6] = [1, 2, 3, 5, 4, 6];
/// Factory function of button 7 (LED loop), which the vendor program sends but never shows.
const LED_LOOP: [u8; 3] = [0x3C, 0, 0];

fn action_slot(name: &str) -> Result<[u8; 3]> {
    ACTIONS
        .iter()
        .find(|(id, _)| *id == name)
        .map(|(_, slot)| *slot)
        .ok_or_else(|| format!("ação desconhecida: {name}"))
}

/// `buttons`: 6 objects `{action}`, `{action: "key", mods, key}` or `{action: "macro"}`.
///
/// A macro button always points at the macro slot with its own button number.
pub fn buttons_report(buttons: &[Value]) -> Result<Vec<u8>> {
    if buttons.len() != BUTTON_DEFAULTS.len() {
        return Err("exactly 6 buttons are required".into());
    }
    if !buttons.iter().any(|b| b["action"] == "left") {
        return Err("one button must stay as left click".into());
    }
    let mut slots = [action_slot("off")?; 18];
    slots[6] = LED_LOOP;
    slots[16] = action_slot("scroll_down")?;
    slots[17] = action_slot("scroll_up")?;
    for (button, number) in buttons.iter().zip(BUTTON_NUMBERS) {
        let action = text(button, "action")?;
        slots[number as usize - 1] = match action {
            "key" => {
                let mods = button.get("mods").and_then(Value::as_i64).unwrap_or(0);
                let key = button.get("key").and_then(Value::as_i64).unwrap_or(0);
                if !(0..=0x0F).contains(&mods) || !(0..=0xE7).contains(&key) || (mods == 0 && key == 0) {
                    return Err("invalid key combination".into());
                }
                [0x11, mods as u8, key as u8]
            }
            "macro" => [0x12, 0, number],
            other => action_slot(other)?,
        };
    }
    let mut r = vec![0u8; 59];
    r[..3].copy_from_slice(&[0x08, 0x3B, 0x01]);
    for (i, slot) in slots.iter().enumerate() {
        r[3 + 3 * i..6 + 3 * i].copy_from_slice(slot);
    }
    let sum = checksum(&r[3..57]);
    r[57..59].copy_from_slice(&sum);
    Ok(r)
}

// ---------------------------------------------------------------- status

/// Battery percentage in a status message `03 <model> <event> <a> <b>`, if it carries one.
pub fn battery(report: &[u8]) -> Option<i32> {
    match *report {
        [0x03, MODEL, 0x41, 2, ..] => Some(100), // plugged in and full
        [0x03, MODEL, 0x41, _, level @ 1..=100, ..] => Some(level.into()),
        _ => None,
    }
}

// ---------------------------------------------------------------- macros

pub const MACRO_BYTES: usize = 98;

fn macro_mode(name: &str) -> Result<u8> {
    match name {
        "times" => Ok(0),  // N times
        "toggle" => Ok(1), // until a key
        "hold" => Ok(2),   // while held
        _ => Err("invalid macro mode".into()),
    }
}

/// `events`: objects `{key, down, delay}`; delay is the pause after the event in ms.
pub fn macro_events(events: &[Value]) -> Result<(Vec<u8>, u8)> {
    let (mut out, mut units) = (Vec::new(), 0u8);
    for e in events {
        let key = number(e, "key")? as i64;
        let delay = (number(e, "delay")? as i64).clamp(1, 25000);
        if !(4..=0xF5).contains(&key) {
            return Err("invalid macro key".into());
        }
        let release = if flag(e, "down")? { 0 } else { 0x80 };
        if delay <= 127 {
            out.extend([release | delay as u8, key as u8]);
            units += 1;
        } else {
            out.extend([release | (delay % 100).max(1) as u8, key as u8, (delay / 100) as u8, 0x03]);
            units += 2;
        }
    }
    Ok((out, units))
}

/// The 131-byte logical macro image.
pub fn macro_report(slot: u8, mode: &str, repeat: f64, events: &[Value]) -> Result<Vec<u8>> {
    if !(1..=18).contains(&slot) {
        return Err("invalid macro slot".into());
    }
    let (data, units) = macro_events(events)?;
    if data.is_empty() {
        return Err("the macro is empty".into());
    }
    if data.len() > MACRO_BYTES {
        return Err("the macro is too long".into());
    }
    let mut r = vec![0u8; 131];
    r[..4].copy_from_slice(&[0x09, 0x83, slot, macro_mode(mode)?]);
    r[7] = repeat.clamp(1.0, 255.0) as u8;
    r[28] = units;
    r[29..29 + data.len()].copy_from_slice(&data);
    let sum = checksum(&r[3..129]);
    r[129..131].copy_from_slice(&sum);
    Ok(r)
}

/// The receiver takes a macro as three 64-byte feature reports.
pub fn macro_chunks(report: &[u8]) -> Vec<Vec<u8>> {
    (0..3)
        .map(|k| {
            let mut chunk = vec![0x09, if k < 2 { 0x40 } else { 0x0C }, report[2], k as u8];
            chunk.extend_from_slice(&report[3 + 60 * k..(63 + 60 * k).min(report.len())]);
            chunk.resize(64, 0);
            chunk
        })
        .collect()
}
