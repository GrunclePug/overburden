//! Better conveyors and loaders, which take the place of what is there already. Nothing
//! else about it changes, and the old ones go back to the robot.

use oxel_core::InputFrame;
use oxel_inventory::ItemId;
use oxel_tiles::{Kind, Lane, TilePos, Way};

use crate::base::Machine;
use crate::belts::{FAST, Laid, Stroke, on, walk};
use crate::game::{Act, Held, KIT, Mine, Noise};
use crate::wrench::Part;

impl Mine {
    /// Whether what is in hand is a better one of what is there.
    fn betters(&self, part: Part) -> bool {
        match (KIT[self.held].1, self.kit_of(part)) {
            (Held::Belt(new), Held::Belt(old)) => new > old,
            (Held::Machine(new), Held::Machine(old)) => {
                (new, old) == (Machine::SteelLoader, Machine::Loader)
            }
            _ => false,
        }
    }

    /// What would become better by a click on what the player points at: only that, or
    /// if it is to be the `whole` line, all that belongs to it.
    pub(crate) fn betterable(&self, whole: bool) -> Vec<Part> {
        let held = KIT[self.held].1;
        let parts = self.touched().map(|pos| self.parts(pos));
        let like = parts.into_iter().flatten();
        let like: Vec<Part> = like
            .filter(|&part| self.kit_of(part).is_like(held))
            .collect();
        let better = like.iter().copied().find(|&part| self.betters(part));
        if !whole {
            return better.into_iter().collect();
        }
        let line = better.or(like.first().copied());
        let line = line.map(|part| self.line_of(part));
        let line = line.into_iter().flatten();
        line.filter(|&part| self.betters(part)).collect()
    }

    /// Puts what is in hand in the place of something that isn't as good. Returns
    /// `false` if the hold has no more of it.
    fn better(&mut self, part: Part) -> bool {
        let new = self.item_of(self.held);
        let old = KIT.iter().position(|kit| kit.1 == self.kit_of(part));
        let old = old.and_then(|index| self.item_of(index));
        let (Some(new), Some(old)) = (new, old) else {
            return false;
        };
        if self.hold.take(new, 1).is_err() {
            return false;
        }
        match (part, KIT[self.held].1) {
            (Part::Belt { pos, upright }, Held::Belt(grade)) => {
                self.base.belts.set_grade(pos, upright, grade);
            }
            (Part::Station(index), Held::Machine(machine)) => {
                self.base.stations[index].machine = machine;
            }
            _ => {}
        }
        self.give(old);
        true
    }

    /// Makes the conveyor on a tile better that runs along `upright`, if the one in hand
    /// is. Returns the grade that it had then, or an error if there is none left.
    pub(crate) fn raise(&mut self, pos: TilePos, upright: bool) -> Result<Option<u8>, ()> {
        let along = |lane: &&Lane<ItemId>| !lane.splits && lane.way.upright() == upright;
        let was = self.base.belts.lanes(pos).find(along);
        let was = was.map(|lane| lane.grade);
        let part = Part::Belt { pos, upright };
        let Some(was) = was.filter(|_| self.betters(part)) else {
            return Ok(None);
        };
        self.better(part).then_some(Some(was)).ok_or(())
    }

    /// Begins to put better ones in the place of what the player points at. With
    /// [`Act::Whole`] held that is the whole line at once, if there are enough of them.
    /// Returns whether there was anything to do.
    pub(crate) fn begin_better(&mut self, input: &InputFrame<Act>) -> bool {
        let whole = input.held(Act::Whole);
        let parts = self.betterable(whole);
        let Some(pos) = self.touched().filter(|_| !parts.is_empty()) else {
            return false;
        };
        let have = self.stock(self.held).unwrap_or(0);
        if have < parts.len() as u64 {
            self.stroke = Stroke::Spent;
            self.say(Noise::Refuse, self.body.pos, Kind::AIR);
            return true;
        }
        for part in parts {
            self.better(part);
        }
        self.stroke = if whole {
            Stroke::Spent
        } else {
            let end = self.ends_at(pos);
            Stroke::Better { last: pos, end }
        };
        self.say(Noise::Build, pos.center(), Kind::AIR);
        true
    }

    /// The way that a conveyor runs out into the open on a tile, if it does.
    fn ends_at(&self, pos: TilePos) -> Option<Way> {
        let belts = matches!(KIT[self.held].1, Held::Belt(_));
        let lane = self.alone(pos).filter(|lane| belts && !lane.splits)?;
        self.is_loose(pos, lane.way).then_some(lane.way)
    }

    /// Goes on with that, for whatever the pointer passes. From the `end` of a line it
    /// goes on into the open.
    pub(crate) fn go_on_better(&mut self, last: TilePos, end: Option<Way>) {
        if !matches!(KIT[self.held].1, Held::Belt(_) | Held::Machine(_)) {
            // That was the last one, and there is something else in hand now.
            self.stroke = Stroke::Spent;
            return;
        }
        let (mut last, mut some) = (last, false);
        let to = self.aimed();
        if to == last {
            self.stroke = Stroke::Better { last, end };
            return;
        }
        for pos in walk(last, to).take(FAST) {
            let way = Way::between(last, pos);
            if end.is_some() && way == end {
                self.base.way = end.unwrap_or_default();
                self.lay(vec![Laid::on(last, self.base.way)]);
                return;
            }
            last = pos;
            let parts = self.parts(pos).into_iter();
            let mut parts: Vec<Part> = parts.filter(|&part| self.betters(part)).collect();
            // At a crossing only the one that it goes along.
            if self.base.belts.lanes(pos).count() > 1 {
                parts.retain(|part| match part {
                    Part::Belt { upright, .. } => way.is_some_and(|way| way.upright() == *upright),
                    _ => true,
                });
            }
            let Some(&part) = parts.first() else {
                continue;
            };
            if !self.better(part) {
                self.stroke = Stroke::Spent;
                self.say(Noise::Refuse, self.body.pos, Kind::AIR);
                return;
            }
            some = true;
        }
        if some {
            self.say(Noise::Place, last.center(), Kind::AIR);
        }
        self.stroke = Stroke::Better { last, end: None };
    }

    /// Whether the loader on a tile is one that the one in hand would replace.
    pub fn is_betterable(&self, pos: TilePos) -> bool {
        let index = on(&self.base.stations, pos);
        index.is_some_and(|index| self.betters(Part::Station(index)))
    }
}
