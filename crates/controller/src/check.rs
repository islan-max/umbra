//! What a person tests with the controller in the hands, and what came out of it.
use serde::Serialize;

use crate::protocol::{BUTTONS, Input, PAD};

/// The edge of a stick is looked at in this many directions.
const SIDES: usize = 32;
/// Squares of the touchpad, across and down.
pub const GRID: [usize; 2] = [8, 4];
/// So many messages without moving, about a fifth of a second, and the stick was let go.
const STILL: u32 = 40;
/// A stick resting further than this from the middle is being held.
const HELD: f32 = 0.35;
/// How close to the edge counts as reaching it.
pub const EDGE: f32 = 0.9;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Stick {
    /// The furthest it rested from the middle when let go, from 0 to 1. `None` until it rests.
    pub drift: Option<f32>,
    /// How far it went to each side, clockwise from the right. 1 is the edge.
    pub reach: [f32; SIDES],
    #[serde(skip)]
    last: [u8; 2],
    #[serde(skip)]
    still: u32,
}

impl Stick {
    fn feed(&mut self, at: [u8; 2]) {
        let [x, y] = at.map(|v| (v as f32 - 128.0) / 127.0);
        let far = x.hypot(y);
        let turn = y.atan2(x).rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU;
        let side = (turn * SIDES as f32).round() as usize % SIDES;
        self.reach[side] = self.reach[side].max(far);
        self.still = if at == self.last { self.still.saturating_add(1) } else { 0 };
        self.last = at;
        if self.still == STILL && far < HELD {
            self.drift = Some(self.drift.unwrap_or(0.0).max(far));
        }
    }

    pub fn whole(&self) -> bool {
        self.reach.iter().all(|far| *far >= EDGE)
    }
}

/// The least and the most a trigger was pressed.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Trigger {
    pub least: u8,
    pub most: u8,
    /// It was seen half way, so it is not just on and off.
    pub gradual: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Check {
    /// How many times each button was pressed, in the order of `BUTTONS`.
    pub presses: [u16; BUTTONS.len()],
    pub sticks: [Stick; 2],
    pub triggers: [Trigger; 2],
    /// The parts of the touchpad that felt a finger, a bit for each, row by row.
    pub pad: u32,
    pub two_fingers: bool,
    #[serde(skip)]
    before: u32,
}

impl Default for Check {
    fn default() -> Self {
        let trigger = Trigger {
            least: 255,
            most: 0,
            gradual: false,
        };
        Self {
            presses: [0; BUTTONS.len()],
            sticks: Default::default(),
            triggers: [trigger; 2],
            pad: 0,
            two_fingers: false,
            before: 0,
        }
    }
}

impl Check {
    pub fn feed(&mut self, input: &Input) {
        let new = input.buttons & !self.before;
        self.before = input.buttons;
        for (i, count) in self.presses.iter_mut().enumerate() {
            *count = count.saturating_add((new >> i & 1) as u16);
        }
        for (stick, at) in self.sticks.iter_mut().zip(input.sticks) {
            stick.feed(at);
        }
        for (trigger, at) in self.triggers.iter_mut().zip(input.triggers) {
            trigger.least = trigger.least.min(at);
            trigger.most = trigger.most.max(at);
            trigger.gradual |= (64..192).contains(&at);
        }
        for [x, y] in input.fingers.into_iter().flatten() {
            let cell = |at: u16, size: u16, count: usize| (at as usize * count / size as usize).min(count - 1);
            self.pad |= 1 << (cell(y, PAD.1, GRID[1]) * GRID[0] + cell(x, PAD.0, GRID[0]));
        }
        self.two_fingers |= input.fingers.iter().all(Option::is_some);
    }

    /// The names of what did not answer yet.
    pub fn missing(&self) -> Vec<&'static str> {
        let buttons = BUTTONS
            .iter()
            .zip(self.presses)
            .filter(|(_, count)| *count == 0)
            .map(|(name, _)| *name);
        let sticks = ["left-stick", "right-stick"]
            .into_iter()
            .zip(&self.sticks)
            .filter(|(_, stick)| !stick.whole());
        let triggers = ["l2-travel", "r2-travel"].into_iter().zip(&self.triggers);
        let triggers = triggers.filter(|(_, t)| !(t.gradual && t.least == 0 && t.most == 255));
        let pad = (self.pad != u32::MAX).then_some("touch");
        let two = (!self.two_fingers).then_some("two-fingers");
        buttons
            .chain(sticks.map(|(name, _)| name))
            .chain(triggers.map(|(name, _)| name))
            .chain(pad)
            .chain(two)
            .collect()
    }
}
