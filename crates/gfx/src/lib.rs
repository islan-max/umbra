//! The devices in 3D. The camera and the clicks are worked out by the processor;
//! the graphics card only draws, and only when the picture changes.
pub mod desk;
mod model;
mod scene;
pub mod view;

pub use desk::Desk;
pub use model::{Model, crossing};
pub use scene::{Lean, Look, Scene, Tint};
pub use view::{Camera, View, narrowed};
