//! What a macro is made of, for every device that plays one.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Times,
    Toggle,
    Hold,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Step {
    /// The number of the key in the USB standard, or from 0xF1 to 0xF5 for a click.
    pub key: u8,
    pub down: bool,
    /// Pause after it, in milliseconds.
    pub delay: u32,
}
