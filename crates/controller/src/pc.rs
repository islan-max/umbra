//! Keys and clicks for Windows, as if they came from a keyboard and a mouse.
use std::mem::size_of;
use std::os::windows::process::CommandExt;
use std::process::Command;

use windows_sys::Win32::System::Shutdown::LockWorkStation;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

use crate::hands::{Act, Press};

/// The place of each key on the keyboard, from its number in the USB standard. Games look at this one.
/// The ones over 0xFF are of the keys that came after the first keyboards.
fn scan(key: u8) -> Option<u16> {
    const FROM_A: [u16; 0x35] = [
        0x1E, 0x30, 0x2E, 0x20, 0x12, 0x21, 0x22, 0x23, 0x17, 0x24, 0x25, 0x26, 0x32, 0x31, 0x18, 0x19, 0x10, 0x13, 0x1F, 0x14, 0x16, 0x2F,
        0x11, 0x2D, 0x15, 0x2C, // the letters
        0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B, // the numbers
        0x1C, 0x01, 0x0E, 0x0F, 0x39, 0x0C, 0x0D, 0x1A, 0x1B, 0x2B, 0x2B, 0x27, 0x28, 0x29, 0x33, 0x34, 0x35,
    ];
    const FROM_PRINT: [u16; 0x20] = [
        0x137, 0x46, 0x45, 0x152, 0x147, 0x149, 0x153, 0x14F, 0x151, 0x14D, 0x14B, 0x150, 0x148, 0x145, 0x135, 0x37, 0x4A, 0x4E, 0x11C,
        0x4F, 0x50, 0x51, 0x4B, 0x4C, 0x4D, 0x47, 0x48, 0x49, 0x52, 0x53, 0x56, 0x15D,
    ];
    const HOLDERS: [u16; 8] = [0x1D, 0x2A, 0x38, 0x15B, 0x11D, 0x36, 0x138, 0x15C];
    Some(match key {
        0x04..=0x38 => FROM_A[key as usize - 0x04],
        0x39..=0x43 => 0x3A + (key - 0x39) as u16, // Caps Lock, and F1 to F10
        0x44 | 0x45 => 0x57 + (key - 0x44) as u16,
        0x46..=0x65 => FROM_PRINT[key as usize - 0x46],
        0x68..=0x72 => 0x64 + (key - 0x68) as u16, // F13 to F23
        0x73 => 0x76,
        0x87 => 0x73, // "/ ?" of the Brazilian keyboard
        0xE0..=0xE7 => HOLDERS[key as usize - 0xE0],
        _ => return None,
    })
}

fn mouse(flags: MOUSE_EVENT_FLAGS, data: i32, [dx, dy]: [i32; 2]) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: data as u32,
                dwFlags: flags,
                ..Default::default()
            },
        },
    }
}

fn press(press: Press, down: bool) -> Option<INPUT> {
    let mut flags = if down { 0 } else { KEYEVENTF_KEYUP };
    let (key, place) = match press {
        Press::Key(click @ 0xF1..=0xF5) => {
            let (on, off, data) = match click {
                0xF1 => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, 0),
                0xF2 => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, 0),
                0xF3 => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, 0),
                side => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, side as i32 - 0xF3),
            };
            return Some(mouse(if down { on } else { off }, data, [0; 2]));
        }
        Press::Key(0x48) => (VK_PAUSE, 0), // its place takes more than one number
        Press::Key(key) => {
            let place = scan(key)?;
            flags |= KEYEVENTF_SCANCODE | if place > 0xFF { KEYEVENTF_EXTENDEDKEY } else { 0 };
            (0, place & 0xFF)
        }
        Press::Media(key) => {
            flags |= KEYEVENTF_EXTENDEDKEY;
            (key.into(), 0)
        }
    };
    Some(INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                wScan: place,
                dwFlags: flags,
                ..Default::default()
            },
        },
    })
}

fn send(inputs: &mut Vec<INPUT>) {
    if !inputs.is_empty() {
        unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), size_of::<INPUT>() as i32) };
        inputs.clear();
    }
}

