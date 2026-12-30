//! What reaches the computer for each thing the hands do.
use std::time::{Duration, Instant};

use umbra_controller::hands::Press::{Key, Media};
use umbra_controller::hands::{Act, Hands};
use umbra_controller::map::{Action, Macro, Map, STICKS, Spot, TOUCH, When};
use umbra_controller::protocol::{CROSS, Input, SQUARE};
use umbra_controller::ready;
use umbra_core::{Mode, Step};

const PS: u32 = 1 << 16;

struct Test {
    hands: Hands,
    map: Map,
    now: Instant,
}

impl Test {
    fn new(spots: &[(usize, When, Action)]) -> Self {
        let mut map = Map::default();
        for (spot, when, action) in spots.iter().cloned() {
            map.set(spot, Some(Spot { when, action }));
        }
        let mut test = Self {
            hands: Hands::default(),
            map,
            now: Instant::now(),
        };
        test.after(0, Input::default());
        test
    }

    fn after(&mut self, ms: u64, input: Input) -> Vec<Act> {
        self.now += Duration::from_millis(ms);
        self.hands.step(Some(&self.map), &input, self.now)
    }

    fn buttons(&mut self, ms: u64, buttons: u32) -> Vec<Act> {
        self.after(
            ms,
            Input {
                buttons,
                ..Default::default()
            },
        )
    }
}

fn down(key: u8) -> Act {
    Act::Press(Key(key), true)
}

fn up(key: u8) -> Act {
    Act::Press(Key(key), false)
}

fn ready(id: &str) -> Action {
    Action::Ready { id: id.into() }
}

#[test]
fn a_combination_goes_in_order_and_back() {
    let mut test = Test::new(&[(5, When::Always, Action::Key { mods: 0b0011, key: 6 })]);
    test.buttons(5, 0);
    assert_eq!(test.buttons(5, CROSS), [down(0xE0), down(0xE1), down(6)]);
    assert!(test.buttons(2000, CROSS).is_empty()); // combinations do not repeat
    assert_eq!(test.buttons(5, 0), [up(6), up(0xE1), up(0xE0)]);
}

#[test]
fn with_the_middle_button_games_are_left_alone() {
    let mut test = Test::new(&[(5, When::Held, ready("screenshot"))]);
    test.buttons(5, 0);
    assert!(test.buttons(5, CROSS).is_empty());
    assert!(test.buttons(5, CROSS | PS).is_empty()); // the middle one has to come first
    test.buttons(5, PS);
    let whole = [down(0xE3), down(0x46), up(0x46), up(0xE3)];
    assert_eq!(test.buttons(5, CROSS | PS), whole);
    assert!(test.buttons(5, 0).is_empty());
}

#[test]
fn a_key_held_repeats_and_two_buttons_share_it() {
    let key = Action::Key { mods: 0, key: 4 };
    let mut test = Test::new(&[(4, When::Always, key.clone()), (5, When::Always, key)]);
    test.buttons(5, 0);
    assert_eq!(test.buttons(5, CROSS), [down(4)]);
    assert!(test.buttons(300, CROSS).is_empty());
    assert_eq!(test.buttons(110, CROSS), [down(4)]);
    assert!(test.buttons(5, CROSS | SQUARE).is_empty());
    assert!(test.buttons(5, SQUARE).is_empty());
    assert_eq!(test.buttons(5, 0), [up(4)]);
}

#[test]
fn nothing_stays_down() {
    let step = |key, down| Step { key, down, delay: 10 };
    let mut test = Test::new(&[
        (4, When::Always, Action::Macro { id: "m".into() }),
        (5, When::Always, Action::Key { mods: 1, key: 4 }),
    ]);
    test.map.macros = vec![Macro {
        id: "m".into(),
        name: "Presa".into(),
        mode: Mode::Toggle,
        repeat: 1,
        events: vec![step(9, true)],
    }];
    test.buttons(5, 0);
    assert_eq!(test.buttons(5, CROSS | SQUARE).len(), 3);
    let mut left = test.hands.release();
    left.sort_by_key(|act| format!("{act:?}"));
    assert_eq!(left, [up(224), up(4), up(9)]);
    assert!(test.hands.release().is_empty());
    assert!(test.buttons(5, CROSS | SQUARE).is_empty());
}

