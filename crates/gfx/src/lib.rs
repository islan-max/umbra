//! The devices in 3D. The camera and the clicks are worked out by the processor;
//! the graphics card only draws, and only when the picture changes.
mod model;
mod scene;
mod view;

pub use model::Model;
pub use scene::{Lean, Look, Scene, Tint};
pub use view::{Camera, View, narrowed};
