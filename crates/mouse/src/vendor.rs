//! Reads (never writes) the settings saved by the original Attack Shark program.
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::protocol::{BUTTON_DEFAULTS, BUTTON_NUMBERS, snap_dpi};

const PROGRAM: &str = r"C:\Program Files (x86)\Attack Shark Software";
const BLOCK: usize = 0x18CA4; // one profile inside pro.data, after a 4-byte header

pub fn original_program() -> PathBuf {
    Path::new(PROGRAM).join("AttackShark.exe")
}

/// Function numbers used inside pro.data -> action id.
fn app_action(code: u8) -> Option<&'static str> {
    Some(match code {
        0x00 => "off",
        0x01 => "left",
        0x02 => "right",
        0x03 => "middle",
        0x04 => "forward",
        0x05 => "back",
        0x06 => "dpi_cycle",
        0x07 => "dpi_up",
        0x08 => "dpi_down",
        0x09 => "double",
        0x0A => "fire",
        0x0B => "scroll_up",
        0x0C => "scroll_down",
        0x0D => "tilt_left",
        0x0E => "tilt_right",
        0x16 => "easy_aim",
        0x20 => "cut",
        0x21 => "copy",
        0x22 => "paste",
        0x23 => "open",
        0x24 => "save",
        0x25 => "find",
        0x26 => "redo",
        0x27 => "undo",
        0x28 => "select_all",
        0x29 => "print",
        0x2A => "close_window",
        0x2B => "alt_tab",
        0x2C => "desktop",
        0x2D => "run",
        0x2E => "lock",
        0x2F => "new",
        0x30 => "zoom_in",
        0x31 => "zoom_out",
        0x32 => "screenshot",
        0x40 => "media_player",
        0x41 => "play_pause",
        0x42 => "media_stop",
        0x43 => "prev_track",
        0x44 => "next_track",
        0x45 => "volume_up",
        0x46 => "volume_down",
        0x47 => "mute",
        0x50 => "browser_home",
        0x51 => "browser_favorites",
        0x52 => "browser_forward",
        0x53 => "browser_back",
        0x54 => "browser_stop",
        0x55 => "browser_refresh",
        0x56 => "browser_search",
        0x57 => "email",
        0x58 => "calculator",
        0x59 => "my_computer",
        _ => return None,
    })
}

fn parse_profile(p: &[u8]) -> Value {
    let number = |at: usize| i32::from_le_bytes([p[at], p[at + 1], p[at + 2], p[at + 3]]) as i64;
    let mut stages: Vec<Value> = (0..8)
        .map(|i| {
            let slider = number(0x8C4 + 4 * i);
            let dpi = if slider <= 200 { slider * 50 } else { (slider - 100) * 100 };
            let c = &p[0x964 + 4 * i..0x967 + 4 * i];
            json!({ "dpi": snap_dpi(dpi), "on": number(0x904 + 4 * i) == 1, "color": format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]) })
        })
        .collect();
    let mut active = number(0x934);
    if !(0..8).contains(&active) || stages[active as usize]["on"] != true {
        active = stages.iter().position(|s| s["on"] == true).unwrap_or(0) as i64;
        stages[active as usize]["on"] = json!(true);
    }

    let mut buttons: Vec<Value> = BUTTON_DEFAULTS
        .iter()
        .zip(BUTTON_NUMBERS)
        .map(|(default, number)| {
            let at = 0x9A4 + (number as usize - 1) * 0x1020;
            let entry = &p[at..at + 8];
            if entry[1] == 0x10 && (entry[3] != 0 || entry[7] != 0) {
                json!({ "action": "key", "key": entry[3], "mods": entry[7] & 0x0F })
            } else {
                json!({ "action": app_action(entry[1]).unwrap_or(default) })
            }
        })
        .collect();
    if !buttons.iter().any(|b| b["action"] == "left") {
        buttons[0] = json!({ "action": "left" });
    }

    let rate = number(0x938);
    json!({
        "polling": if (0..4).contains(&rate) { [125, 250, 500, 1000][rate as usize] } else { 1000 },
        "debounce": (number(0x95C) * 2).clamp(4, 50),
        "sleep": (number(0x930) as f64 * 0.5).clamp(0.5, 30.0),
        "deep_sleep": number(0x92C).clamp(1, 60),
        "ripple": number(0x944) == 1,
        "angle_snap": number(0x948) == 1,
        "dpi": { "active": active, "stages": stages },
        "buttons": buttons,
        "macros": [],
    })
}

/// The profile in use by the original program, or `None` if it can't be read.
pub fn read_settings() -> Option<Value> {
    parse(&fs::read(Path::new(PROGRAM).join("Data").join("ms_17").join("pro.data")).ok()?)
}

fn parse(data: &[u8]) -> Option<Value> {
    let used = (4..=data.len().checked_sub(BLOCK)?)
        .step_by(BLOCK)
        .map(|at| &data[at..at + BLOCK])
        .filter(|b| b.iter().any(|&x| x != 0))
        .last()?;
    Some(parse_profile(used))
}
