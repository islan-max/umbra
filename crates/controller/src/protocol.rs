//! DualShock 4 over Bluetooth (054c:09cc), and the controllers that act like one.
//!
//! The layouts are the ones of the Linux driver, `drivers/hid/hid-playstation.c`, checked against
//! recordings of a real compatible controller. Both reports have 78 bytes and end with a CRC-32 that
//! also covers one byte that is not sent: 0xA1 for what comes in, 0xA2 for what goes out.
use serde::Serialize;

pub const VID: u16 = 0x054C;
pub const PID: u16 = 0x09CC;
/// Reading this makes the controller send its whole report. Nothing is changed in it.
pub const CALIBRATION: u8 = 0x05;
pub const CALIBRATION_SIZE: usize = 41;
/// The only report this program sends: light and vibration.
const REPORT: u8 = 0x11;
pub const SIZE: usize = 78;
const CRC_AT: usize = SIZE - 4;

/// Each one is the bit of its position.
pub const BUTTONS: [&str; 18] = [
    "up", "right", "down", "left", "square", "cross", "circle", "triangle", "l1", "r1", "l2", "r2", "share", "options", "l3", "r3", "ps",
    "pad",
];
pub const SQUARE: u32 = 1 << 4;
pub const CROSS: u32 = 1 << 5;
pub const CIRCLE: u32 = 1 << 6;
pub const TRIANGLE: u32 = 1 << 7;

/// The size of the touchpad, in its own units.
pub const PAD: (u16, u16) = (1920, 942);

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Battery {
    /// In percent. `None` when the controller does not tell.
    pub level: Option<u8>,
    pub cable: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Input {
    pub buttons: u32,
    /// Left and right, from 0 to 255 to the right and down. 128 is the middle.
    pub sticks: [[u8; 2]; 2],
    /// L2 and R2, from 0 to 255.
    pub triggers: [u8; 2],
    pub fingers: [Option<[u16; 2]>; 2],
    pub battery: Battery,
}

/// Nobody touching it.
impl Default for Input {
    fn default() -> Self {
        Self {
            buttons: 0,
            sticks: [[128; 2]; 2],
            triggers: [0; 2],
            fingers: [None; 2],
            battery: Battery::default(),
        }
    }
}

fn crc(seed: u8, data: &[u8]) -> u32 {
    !std::iter::once(&seed).chain(data).fold(!0u32, |crc, &byte| {
        (0..8).fold(crc ^ byte as u32, |crc, _| (crc >> 1) ^ (0xEDB8_8320 & (crc & 1).wrapping_neg()))
    })
}

fn finger(raw: &[u8]) -> Option<[u16; 2]> {
    let [id, a, b, c] = *raw else { return None };
    (id & 0x80 == 0).then_some([a as u16 | (b as u16 & 15) << 8, b as u16 >> 4 | (c as u16) << 4])
}

fn battery(status: u8) -> Battery {
    let (level, cable) = (status & 15, status & 16 != 0);
    let level = match (level, cable) {
        // Compatible controllers say zero while they do not know.
        (0, false) | (12.., _) => None,
        _ => Some((level * 10 + 5).min(100)),
    };
    Battery { level, cable }
}

/// `None` for anything that is not a whole report.
pub fn read(report: &[u8]) -> Option<Input> {
    let report = report.get(..SIZE).filter(|r| r[0] == REPORT)?;
    if crc(0xA1, &report[..CRC_AT]).to_le_bytes() != report[CRC_AT..] {
        return None;
    }
    let data = &report[3..];
    // The arrows are one number, clockwise from up. 8 is none.
    let arrows = [1, 3, 2, 6, 4, 12, 8, 9].get(data[4] as usize & 15).copied().unwrap_or(0);
    let rest = (data[4] as u32 >> 4) | (data[5] as u32) << 4 | (data[6] as u32 & 3) << 12;
    Some(Input {
        buttons: arrows | rest << 4,
        sticks: [[data[0], data[1]], [data[2], data[3]]],
        triggers: [data[7], data[8]],
        // No news about the touchpad is not the same as no finger, but the last touch says which one it is.
        fingers: [finger(&data[34..38]), finger(&data[38..42])],
        battery: battery(data[29]),
    })
}

/// What the controller shows and how it shakes. Everything goes together: some compatible controllers
/// turn one off when only the other is sent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Output {
    pub color: [u8; 3],
    /// How long the light stays on and off, in hundredths of a second. Zero does not blink.
    pub blink: [u8; 2],
    /// The heavy motor, on the left, and the light one, on the right.
    pub motors: [u8; 2],
}

pub fn write(output: &Output) -> [u8; SIZE] {
    let mut report = [0; SIZE];
    let [heavy, light] = output.motors;
    let [red, green, blue] = output.color;
    let [on, off] = output.blink;
    // It carries data and a CRC; then motors, light and blinking are all given.
    report[..4].copy_from_slice(&[REPORT, 0xC0, 0, 7]);
    report[6..13].copy_from_slice(&[light, heavy, red, green, blue, on, off]);
    let crc = crc(0xA2, &report[..CRC_AT]);
    report[CRC_AT..].copy_from_slice(&crc.to_le_bytes());
    report
}
