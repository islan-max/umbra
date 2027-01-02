//! The effects of the lights, as the keyboard shows them. It does not say what each LED is doing, so these are made from
//! what each effect does.
use std::f32::consts::{PI, TAU};

/// Half of the width of the keyboard and of its depth, in centimeters, and how far a key is from the next.
const SIDE: f32 = 16.0;
const DEEP: f32 = 5.0;
const KEY: f32 = 1.9;
/// How long a pressed key is remembered, in the time of the effect.
const LIFE: f32 = 1.6;

const WAVE: u8 = 0;
const CLOUD: u8 = 1;
const NEON: u8 = 2;
const VORTEX: u8 = 3;
const FLOWER: u8 = 4;
const FLIGHT: u8 = 5;
const CROSSING: u8 = 6;
const RAIN: u8 = 7;
const SPECTRUM: u8 = 8;
const BREATH: u8 = 9;
const RIPPLE: u8 = 11;
const LASER: u8 = 12;
const DOT: u8 = 13;
const SPREAD: u8 = 14;
const SWEEP: u8 = 15;

/// It only lights with the keys.
pub fn waits_for_keys(mode: u8) -> bool {
    (RIPPLE..=DOT).contains(&mode)
}

/// With all the colors, no key goes dark.
pub fn always_lit(mode: u8) -> bool {
    matches!(mode, WAVE | CLOUD | VORTEX)
}

struct Press {
    at: [f32; 2],
    start: f64,
}

/// Where the effect is.
#[derive(Default)]
pub struct Motion {
    /// In seconds, at a middle speed.
    time: f64,
    last: Option<f64>,
    presses: Vec<Press>,
}

/// A color by its place in the rainbow, and how strong it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    pub hue: f32,
    pub power: f32,
}

impl Motion {
    /// `speed` goes from 0 to 1. Says if the lights go on changing.
    pub fn advance(&mut self, now: f64, mode: u8, speed: f32) -> bool {
        // A window that was covered goes on from where it stopped.
        let passed = self.last.map_or(0.0, |last| (now - last).clamp(0.0, 0.1));
        self.last = Some(now);
        self.time += passed * f64::from(0.4 + 1.2 * speed);
        let time = self.time;
        self.presses.retain(|press| time - press.start < f64::from(LIFE));
        match mode {
            RIPPLE..=DOT => !self.presses.is_empty(),
            WAVE..=BREATH | SPREAD | SWEEP => true,
            _ => false,
        }
    }

    /// A key went down.
    pub fn press(&mut self, at: [f32; 2]) {
        self.presses.push(Press { at, start: self.time });
    }

    /// The light in a place of the keyboard, in centimeters from its middle.
    pub fn light(&self, mode: u8, at: [f32; 2], backwards: bool) -> Light {
        let [x, z] = at;
        let (across, along) = ((x / SIDE + 1.0) / 2.0, (z / DEEP + 1.0) / 2.0);
        let way = if backwards { -1.0 } else { 1.0 };
        // In turns, so that it stays exact after hours.
        let turns = |rate: f64| (self.time * rate).rem_euclid(1.0) as f32;
        let full = |hue: f32| Light { hue, power: 1.0 };
        // A wave of light, for when there is only one color.
        let wave = |place: f32| Light {
            hue: place,
            power: 0.06 + 0.94 * (0.5 + 0.5 * (TAU * place).cos()).powi(2),
        };
        match mode {
            WAVE => wave(across - way * turns(0.25)),
            CLOUD => {
                let drift = |rate: f64| TAU * turns(rate);
                let parts = [
                    (x * 0.35 + way * drift(0.11)).sin(),
                    (z * 0.6 - drift(0.08)).sin(),
                    ((x + z) * 0.22 + way * drift(0.06)).sin(),
                ];
                let place = 0.5 + parts.iter().sum::<f32>() / 6.0;
                Light {
                    hue: place + turns(0.03),
                    power: place * place * (3.0 - 2.0 * place),
                }
            }
            NEON => full(way * turns(0.12) + across * 0.3),
            VORTEX => wave((z * 1.6).atan2(x) / TAU - way * turns(0.25)),
            FLOWER => {
                const EACH: f64 = 0.7;
                let newest = (self.time / EACH).floor();
                let blooms = (0..3).map(|i| {
                    let number = newest - f64::from(i);
                    let age = ((self.time - number * EACH) / (3.0 * EACH)) as f32;
                    let seed = number as i64 as u32;
                    let center = [(chance(seed, 1) * 2.0 - 1.0) * SIDE * 0.9, (chance(seed, 2) * 2.0 - 1.0) * DEEP];
                    Light {
                        hue: chance(seed, 3),
                        power: (2.0 * (1.0 - away(at, center) / (2.0 + 9.0 * age))).clamp(0.0, 1.0) * (1.0 - age),
                    }
                });
                strongest(blooms)
            }
            FLIGHT => {
                let row = ((z + DEEP) / KEY).round() as u32;
                let place = turns(0.22 + 0.2 * f64::from(chance(row, 4))) + chance(row, 5);
                Light {
                    hue: chance(row, 6) + turns(0.05),
                    power: tail(place.fract() * 1.5 - 0.1 - across, 4.0),
                }
            }
            CROSSING => {
                let place = turns(0.3) * 1.4 - 0.2;
                let band = |middle: f32| (1.0 - (across - middle).abs() / 0.14).max(0.0);
                Light {
                    hue: across * 0.3 + turns(0.1),
                    power: band(place).max(band(1.0 - place)),
                }
            }
            RAIN => {
                let column = ((x + SIDE) / KEY).round() as u32;
                let place = turns(0.3 + 0.3 * f64::from(chance(column, 7))) + chance(column, 8);
                Light {
                    hue: chance(column, 9) + turns(0.04),
                    power: tail(place.fract() * 1.9 - 0.1 - along, 2.5),
                }
            }
            SPECTRUM => full(turns(0.08)),
            BREATH => {
                let breath = self.time * 0.28;
                Light {
                    hue: (breath.floor() * 0.27).rem_euclid(1.0) as f32,
                    power: (PI * breath.rem_euclid(1.0) as f32).sin().powi(2),
                }
            }
            RIPPLE..=DOT => strongest(self.presses.iter().map(|press| {
                let age = (self.time - press.start) as f32;
                let (far, left) = (away(at, press.at), 1.0 - age / LIFE);
                let power = match mode {
                    RIPPLE => (1.0 - (far - age * 16.0).abs() / 2.2).max(0.0) * left,
                    LASER if (z - press.at[1]).abs() > KEY / 2.0 => 0.0,
                    LASER => tail(age * 26.0 - (x - press.at[0]).abs(), 0.1) * left,
                    _ if far > KEY / 2.0 => 0.0,
                    _ => left,
                };
                Light {
                    hue: chance((press.start * 1000.0) as u32, 10) + far * 0.02,
                    power,
                }
            })),
            SPREAD => full(away(at, [0.0, 0.0]) / (SIDE * 1.1) - way * turns(0.25)),
            SWEEP => {
                let place = 1.0 - (2.0 * turns(0.25) - 1.0).abs();
                Light {
                    hue: across,
                    power: (1.0 - (across - place).abs() / 0.12).max(0.0),
                }
            }
            _ => full(across),
        }
    }
}

