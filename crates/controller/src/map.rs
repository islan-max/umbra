//! What each part of the controller does in the computer. Kept in the computer: the controller has no
//! memory for it.
use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use umbra_core::{Mode, Step};

use crate::protocol::BUTTONS;

/// Holding this one is what lets the others work, so it has no function of its own.
pub const HOLDER: usize = 16;
pub const STICKS: [usize; 2] = [18, 19];
pub const TOUCH: usize = 20;
/// The buttons, and then what moves.
pub const SPOTS: usize = 21;

pub fn name(spot: usize) -> &'static str {
    match spot {
        18 => "left-stick",
        19 => "right-stick",
        TOUCH => "touch",
        button => BUTTONS[button],
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum When {
    Always,
    /// Only with the button of the middle down, so games are left alone.
    #[default]
    Held,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Action {
    /// Ctrl, Shift, Alt and Win, one bit each, and the number of a key in the USB standard.
    Key {
        mods: u8,
        key: u8,
    },
    /// One of `ready::ALL`.
    Ready {
        id: String,
    },
    Open {
        path: PathBuf,
    },
    Macro {
        id: String,
    },
    /// Turns the controller off.
    Off,
    /// These are for the sticks and the touchpad. The speed goes from 0 to 100.
    Pointer {
        speed: u8,
    },
    Scroll {
        speed: u8,
    },
    Arrows,
    Letters,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Spot {
    pub when: When,
    pub action: Action,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Macro {
    pub id: String,
    pub name: String,
    pub mode: Mode,
    pub repeat: u32,
    pub events: Vec<Step>,
}

/// What is not here works as it always did.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Map {
    pub spots: BTreeMap<String, Spot>,
    pub macros: Vec<Macro>,
}

impl Map {
    pub fn of(&self, spot: usize) -> Option<&Spot> {
        self.spots.get(name(spot))
    }

    /// `None` leaves it as it came.
    pub fn set(&mut self, spot: usize, does: Option<Spot>) {
        match does {
            Some(does) => _ = self.spots.insert(name(spot).into(), does),
            None => _ = self.spots.remove(name(spot)),
        }
    }

    pub fn macro_of(&self, id: &str) -> Option<&Macro> {
        self.macros.iter().find(|one| one.id == id)
    }
}
