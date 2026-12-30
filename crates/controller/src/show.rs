//! What the controller should be showing at each moment.
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::protocol::{CIRCLE, CROSS, Input, Output, SQUARE, TRIANGLE};

/// Saved in the computer: the controller forgets it when it is turned off.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Light {
    pub color: [u8; 3],
    /// From 0, off, to 100.
    pub brightness: u8,
    pub blink: bool,
}

impl Default for Light {
    fn default() -> Self {
        Self {
            color: [0, 60, 255],
            brightness: 60,
            blink: false,
        }
    }
}

const BLINK: u8 = 50;
/// The colors of the symbols of the buttons.
const ANSWERS: [(u32, [u8; 3]); 4] = [
    (TRIANGLE, [0, 255, 90]),
    (CIRCLE, [255, 20, 20]),
    (CROSS, [40, 90, 255]),
    (SQUARE, [255, 40, 160]),
];
/// The longest a test can shake the controller.
pub const LONGEST: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug, Default)]
pub struct Show {
    pub light: Light,
    /// The controller answers to what is pressed on it.
    pub react: bool,
    pub shake: Option<([u8; 2], Instant)>,
}

impl Show {
    pub fn shake(&mut self, motors: [u8; 2], time: Duration, now: Instant) {
        self.shake = Some((motors, now + time.min(LONGEST)));
    }

    pub fn output(&mut self, input: &Input, now: Instant) -> Output {
        self.shake.take_if(|(_, until)| *until <= now);
        let answer = ANSWERS.iter().find(|(button, _)| self.react && input.buttons & button != 0);
        let light = self.light;
        let blink = light.blink && answer.is_none();
        let dim = |v: u8| (v as u16 * light.brightness.min(100) as u16 / 100) as u8;
        let motors = match self.shake {
            Some((motors, _)) => motors,
            None if self.react => input.triggers,
            None => [0; 2],
        };
        Output {
            color: answer.map_or(light.color.map(dim), |(_, color)| *color),
            blink: if blink { [BLINK; 2] } else { [0; 2] },
            motors,
        }
    }
}
