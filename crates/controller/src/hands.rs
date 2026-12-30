//! From what the hands do to what the computer has to receive. Nothing here touches the computer.
use std::path::PathBuf;
use std::time::{Duration, Instant};

use umbra_core::{Mode, Step};

use crate::map::{Action, HOLDER, Map, STICKS, TOUCH, When};
use crate::protocol::{BUTTONS, Input};
use crate::ready::{self, Does};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Press {
    /// The number of a key in the USB standard, or from 0xF1 to 0xF5 for a click.
    Key(u8),
    /// A virtual key of Windows.
    Media(u8),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Press(Press, bool),
    /// In pixels, to the right and down.
    Move(i32, i32),
    /// 120 is one notch, and positive goes up.
    Wheel(i32),
    Open(PathBuf),
    Lock,
    /// Turn the controller off.
    Off,
}

/// Like a keyboard: some time before the first, and then quickly.
const FIRST: Duration = Duration::from_millis(400);
const NEXT: Duration = Duration::from_millis(50);
const NOTCH: f32 = 120.0;
/// What a loose stick may still say, and how far it goes to count as a key: less to let it go.
const LOOSE: f32 = 0.12;
const KEY_DOWN: f32 = 0.5;
const KEY_UP: f32 = 0.4;
/// At half of the speed: pixels and wheel by second for a stick, and by unit for the touchpad.
const STICK_SPEED: [f32; 2] = [1400.0, 1800.0];
const TOUCH_SPEED: [f32; 2] = [0.8, 1.0];
/// After a pause in the messages, the pointer does not jump.
const LONGEST: f32 = 0.05;
/// Right, down, left and up.
const ARROWS: [u8; 4] = [0x4F, 0x51, 0x50, 0x52];
const LETTERS: [u8; 4] = [0x07, 0x16, 0x04, 0x1A];
const HOLDERS: u8 = 0xE0;

/// Something that lasts while a button is down. A stick has one for each side.
struct Held {
    by: (usize, usize),
    presses: Vec<Press>,
    again: Option<(Act, Instant)>,
}

struct Playing {
    by: usize,
    events: Vec<Step>,
    mode: Mode,
    /// How many times are left, with this one.
    left: u32,
    at: usize,
    next: Instant,
    down: Vec<Press>,
}

#[derive(Default)]
pub struct Hands {
    last: Option<(Input, Instant)>,
    /// Once for each one holding it, so two buttons can share a key.
    down: Vec<Press>,
    held: Vec<Held>,
    playing: Vec<Playing>,
    /// What is still less than one pixel or one notch.
    motion: [f32; 2],
    wheel: f32,
}

fn factor(speed: u8) -> f32 {
    ((speed.min(100) as f32 - 50.0) / 25.0).exp2()
}

/// From -1 to 1, to the right and down.
fn place(stick: [u8; 2]) -> [f32; 2] {
    stick.map(|v| ((v as f32 - 128.0) / 127.0).max(-1.0))
}

/// Slow near the middle, to aim, and quick at the end.
fn push([x, y]: [f32; 2]) -> [f32; 2] {
    let far = x.hypot(y);
    if far <= LOOSE {
        return [0.0; 2];
    }
    let strength = ((far.min(1.0) - LOOSE) / (1.0 - LOOSE)).powi(2) / far;
    [x * strength, y * strength]
}

impl Hands {
    fn press(&mut self, press: Press, down: bool, acts: &mut Vec<Act>) {
        if down {
            if !self.down.contains(&press) {
                acts.push(Act::Press(press, true));
            }
            self.down.push(press);
        } else if let Some(at) = self.down.iter().position(|one| *one == press) {
            self.down.remove(at);
            if !self.down.contains(&press) {
                acts.push(Act::Press(press, false));
            }
        }
    }

    fn hold(&mut self, by: (usize, usize), presses: Vec<Press>, again: Option<Act>, now: Instant, acts: &mut Vec<Act>) {
        for press in &presses {
            self.press(*press, true, acts);
        }
        let again = again.map(|act| (act, now + FIRST));
        self.held.push(Held { by, presses, again });
    }

    fn let_go(&mut self, by: (usize, usize), acts: &mut Vec<Act>) {
        while let Some(at) = self.held.iter().position(|held| held.by == by) {
            for press in self.held.remove(at).presses.into_iter().rev() {
                self.press(press, false, acts);
            }
        }
    }

