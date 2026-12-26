//! With messages recorded from a real compatible controller.
use std::time::{Duration, Instant};

use umbra_controller::check::Check;
use umbra_controller::protocol::{BUTTONS, Battery, CROSS, Input, Output, read, write};
use umbra_controller::show::{Light, Show};
use umbra_core::{hex, unhex};

const PAD: &str = "11c000808080800800520000fc02100000000000000000571f00000000000000090000010008099009043b770f0080000000800000000080000000800000000080000000800000000000a7d7da10";
const SHARE: &str = "11c000808080800810180000f213100000000000000000571f0000000000000009000001008601c002837f170000800000008000000000800000008000000000800000008000000000005e841587";
const L2: &str = "11c000808080800804106f00ccba100000000000000000571f00000000000000090000010085016001837f17000080000000800000000080000000800000000080000000800000000000615218a1";
const FINGER: &str = "11c00080808080080048000056d2100000000000000000571f0000000000000009000001000a335110843a370d0080000000800000000080000000800000000080000000800000000000df624c04";

fn recorded(text: &str) -> Input {
    read(&unhex(text).unwrap()).unwrap()
}

fn pressed(input: &Input) -> Vec<&str> {
    let on = |(i, _): &(usize, &&str)| input.buttons >> i & 1 == 1;
    BUTTONS.iter().enumerate().filter(on).map(|(_, name)| *name).collect()
}

#[test]
fn recorded_messages_are_understood() {
    assert_eq!(pressed(&recorded(PAD)), ["pad"]);
    assert_eq!(pressed(&recorded(SHARE)), ["share"]);
    let trigger = recorded(L2);
    assert_eq!((pressed(&trigger), trigger.triggers), (vec!["l2"], [0x6F, 0]));
    let finger = recorded(FINGER);
    assert!(pressed(&finger).is_empty());
    assert_eq!(finger.fingers, [Some([0x133, 0x105]), None]);
    assert_eq!(finger.sticks, [[128; 2]; 2]);
    let level = Some(95);
    assert_eq!(finger.battery, Battery { level, cable: false });
}

#[test]
fn a_broken_message_is_ignored() {
    let mut report = unhex(PAD).unwrap();
    report[3] ^= 1;
    assert!(read(&report).is_none());
    assert!(read(&unhex(PAD).unwrap()[..77]).is_none() && read(&[]).is_none());
}

#[test]
fn light_and_vibration_have_the_bytes_of_the_linux_driver() {
    let output = Output {
        color: [0xFF, 0x20, 0x10],
        blink: [50, 25],
        motors: [0x80, 0x40],
    };
    let expected = "11c0000700004080ff20103219".to_owned() + &"00".repeat(61) + "de735ea5";
    assert_eq!(hex(&write(&output)), expected);
}

#[test]
fn the_controller_answers_to_the_hands() {
    let now = Instant::now();
    let light = Light {
        color: [200, 100, 0],
        brightness: 50,
        blink: true,
    };
    let mut show = Show {
        light,
        ..Default::default()
    };
    let input = Input {
        buttons: CROSS,
        triggers: [255, 30],
        ..Default::default()
    };
    let quiet = show.output(&input, now);
    assert_eq!((quiet.color, quiet.blink, quiet.motors), ([100, 50, 0], [50, 50], [0, 0]));
    show.react = true;
    let answer = show.output(&input, now);
    assert_eq!((answer.color, answer.blink, answer.motors), ([40, 90, 255], [0, 0], [255, 30]));
    // A test ends by itself, and never lasts too long.
    show.react = false;
    show.shake([9, 8], Duration::from_secs(60), now);
    assert_eq!(show.output(&input, now + Duration::from_secs(4)).motors, [9, 8]);
    assert_eq!(show.output(&input, now + Duration::from_secs(5)).motors, [0, 0]);
}

#[test]
fn the_check_says_what_is_missing() {
    let rest = Input {
        sticks: [[128, 128], [134, 128]],
        ..Default::default()
    };
    let mut check = Check::default();
    assert_eq!(check.missing().len(), BUTTONS.len() + 6);
    (0..60).for_each(|_| check.feed(&rest));
    assert_eq!(check.sticks[0].drift, Some(0.0));
    assert!((check.sticks[1].drift.unwrap() - 6.0 / 127.0).abs() < 1e-6);
    for i in 0..BUTTONS.len() {
        check.feed(&Input { buttons: 1 << i, ..rest });
    }
    assert!(check.presses.iter().all(|count| *count == 1));
    for step in 0..360 {
        let (sin, cos) = (step as f32).to_radians().sin_cos();
        let at = [cos, sin].map(|v| (128.0 + v * 127.0).round() as u8);
        check.feed(&Input { sticks: [at; 2], ..rest });
    }
    assert!(check.sticks.iter().all(|stick| stick.whole()));
    for at in 0..=255 {
        check.feed(&Input {
            triggers: [at, if at > 127 { 255 } else { 0 }],
            ..rest
        });
    }
    for x in (0..1920).step_by(60) {
        for y in (0..942).step_by(60) {
            check.feed(&Input {
                fingers: [Some([x, y]), None],
                ..rest
            });
        }
    }
    assert_eq!(check.missing(), ["r2-travel", "two-fingers"]); // it only went from nothing to everything
}
