//! Blasting charges: placed like a torch, and gone two seconds later with
//! everything around them.

use oxel_tiles::glam::DVec2;
use oxel_tiles::{Body, Kind, Noise as Dice, TilePos};
use serde::{Deserialize, Serialize};

use crate::game::{Drop, Mine, Noise};

/// How many ticks a fuse burns.
pub const FUSE: u32 = 120;
/// How far a blast breaks the ground, in tiles.
pub const BLAST: f64 = 4.5;
/// The hardest tier that it breaks.
const TIER: u32 = 1;
/// How far it is felt, in tiles, and how hard it pushes from close by.
const FELT: f64 = 9.0;
const PUSH: f64 = 34.0;
/// How many ticks after a blast the charges in it follow.
const CHAIN: u32 = 7;

/// A charge that is about to go off.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Charge {
    /// The tile it hangs or stands in.
    pub at: TilePos,
    /// Ticks until it goes off.
    pub left: u32,
}

impl Mine {
    /// Places a charge under the pointer and lights it.
    pub(crate) fn light(&mut self) {
        let spot = self.spot();
        let spot = spot.filter(|&at| self.charges.iter().all(|charge| charge.at != at));
        let lit = spot.filter(|_| self.hold.take(self.charge, 1).is_ok());
        if let Some(at) = lit {
            self.charges.push(Charge { at, left: FUSE });
            self.say(Noise::Place, at.center(), Kind::AIR);
        } else {
            self.say(Noise::Refuse, self.body.pos, Kind::AIR);
        }
    }

    /// Burns the fuses down.
    pub(crate) fn run_charges(&mut self, tick: u64) {
        for charge in &mut self.charges {
            charge.left = charge.left.saturating_sub(1);
        }
        let (now, later) = std::mem::take(&mut self.charges)
            .into_iter()
            .partition(|charge| charge.left == 0);
        self.charges = later;
        for charge in now {
            self.blow(charge.at, tick);
        }
    }

    fn blow(&mut self, at: TilePos, tick: u64) {
        let middle = at.center();
        let dice = Dice::new(tick);
        let far = BLAST.ceil() as i32;
        for (y, x) in (-far..=far).flat_map(|y| (-far..=far).map(move |x| (y, x))) {
            let pos = at.offset(x, y);
            let away = pos.center().distance(middle);
            // The edge is a little ragged.
            if away > BLAST - 0.7 * dice.unit(pos.x, pos.y) || self.holds_up(pos) {
                continue;
            }
            let kind = self.grid.get(pos).map_or(Kind::AIR, |cell| cell.front);
            if kind == Kind::AIR || self.tiles.get(kind).tier > TIER {
                continue;
            }
            self.grid.set_front(pos, Kind::AIR);
            if let Some(item) = self.piece(kind) {
                let mut body = Body::standing(pos.center(), DVec2::splat(0.5));
                let way = (pos.center() - middle).normalize_or(DVec2::NEG_Y);
                let speed = 6.0 + 8.0 * dice.fork(1).unit(pos.x, pos.y);
                body.vel = way * speed - DVec2::new(0.0, 5.0);
                self.drops.push(Drop { item, body });
            }
        }
        for charge in &mut self.charges {
            if charge.at.center().distance(middle) <= BLAST {
                charge.left = charge.left.min(CHAIN);
            }
        }
        let way = self.body.pos - middle;
        let away = way.length();
        if away < FELT && self.base.riding.is_none() {
            self.body.vel += way.normalize_or(DVec2::NEG_Y) * PUSH * (1.0 - away / FELT);
        }
        self.say(Noise::Blast, middle, Kind::AIR);
    }
}
