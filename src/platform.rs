//! Platforms: thin floors that the robot walks on, jumps up through and drops
//! through. Conveyors, ducts, loaders, hatches and elevators go through them too.
//!
//! They are tiles, and the engine moves bodies over them. Tools and blasts leave
//! them alone. Only the wrench takes them up, or the other button with some in
//! hand.

use oxel_tiles::{Kind, TilePos};

use crate::belts::{FAST, SPAN, Stroke, on};
use crate::game::{Mine, Noise};

impl Mine {
    /// Whether there is a platform on a tile.
    pub fn has_platform(&self, pos: TilePos) -> bool {
        self.grid
            .get(pos)
            .is_some_and(|cell| cell.front == self.platform.1)
    }

    /// Whether conveyors, ducts and what else is small can go on a tile, as far as
    /// the ground is concerned.
    pub(crate) fn lets_through(&self, pos: TilePos) -> bool {
        self.grid.get(pos).is_some() && !self.grid.solid(&self.tiles, pos)
    }

    /// Whether a platform can go on a tile. What is small there stays.
    fn takes_platform(&self, pos: TilePos) -> bool {
        let stations = &self.base.stations;
        let large = on(stations, pos).is_some_and(|i| !stations[i].machine.is_small());
        let empty = |front| front == Kind::AIR;
        !large && (self.grid.get(pos)).is_some_and(|cell| empty(cell.front))
    }

    /// Where the platform in hand would go, and whether it can. Along a line that
    /// has begun that is always in the same row.
    pub fn platform_spot(&self) -> Option<(TilePos, bool)> {
        let mut pos = self.touched()?;
        if let Stroke::Floor(last) = self.stroke {
            pos.y = last.y;
        }
        Some((pos, self.takes_platform(pos)))
    }

    /// Lays one if there is one in the hold.
    fn put_platform(&mut self, pos: TilePos) -> bool {
        let (item, kind) = self.platform;
        let laid = self.takes_platform(pos) && self.hold.take(item, 1).is_ok();
        if laid {
            self.grid.set_front(pos, kind);
            self.say(Noise::Place, pos.center(), Kind::AIR);
        }
        laid
    }

    /// Begins a floor where the pointer is. From a wall it goes on into the open.
    pub(crate) fn begin_floor(&mut self) {
        let spot = self.touched();
        if !spot.is_some_and(|pos| self.has_platform(pos) || self.put_platform(pos)) {
            self.say(Noise::Refuse, self.body.pos, Kind::AIR);
        }
        let left = self.hold.count(self.platform.0) > 0;
        self.stroke = match spot {
            Some(from) if left => Stroke::Floor(from),
            _ => Stroke::Spent,
        };
    }

    /// Goes on with it along its row, past whatever is in the way.
    pub(crate) fn draw_floor(&mut self, mut last: TilePos) {
        let far = self.aim.offset().clamp_length_max(SPAN);
        let to = TilePos::at(self.body.pos + far).x;
        for _ in 0..FAST {
            if last.x == to {
                break;
            }
            let pos = last.offset((to - last.x).signum(), 0);
            if self.takes_platform(pos) && !self.put_platform(pos) {
                // None left.
                self.stroke = Stroke::Spent;
                self.say(Noise::Refuse, self.body.pos, Kind::AIR);
                return;
            }
            last = pos;
        }
        self.stroke = Stroke::Floor(last);
    }

    /// Takes the platform on a tile up, unless a machine stands on it. Returns
    /// whether it did.
    pub(crate) fn take_platform(&mut self, pos: TilePos) -> bool {
        let loose = self.has_platform(pos) && !self.holds_up(pos);
        if loose {
            self.grid.set_front(pos, Kind::AIR);
            self.give(self.platform.0);
        }
        loose
    }

    /// The platforms in one piece with that on a tile, from the left.
    pub fn floor_of(&self, pos: TilePos) -> Vec<TilePos> {
        let row = |step: i32| {
            let tiles = (0..).map(move |x| pos.offset(x * step, 0));
            tiles.take_while(|&pos| self.has_platform(pos))
        };
        let mut all: Vec<_> = row(-1).skip(1).collect();
        all.reverse();
        all.extend(row(1));
        all
    }
}
