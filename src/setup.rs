//! Setting up loaders and splitters: one by one in a window, which a click with
//! an empty hand opens, or by copying what another was told.

use oxel_core::InputFrame;
use oxel_inventory::ItemId;
use oxel_tiles::{Joint, Kind, Rank, Side, TilePos, Way};
use serde::{Deserialize, Serialize};

use crate::base::{Base, Desk, Machine, Order, Page};
use crate::belts::SPAN;
use crate::game::{Act, EMPTY, Held, KIT, Mine, Noise};

/// What the sides of a splitter are set to, in the order of [`Way::ALL`].
pub type Sides = [Side<ItemId>; 4];

/// A splitter's window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sorter {
    /// The splitter's tile.
    pub at: TilePos,
    /// The side that is picked.
    pub side: Way,
}

/// What the player copied, to give it to others.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Copied {
    /// What a loader takes, if it doesn't take anything it finds.
    Loader(Option<ItemId>),
    /// How a splitter treats its sides.
    Splitter(Sides),
}

impl Copied {
    /// What it goes on.
    pub fn kit(&self) -> Held {
        match self {
            Self::Loader(_) => Held::Machine(Machine::Loader),
            Self::Splitter(_) => Held::Splitter,
        }
    }

    /// Gives its items the numbers that they have now.
    pub(crate) fn renumber(&mut self, now: impl Fn(ItemId) -> Option<ItemId>) {
        match self {
            Self::Loader(item) => *item = item.and_then(now),
            Self::Splitter(sides) => {
                for side in sides {
                    side.only = side.only.iter().filter_map(|&item| now(item)).collect();
                }
            }
        }
    }
}

/// Something small that the player sets up by pointing at it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fixture {
    /// A loader, as an index into [`Base::stations`].
    Loader(usize),
    /// The splitter on this tile.
    Splitter(TilePos),
}

/// What the player just did with settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Passed {
    /// They were copied.
    Copied,
    /// They were given to another.
    Pasted,
}

impl Base {
    /// Whether any window is open.
    pub fn has_window(&self) -> bool {
        self.desk.is_some() || self.sorter.is_some()
    }

    /// The loader or the splitter whose window is open.
    fn set_up(&self) -> Option<Fixture> {
        if let Some(sorter) = self.sorter {
            return Some(Fixture::Splitter(sorter.at));
        }
        let index = self.desk?.station;
        let loader = self.stations.get(index)?.machine == Machine::Loader;
        loader.then_some(Fixture::Loader(index))
    }

    /// The settings that the next loader or splitter gets as well, if that is what
    /// is `held`.
    pub fn stamp(&self, held: Held) -> Option<&Copied> {
        let copied = self.copied.as_ref().filter(|_| self.stamps)?;
        (copied.kit() == held).then_some(copied)
    }
}

impl Mine {
    /// The loader or the splitter that the player points at.
    pub fn fixture(&self) -> Option<Fixture> {
        if self.landing() {
            return None;
        }
        if let Some(loader) = self.loader() {
            return Some(Fixture::Loader(loader));
        }
        let pos = self.touched()?;
        let mut lanes = self.base.belts.lanes(pos);
        let splits = lanes.any(|lane| lane.splits);
        splits.then_some(Fixture::Splitter(pos))
    }

    /// Where it is, in tiles.
    pub fn place_of(&self, fixture: Fixture) -> TilePos {
        match fixture {
            Fixture::Loader(index) => self.base.stations[index].at,
            Fixture::Splitter(pos) => pos,
        }
    }

    /// Does what the mouse and the keys ask of loaders and splitters.
    pub(crate) fn set_up(&mut self, input: &InputFrame<Act>) {
        if let Some(sorter) = self.base.sorter {
            let far = sorter.at.center().distance(self.body.pos) > SPAN + 2.0;
            if far || self.base.belts.sides(sorter.at).is_none() {
                self.shut();
            }
        }
        if self.held == EMPTY
            && input.pressed(Act::Dig)
            && let Some(fixture) = self.fixture()
            && self.base.set_up() != Some(fixture)
        {
            self.look_into(fixture);
        }
        if input.pressed(Act::Copy) {
            self.copy();
        }
        if input.held(Act::Paste) {
            self.paste(input.pressed(Act::Paste));
        }
        // Anything else in hand, and the next one is a plain one again.
        self.base.stamps &= self.base.stamp(KIT[self.held].1).is_some();
    }

    /// Opens its window.
    fn look_into(&mut self, fixture: Fixture) {
        (self.base.desk, self.base.sorter) = match fixture {
            Fixture::Loader(station) => {
                let page = Page::default();
                let plan = 0;
                let desk = Desk {
                    station,
                    page,
                    plan,
                };
                (Some(desk), None)
            }
            Fixture::Splitter(at) => {
                let side = self.main_side(at);
                (None, Some(Sorter { at, side }))
            }
        };
        self.say(Noise::Open, self.body.pos, Kind::AIR);
    }