#[test]
fn macros_play_with_their_rhythm() {
    let play = |mode, repeat| {
        let mut test = Test::new(&[(5, When::Always, Action::Macro { id: "m".into() })]);
        let step = |down, delay| Step { key: 9, down, delay };
        test.map.macros = vec![Macro {
            id: "m".into(),
            name: "Passo".into(),
            mode,
            repeat,
            events: vec![step(true, 20), step(false, 30)],
        }];
        test.buttons(5, 0);
        test
    };
    let mut twice = play(Mode::Times, 2);
    assert_eq!(twice.buttons(5, CROSS), [down(9)]);
    assert!(twice.buttons(10, 0).is_empty()); // it goes on without the finger
    assert_eq!(twice.buttons(10, 0), [up(9)]);
    assert_eq!(twice.buttons(30, 0), [down(9)]);
    assert_eq!(twice.buttons(20, 0), [up(9)]);
    assert!(twice.buttons(200, 0).is_empty());

    let mut held = play(Mode::Hold, 1);
    held.buttons(5, CROSS);
    assert_eq!(held.buttons(5, 0), [up(9)]);
    assert!(held.buttons(100, 0).is_empty());

    let mut toggle = play(Mode::Toggle, 1);
    toggle.buttons(5, CROSS);
    toggle.buttons(20, 0);
    assert_eq!(toggle.buttons(30, 0), [down(9)]);
    assert_eq!(toggle.buttons(5, CROSS), [up(9)]);
    assert!(toggle.buttons(100, 0).is_empty());
}

#[test]
fn a_stick_moves_the_pointer_and_presses_arrows() {
    let mut test = Test::new(&[
        (STICKS[0], When::Always, Action::Pointer { speed: 50 }),
        (STICKS[1], When::Always, Action::Arrows),
    ]);
    test.after(5, Input::default());
    let sticks = |left, right| Input {
        sticks: [left, right],
        ..Default::default()
    };
    assert!(test.after(5, sticks([136, 124], [128; 2])).is_empty()); // loose
    let moved: i32 = (0..100)
        .flat_map(|_| test.after(10, sticks([255, 128], [128; 2])))
        .map(|act| match act {
            Act::Move(x, 0) => x,
            other => panic!("{other:?}"),
        })
        .sum();
    assert!((1398..=1400).contains(&moved), "{moved}");
    assert_eq!(test.after(5, sticks([128; 2], [128, 0])), [down(0x52)]);
    assert!(test.after(5, sticks([128; 2], [128, 72])).is_empty()); // still past 0.4
    assert_eq!(test.after(5, sticks([128; 2], [128; 2])), [up(0x52)]);
}

#[test]
fn the_touchpad_moves_with_one_finger_and_scrolls_with_two() {
    let mut test = Test::new(&[(TOUCH, When::Always, Action::Pointer { speed: 50 })]);
    let fingers = |fingers| Input {
        fingers,
        ..Default::default()
    };
    test.after(5, Input::default());
    assert!(test.after(5, fingers([Some([500, 500]), None])).is_empty());
    assert_eq!(test.after(5, fingers([Some([510, 490]), None])), [Act::Move(8, -8)]);
    assert!(test.after(5, fingers([Some([510, 490]), Some([900, 490])])).is_empty());
    let both = [Some([510, 620]), Some([900, 620])];
    assert_eq!(test.after(5, fingers(both)), [Act::Wheel(120)]);
    test.after(5, Input::default());
    assert!(test.after(5, fingers([Some([100, 100]), None])).is_empty()); // a new touch does not jump
}

#[test]
fn the_wheel_and_the_volume_repeat() {
    let mut test = Test::new(&[(4, When::Always, ready("volume_up")), (5, When::Always, ready("scroll_down"))]);
    test.buttons(5, 0);
    assert_eq!(test.buttons(5, SQUARE), [Act::Press(Media(0xAF), true)]);
    assert_eq!(test.buttons(400, SQUARE), [Act::Press(Media(0xAF), true)]);
    assert_eq!(test.buttons(5, CROSS), [Act::Press(Media(0xAF), false), Act::Wheel(-120)]);
    assert_eq!(test.buttons(400, CROSS), [Act::Wheel(-120)]);
    assert!(test.buttons(400, 0).is_empty());
}

#[test]
fn every_ready_function_has_a_name_of_its_own() {
    let all: Vec<_> = [ready::MOUSE, ready::MEDIA, ready::WINDOWS].concat();
    for (id, ..) in &all {
        assert_eq!(all.iter().filter(|(other, ..)| other == id).count(), 1);
        assert!(ready::find(id).is_some());
    }
}
