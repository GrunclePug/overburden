//! The rules of Overburden: a world in layers, a robot, and its tools.
//!
//! Nothing here knows about a window, a GPU or sound. The binary draws a
//! [`game::Mine`] and plays its events.

pub mod base;
pub mod belts;
pub mod blast;
pub mod blocks;
mod camp;
pub mod door;
pub mod flow;
pub mod game;
mod grass;
pub mod hatch;
pub mod heads;
pub mod items;
pub mod lift;
pub mod map;
pub mod node;
pub mod platform;
pub mod research;
pub mod rig;
pub mod setup;
pub mod stores;
pub mod trouble;
mod upgrade;
pub mod world;
pub mod wrench;