    fn keys(&mut self, by: (usize, usize), mods: u8, key: u8, now: Instant, acts: &mut Vec<Act>) {
        let mut presses: Vec<_> = (0..4)
            .filter(|bit| mods >> bit & 1 == 1)
            .map(|bit| Press::Key(HOLDERS + bit))
            .collect();
        // Closing a window over and over is never what someone wants.
        let again = (mods == 0 && (1..HOLDERS).contains(&key)).then_some(Act::Press(Press::Key(key), true));
        if key != 0 {
            presses.push(Press::Key(key));
        }
        self.hold(by, presses, again, now, acts);
    }

    fn begin(&mut self, spot: usize, action: &Action, map: &Map, now: Instant, acts: &mut Vec<Act>) {
        let by = (spot, 0);
        match action {
            Action::Key { mods, key } => self.keys(by, *mods, *key, now, acts),
            Action::Ready { id } => match ready::find(id).map(|(.., does)| *does) {
                Some(Does::Hold(press, repeats)) => {
                    let again = repeats.then_some(Act::Press(press, true));
                    self.hold(by, vec![press], again, now, acts);
                }
                Some(Does::Double(press)) => {
                    for down in [true, false, true, false] {
                        self.press(press, down, acts);
                    }
                }
                Some(Does::Tap(mods, key)) => {
                    self.keys(by, mods, key, now, acts);
                    self.let_go(by, acts);
                }
                Some(Does::Wheel(by_one)) => {
                    acts.push(Act::Wheel(by_one));
                    self.hold(by, vec![], Some(Act::Wheel(by_one)), now, acts);
                }
                Some(Does::Lock) => acts.push(Act::Lock),
                None => {}
            },
            Action::Open { path } => acts.push(Act::Open(path.clone())),
            Action::Off => acts.push(Act::Off),
            Action::Macro { id } => {
                if let Some(at) = self.playing.iter().position(|one| one.by == spot) {
                    if self.playing[at].mode == Mode::Toggle {
                        self.stop(at, acts);
                    }
                } else if let Some(one) = map.macro_of(id).filter(|one| !one.events.is_empty()) {
                    self.playing.push(Playing {
                        by: spot,
                        events: one.events.clone(),
                        mode: one.mode,
                        left: one.repeat.max(1),
                        at: 0,
                        next: now,
                        down: Vec::new(),
                    });
                }
            }
            Action::Pointer { .. } | Action::Scroll { .. } | Action::Arrows | Action::Letters => {}
        }
    }

    fn stop(&mut self, at: usize, acts: &mut Vec<Act>) {
        for press in self.playing.remove(at).down.into_iter().rev() {
            self.press(press, false, acts);
        }
    }

    fn play(&mut self, now: Instant, acts: &mut Vec<Act>) {
        let mut at = 0;
        while at < self.playing.len() {
            let one = &mut self.playing[at];
            if one.next > now {
                at += 1;
                continue;
            }
            let step = one.events[one.at];
            // It does not run to catch up after a long silence.
            one.next = one.next.max(now - NEXT) + Duration::from_millis(step.delay.max(1).into());
            one.at += 1;
            let mut over = false;
            if one.at == one.events.len() {
                one.at = 0;
                if one.mode == Mode::Times {
                    one.left -= 1;
                    over = one.left == 0;
                }
            }
            let press = Press::Key(step.key);
            let known = one.down.iter().position(|down| *down == press);
            match (step.down, known) {
                (true, None) => one.down.push(press),
                (false, Some(place)) => _ = one.down.remove(place),
                // The same again would never be let go.
                _ => {
                    if over {
                        self.stop(at, acts);
                    }
                    continue;
                }
            }
            self.press(press, step.down, acts);
            if over {
                self.stop(at, acts);
            }
        }
    }