fn away(a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// The light `behind` the front of a trail. Before it there is almost nothing.
fn tail(behind: f32, fade: f32) -> f32 {
    if behind >= 0.0 {
        (-behind * fade).exp()
    } else {
        (behind * fade * 8.0).exp()
    }
}

fn strongest(lights: impl Iterator<Item = Light>) -> Light {
    let dark = Light { hue: 0.0, power: 0.0 };
    lights.fold(dark, |best, one| if one.power > best.power { one } else { best })
}

/// From 0 to 1, always the same for the same numbers.
fn chance(number: u32, salt: u32) -> f32 {
    let mut x = number.wrapping_mul(0x9E37_79B1) ^ salt.wrapping_mul(0x85EB_CA77);
    x = (x ^ (x >> 15)).wrapping_mul(0x2C1B_3C6D);
    x = (x ^ (x >> 12)).wrapping_mul(0x297A_2D39);
    ((x ^ (x >> 15)) >> 8) as f32 / (1 << 24) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLACES: [[f32; 2]; 5] = [[-15.0, -4.5], [-6.0, 0.0], [0.0, 2.0], [7.5, -1.0], [15.0, 4.5]];

    fn after(seconds: f64, mode: u8) -> Motion {
        let mut motion = Motion::default();
        for frame in 0..=(seconds * 30.0) as usize {
            motion.advance(frame as f64 / 30.0, mode, 0.5);
        }
        motion
    }

    #[test]
    fn every_effect_gives_a_light_that_exists() {
        for mode in 0..19 {
            for seconds in [0.0, 0.4, 3.3, 61.7] {
                let mut motion = after(seconds, mode);
                motion.press([0.0, 2.0]);
                motion.advance(seconds + 0.05, mode, 1.0);
                for at in PLACES {
                    let light = motion.light(mode, at, false);
                    assert!(light.hue.is_finite() && (0.0..=1.0).contains(&light.power), "{mode} {light:?}");
                }
            }
        }
    }

    #[test]
    fn only_the_effects_that_move_ask_for_another_picture() {
        for mode in 0..19 {
            let (mut first, mut later) = (after(1.0, mode), after(1.5, mode));
            let moves = first.advance(1.0, mode, 0.5);
            let all = |motion: &Motion| PLACES.map(|at| motion.light(mode, at, false));
            assert_eq!(moves, all(&first) != all(&later), "{mode}");
            // The ones that wait for the keys move for a while after each one.
            if waits_for_keys(mode) {
                assert!(all(&later).iter().all(|light| light.power == 0.0));
                later.press([0.0, 2.0]);
                assert!(later.advance(1.55, mode, 0.5) && all(&later)[2].power > 0.0);
                let ended = (0..60).any(|i| !later.advance(1.6 + f64::from(i) * 0.1, mode, 0.5));
                assert!(ended);
            }
        }
    }

    #[test]
    fn every_effect_gets_bright_somewhere() {
        for mode in (0..19).filter(|mode| !waits_for_keys(*mode)) {
            let mut motion = Motion::default();
            let best = (0..150).map(|frame| {
                motion.advance(f64::from(frame) / 30.0, mode, 0.5);
                PLACES.map(|at| motion.light(mode, at, false).power).into_iter().fold(0.0, f32::max)
            });
            assert!(best.fold(0.0, f32::max) > 0.8, "{mode}");
        }
    }

    #[test]
    fn the_other_way_is_the_mirror() {
        let (motion, still) = (after(1.0, WAVE), Motion::default());
        let place = |motion: &Motion, backwards| motion.light(WAVE, [0.0, 0.0], backwards).hue;
        let middle = place(&still, false);
        assert!((place(&motion, false) + place(&motion, true) - 2.0 * middle).abs() < 1e-4);
        assert!(place(&motion, false) < middle);
    }
}
