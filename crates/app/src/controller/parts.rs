//! The controller of the screen moving with the one in the hands.
use egui::Color32;
use umbra_controller::State;
use umbra_controller::protocol::BUTTONS;
use umbra_gfx::{Lean, Look, Model, Tint};

/// The parts of each of `BUTTONS`: the button itself, and then what is printed on it.
const PARTS: [&[&str]; BUTTONS.len()] = [
    &["dpad_up"],
    &["dpad_right"],
    &["dpad_down"],
    &["dpad_left"],
    &["button_x", "symbol_x"],
    &["button_a", "symbol_a"],
    &["button_b", "symbol_b"],
    &["button_y", "symbol_y"],
    &["bumper_left", "relief_bumper_left"],
    &["bumper_right", "relief_bumper_right"],
    &["trigger_left", "relief_trigger_left"],
    &["trigger_right", "relief_trigger_right"],
    &["button_share"],
    &["button_options"],
    &["stick_left"],
    &["stick_right"],
    &["button_ps"],
    &["touchpad", "light_pad", "dots"],
];
const TRIGGERS: [usize; 2] = [10, 11];
const STICKS: [usize; 2] = [14, 15];
const TOUCHPAD: usize = 17;
/// What else has to answer before a button counts as tested.
const ALSO: [(usize, &str); 6] = [
    (10, "l2-travel"),
    (11, "r2-travel"),
    (14, "left-stick"),
    (15, "right-stick"),
    (17, "touch"),
    (17, "two-fingers"),
];

/// How far a pressed button goes down, in centimeters.
const DEPTH: f32 = 0.13;
/// The furthest a stick leans and a trigger turns, in radians.
const STICK: f32 = 0.24;
const TRIGGER: f32 = 0.32;
/// A stick turns around a point this far under its top, and a trigger around its upper edge.
const STEM: f32 = 2.2;
const HINGE: [f32; 2] = [0.2, 0.6];
/// How much the controller leans to show the triggers without hiding the buttons.
const TILT: [f32; 2] = [1.2, 0.16];

/// From -1 to 1, to the right and down.
pub fn place([x, y]: [u8; 2]) -> [f32; 2] {
    [x, y].map(|v| ((v as f32 - 128.0) / 127.0).max(-1.0))
}

pub fn tilt(triggers: [f32; 2]) -> [f32; 3] {
    let [left, right] = triggers;
    [TILT[0] * left.max(right), TILT[1] * (right - left), 0.0]
}

/// The buttons that have nothing else to test.
pub fn tested(state: &State) -> [bool; BUTTONS.len()] {
    std::array::from_fn(|button| {
        let missing = |name: &str| state.missing.contains(&name);
        state.check.is_some() && !missing(BUTTONS[button]) && !ALSO.iter().any(|(of, name)| *of == button && missing(name))
    })
}

fn part(model: &Model, name: &str) -> usize {
    model.part(name).unwrap_or_else(|| panic!("controller.glb: {name}"))
}

/// The button of a part, if it is of one.
pub fn button(model: &Model, part: usize) -> Option<usize> {
    PARTS
        .iter()
        .position(|names| names.iter().any(|name| self::part(model, name) == part))
}

/// The middle of the top of a button.
pub fn top(model: &Model, button: usize) -> [f32; 3] {
    let [low, high] = model.corners(part(model, PARTS[button][0]));
    [(low[0] + high[0]) / 2.0, high[1], (low[2] + high[2]) / 2.0]
}

/// How green a button is after it is tested. The touchpad is large: the same green would hide the rest.
pub fn green(button: usize) -> f32 {
    if button == TOUCHPAD { 0.18 } else { 0.42 }
}

/// `down` is how far each button is on the way to pressed, from 0 to 1, and `marks` the color and how much
/// of it each one has while nobody touches it.
pub fn look(
    model: &Model,
    state: &State,
    down: [f32; BUTTONS.len()],
    marks: (Color32, [f32; BUTTONS.len()]),
    triggers: [f32; 2],
    accent: Color32,
) -> Look {
    let mut look = Look {
        tilt: tilt(triggers),
        ..Default::default()
    };
    let part = |name| part(model, name);
    let rgb = |color: Color32| [color.r(), color.g(), color.b()];
    if state.connected {
        for name in ["light", "light_pad"] {
            let color = state.shown.color;
            look.tints.push(Tint {
                part: part(name),
                color,
                amount: 1.0,
            });
        }
    }
    for (button, names) in PARTS.iter().enumerate() {
        let trigger = TRIGGERS.iter().position(|of| *of == button);
        let stick = STICKS.iter().position(|of| *of == button);
        let at = stick.map_or([0.0; 2], |side| place(state.input.sticks[side]));
        let lit = match (trigger, stick) {
            (Some(side), _) => triggers[side],
            (_, Some(_)) => down[button].max(at[0].hypot(at[1]).min(1.0) * 0.45),
            _ => down[button],
        };
        let (mark, amount) = (marks.0, marks.1[button]);
        let (color, amount) = if lit > 0.02 && (mark != accent || lit > amount) {
            (accent, lit)
        } else {
            (mark, amount)
        };
        if amount > 0.0 {
            let color = rgb(color);
            look.tints.push(Tint {
                part: part(names[0]),
                color,
                amount,
            });
        }
        for name in names.iter() {
            let part = part(name);
            if let Some(side) = trigger {
                let [low, high] = model.corners(self::part(model, names[0]));
                let middle = (low[0] + high[0]) / 2.0;
                look.leans.push(Lean {
                    part,
                    pivot: [middle, high[1] - HINGE[0], high[2] - HINGE[1]],
                    by: [-TRIGGER * triggers[side], 0.0, 0.0],
                });
            } else if down[button] > 0.0 {
                look.sunk.push((part, DEPTH * down[button]));
            }
            if stick.is_some() {
                let [low, high] = model.corners(part);
                let pivot = [(low[0] + high[0]) / 2.0, high[1] - STEM, (low[2] + high[2]) / 2.0];
                let by = [at[1] * STICK, 0.0, -at[0] * STICK];
                look.leans.push(Lean { part, pivot, by });
            }
        }
    }
    look
}