    /// The side of a splitter that the player most likely wants to set: one that is
    /// set already, or else one where things leave.
    fn main_side(&self, at: TilePos) -> Way {
        let belts = &self.base.belts;
        let sides = belts.sides(at).unwrap_or_default();
        let set = |way: &Way| sides[*way as usize] != Side::default();
        let leaves = |way: &Way| belts.joint(at, *way) == Some(Joint::Out);
        let mut ways = Way::ALL.into_iter();
        let first = ways.clone().find(set).or_else(|| ways.find(leaves));
        first.unwrap_or_default()
    }

    fn shut(&mut self) {
        self.base.sorter = None;
        self.say(Noise::Close, self.body.pos, Kind::AIR);
    }

    /// Follows an order in a splitter's window.
    pub(crate) fn sort(&mut self, sorter: Sorter, order: Order) {
        let Some(mut sides) = self.base.belts.sides(sorter.at) else {
            self.base.sorter = None;
            return;
        };
        let side = &mut sides[sorter.side as usize];
        let done = match order {
            Order::Close => {
                self.shut();
                return;
            }
            // Those are done already.
            Order::Wield(_) | Order::Hand(_) => return,
            Order::Side(side) => {
                self.base.sorter = Some(Sorter { side, ..sorter });
                true
            }
            Order::Rank(rank) => {
                side.rank = rank;
                true
            }
            Order::Name(item) if self.items.get(item).is_some() => {
                match side.only.binary_search(&item) {
                    Ok(at) => _ = side.only.remove(at),
                    Err(at) => side.only.insert(at, item),
                }
                true
            }
            Order::Lock(None) => {
                side.only.clear();
                true
            }
            Order::Twist => {
                sides.rotate_right(1);
                let side = sorter.side.turned();
                self.base.sorter = Some(Sorter { side, ..sorter });
                true
            }
            _ => false,
        };
        self.base.belts.set_sides(sorter.at, sides);
        let noise = if done { Noise::Move } else { Noise::Refuse };
        self.say(noise, self.body.pos, Kind::AIR);
    }

    /// Copies the settings of the loader or the splitter whose window is open, or
    /// that the player points at. Then the next one gets them too, and there it is
    /// in hand if the hold has one.
    pub(crate) fn copy(&mut self) {
        let Some(fixture) = self.base.set_up().or_else(|| self.fixture()) else {
            self.say(Noise::Refuse, self.body.pos, Kind::AIR);
            return;
        };
        let copied = match fixture {
            Fixture::Loader(index) => {
                let station = &self.base.stations[index];
                self.base.way = station.way;
                Copied::Loader(station.picks(&self.items))
            }
            Fixture::Splitter(at) => {
                Copied::Splitter(self.base.belts.sides(at).unwrap_or_default())
            }
        };
        let kit = copied.kit();
        let index = KIT.iter().position(|(_, held)| *held == kit);
        let index = index.filter(|&index| !self.base.has_window() && self.owns(index));
        self.base.copied = Some(copied);
        self.base.stamps = index.is_some();
        self.held = index.unwrap_or(self.held);
        self.passed = Some(Passed::Copied);
        self.say(Noise::Move, self.body.pos, Kind::AIR);
    }

    /// Gives what was copied to the loader or the splitter whose window is open, or
    /// to all that the pointer passes. It has to be the same kind of thing, and only
    /// when the key goes down is there something to say if not.
    pub(crate) fn paste(&mut self, begins: bool) {
        let open = self.base.set_up();
        let to = match open {
            Some(_) if !begins => None,
            Some(open) => Some(open),
            None => self.fixture(),
        };
        let changed = match (to, self.base.copied.clone()) {
            (Some(Fixture::Loader(index)), Some(Copied::Loader(item))) => {
                Some(self.lock(index, item))
            }
            (Some(Fixture::Splitter(at)), Some(Copied::Splitter(sides))) => {
                let belts = &mut self.base.belts;
                let differs = belts.sides(at).is_some_and(|before| before != sides);
                Some(differs && belts.set_sides(at, sides))
            }
            _ => None,
        };
        let noise = match changed {
            Some(changed) if changed || begins => {
                self.passed = Some(Passed::Pasted);
                Noise::Move
            }
            None if begins => Noise::Refuse,
            _ => return,
        };
        self.say(noise, self.body.pos, Kind::AIR);
    }

    /// Turns the settings of a splitter a quarter, or those of the one in hand.
    /// Returns whether there were any.
    pub(crate) fn turn_sides(&mut self, at: Option<TilePos>) -> bool {
        let plain = |sides: &Sides| sides.iter().all(|side| *side == Side::default());
        if let Some(at) = at {
            let sides = self.base.belts.sides(at).filter(|sides| !plain(sides));
            return sides.is_some_and(|mut sides| {
                sides.rotate_right(1);
                self.base.belts.set_sides(at, sides)
            });
        }
        let stamps = self.base.stamps && KIT[self.held].1 == Held::Splitter;
        match &mut self.base.copied {
            Some(Copied::Splitter(sides)) if stamps && !plain(sides) => {
                sides.rotate_right(1);
                true
            }
            _ => false,
        }
    }
}

/// The number of a rank in an order.
pub(crate) fn rank(number: u32) -> Option<Rank> {
    Rank::ALL.get(number as usize).copied()
}
