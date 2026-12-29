//! The rules of Overburden: a world in layers, a robot, and its tools.
//!
//! Nothing here knows about a window, a GPU or sound. The binary draws a
//! [`game::Mine`] and plays its events.

pub mod base;
mod camp;
pub mod game;
mod grass;
pub mod items;
pub mod lift;
pub mod map;
pub mod world;
