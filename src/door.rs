//! Doors. They open by themselves when the robot comes and close behind it. They keep
//! nothing in or out, so they are never in the way.

use oxel_tiles::Kind;

use crate::base::{Machine, Station};
use crate::game::{Mine, Noise};

/// How many ticks a door takes to open.
pub const OPEN: u32 = 14;
/// How near the robot opens it, in tiles.
const NEAR: f64 = 2.6;

impl Station {
    /// How far a door is open, from 0 to 1.
    pub fn open(&self) -> f64 {
        f64::from(self.done.min(OPEN)) / f64::from(OPEN)
    }
}

impl Mine {
    /// Opens the doors that the robot is at and closes the others.
    pub(crate) fn run_doors(&mut self) {
        let (body, landing) = (self.body.pos, self.landing());
        let mut heard = Vec::new();
        let doors = self.base.stations.iter_mut();
        for door in doors.filter(|station| station.machine == Machine::Door) {
            let away = (door.middle() - body).abs();
            let near = away.x < NEAR && away.y < NEAR && !landing;
            let noise = match door.done {
                0 if near => Some(Noise::Open),
                OPEN if !near => Some(Noise::Close),
                _ => None,
            };
            heard.extend(noise.map(|noise| (noise, door.middle())));
            door.done = if near {
                (door.done + 1).min(OPEN)
            } else {
                door.done.saturating_sub(1)
            };
        }
        for (noise, at) in heard {
            self.say(noise, at, Kind::AIR);
        }
    }
}