    fn stick(&mut self, spot: usize, action: Option<&Action>, at: [f32; 2], (time, now): (f32, Instant), acts: &mut Vec<Act>) {
        let [x, y] = push(at);
        match action {
            Some(Action::Pointer { speed }) => {
                let far = STICK_SPEED[0] * factor(*speed) * time;
                self.motion = [self.motion[0] + x * far, self.motion[1] + y * far];
            }
            Some(Action::Scroll { speed }) => self.wheel -= y * STICK_SPEED[1] * factor(*speed) * time,
            _ => {}
        }
        let keys = match action {
            Some(Action::Arrows) => Some(ARROWS),
            Some(Action::Letters) => Some(LETTERS),
            _ => None,
        };
        for (side, value) in [at[0], at[1], -at[0], -at[1]].into_iter().enumerate() {
            let by = (spot, side);
            let on = self.held.iter().any(|held| held.by == by);
            match keys {
                Some(keys) if !on && value > KEY_DOWN => self.keys(by, 0, keys[side], now, acts),
                Some(_) if on && value > KEY_UP => {}
                _ if on => self.let_go(by, acts),
                _ => {}
            }
        }
    }

    fn touch(&mut self, action: &Action, before: &Input, input: &Input) {
        let gone = |finger: usize| {
            let (from, to) = (before.fingers[finger]?, input.fingers[finger]?);
            Some([0, 1].map(|axis| to[axis] as f32 - from[axis] as f32))
        };
        let Some([x, y]) = gone(0).or_else(|| gone(1)) else { return };
        let two = input.fingers.iter().all(Option::is_some);
        match action {
            Action::Pointer { speed } if !two => {
                let far = TOUCH_SPEED[0] * factor(*speed);
                self.motion = [self.motion[0] + x * far, self.motion[1] + y * far];
            }
            // The page follows the finger, as on the touchpad of a notebook.
            Action::Pointer { .. } => self.wheel += y * TOUCH_SPEED[1],
            Action::Scroll { speed } => self.wheel += y * TOUCH_SPEED[1] * factor(*speed),
            _ => {}
        }
    }

    /// One message of the controller. Without a map, everything that was down is let go.
    pub fn step(&mut self, map: Option<&Map>, input: &Input, now: Instant) -> Vec<Act> {
        let (before, then) = self.last.replace((*input, now)).unwrap_or((*input, now));
        let Some(map) = map.filter(|map| !map.spots.is_empty()) else {
            return self.release();
        };
        let mut acts = Vec::new();
        let time = now.duration_since(then).as_secs_f32().min(LONGEST);
        let holding = input.buttons >> HOLDER & 1 == 1;
        let action = |spot: usize| {
            let spot = map.of(spot).filter(|spot| holding || spot.when == When::Always);
            spot.map(|spot| &spot.action)
        };
        for button in (0..BUTTONS.len()).filter(|button| *button != HOLDER) {
            let [was, is] = [before.buttons, input.buttons].map(|buttons| buttons >> button & 1 == 1);
            if is && !was {
                if let Some(action) = action(button) {
                    self.begin(button, action, map, now, &mut acts);
                }
            } else if was && !is {
                self.let_go((button, 0), &mut acts);
                let held = |one: &Playing| one.by == button && one.mode == Mode::Hold;
                if let Some(at) = self.playing.iter().position(held) {
                    self.stop(at, &mut acts);
                }
            }
        }
        for (side, spot) in STICKS.into_iter().enumerate() {
            self.stick(spot, action(spot), place(input.sticks[side]), (time, now), &mut acts);
        }
        if let Some(action) = action(TOUCH) {
            self.touch(action, &before, input);
        }
        for held in &mut self.held {
            if let Some((act, next)) = held.again.as_mut().filter(|(_, next)| *next <= now) {
                acts.push(act.clone());
                *next = now + NEXT;
            }
        }
        self.play(now, &mut acts);

        let whole = self.motion.map(f32::trunc);
        if whole != [0.0; 2] {
            self.motion = [self.motion[0] - whole[0], self.motion[1] - whole[1]];
            acts.push(Act::Move(whole[0] as i32, whole[1] as i32));
        }
        let notches = (self.wheel / NOTCH).trunc() * NOTCH;
        if notches != 0.0 {
            self.wheel -= notches;
            acts.push(Act::Wheel(notches as i32));
        }
        acts
    }

    /// Nothing stays down.
    pub fn release(&mut self) -> Vec<Act> {
        (self.motion, self.wheel) = ([0.0; 2], 0.0);
        self.held.clear();
        self.playing.clear();
        let mut acts = Vec::new();
        while let Some(press) = self.down.last().copied() {
            self.press(press, false, &mut acts);
        }
        acts
    }
}