/// Everything in its order. Says whether the controller has to be turned off.
pub fn perform(acts: &[Act]) -> bool {
    let (mut inputs, mut off) = (Vec::new(), false);
    for act in acts {
        match act {
            Act::Press(one, down) => inputs.extend(press(*one, *down)),
            Act::Move(x, y) => inputs.push(mouse(MOUSEEVENTF_MOVE, 0, [*x, *y])),
            Act::Wheel(by) => inputs.push(mouse(MOUSEEVENTF_WHEEL, *by, [0; 2])),
            Act::Open(path) => {
                send(&mut inputs);
                // Explorer opens shortcuts and games too, and keeps what that needs out of this program.
                let _ = Command::new("explorer.exe").raw_arg(format!("\"{}\"", path.display())).spawn();
            }
            Act::Lock => {
                send(&mut inputs);
                unsafe { LockWorkStation() };
            }
            Act::Off => off = true,
        }
    }
    send(&mut inputs);
    off
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Windows itself says which key is in each place. Nothing is pressed.
    #[test]
    fn windows_finds_each_key_where_it_should_be() {
        let expected: [(u8, u16); 34] = [
            (0x28, VK_RETURN),
            (0x29, VK_ESCAPE),
            (0x2A, VK_BACK),
            (0x2B, VK_TAB),
            (0x2C, VK_SPACE),
            (0x39, VK_CAPITAL),
            (0x3A, VK_F1),
            (0x43, VK_F10),
            (0x44, VK_F11),
            (0x45, VK_F12),
            (0x46, VK_SNAPSHOT),
            (0x47, VK_SCROLL),
            (0x49, VK_INSERT),
            (0x4A, VK_HOME),
            (0x4B, VK_PRIOR),
            (0x4C, VK_DELETE),
            (0x4D, VK_END),
            (0x4E, VK_NEXT),
            (0x4F, VK_RIGHT),
            (0x50, VK_LEFT),
            (0x51, VK_DOWN),
            (0x52, VK_UP),
            (0x54, VK_DIVIDE),
            (0x55, VK_MULTIPLY),
            (0x56, VK_SUBTRACT),
            (0x57, VK_ADD),
            (0x65, VK_APPS),
            (0x68, VK_F13),
            (0xE0, VK_LCONTROL),
            (0xE1, VK_LSHIFT),
            (0xE2, VK_LMENU),
            (0xE3, VK_LWIN),
            (0xE4, VK_RCONTROL),
            (0xE7, VK_RWIN),
        ];
        let found = |key: u8| {
            let place = scan(key).unwrap() as u32;
            let place = if place > 0xFF { 0xE000 | place & 0xFF } else { place };
            unsafe { MapVirtualKeyW(place, MAPVK_VSC_TO_VK_EX) as u16 }
        };
        for (key, wanted) in expected {
            assert_eq!(found(key), wanted, "{key:#x}");
        }
        let letters: String = (0x04..=0x26).map(|key| found(key) as u8 as char).collect();
        assert_eq!(letters, "ABCDEFGHIJKLMNOPQRSTUVWXYZ123456789");
    }

    #[test]
    fn a_key_goes_by_its_place_and_a_click_as_the_mouse() {
        let key = press(Press::Key(0x4F), false).unwrap();
        let data = unsafe { key.Anonymous.ki };
        assert_eq!((key.r#type, data.wScan, data.wVk), (INPUT_KEYBOARD, 0x4D, 0));
        assert_eq!(data.dwFlags, KEYEVENTF_SCANCODE | KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP);
        let click = press(Press::Key(0xF5), true).unwrap();
        let data = unsafe { click.Anonymous.mi };
        assert_eq!((click.r#type, data.dwFlags, data.mouseData), (INPUT_MOUSE, MOUSEEVENTF_XDOWN, 2));
        assert!(press(Press::Key(0), true).is_none());
        assert!(!perform(&[]));
    }
}
