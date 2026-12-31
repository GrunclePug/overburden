//! Setting up loaders, splitters and hatches: one by one in a window, which a click
//! with an empty hand opens, or by copying what another was told.

use oxel_core::InputFrame;
use oxel_inventory::container::Item as Entry;
use oxel_inventory::{Filter, ItemId, Rule};
use oxel_tiles::{Joint, Kind, Rank, Side, TilePos, Way};
use serde::{Deserialize, Serialize};

use crate::base::{Base, Desk, Machine, Order, Page, Station};
use crate::belts::SPAN;
use crate::game::{Act, EMPTY, Held, KIT, Mine, Noise};
use crate::hatch::{Pick, renumbered};
use crate::items::{Group, Item, Items};

/// How a splitter treats one of its sides.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sort {
    /// When it gets its turn.
    pub rank: Rank,
    /// The only things that leave there, if there are any.
    pub only: Filter,
    /// Whether those leave nowhere else, but wait until there is room.
    pub keeps: bool,
}

/// What the sides of a splitter are set to, in the order of [`Way::ALL`].
pub type Sides = [Sort; 4];

/// The same as the belts take it: every item by itself.
pub fn spelled_out(sides: &Sides, items: &Items) -> [Side<ItemId>; 4] {
    std::array::from_fn(|at| Side {
        rank: sides[at].rank,
        only: sides[at].only.picked(items).collect(),
        keeps: sides[at].keeps,
    })
}

/// Picks an item, or no longer. If its whole group was picked, the rest of that
/// stays.
pub fn flip(filter: &mut Filter, items: &Items, item: ItemId) {
    let group = items.get(item).and_then(|item| item.kind.group);
    let whole = group.filter(|group| filter.has_tag(group.tag()));
    let Some(group) = whole else {
        filter.toggle(item);
        return;
    };
    filter.toggle_tag(group.tag());
    for (other, _) in members(items, group) {
        if filter.has(other) == (other == item) {
            filter.toggle(other);
        }
    }
}

/// Picks a whole group, or no longer. What was picked of it by itself is part of
/// it from then on.
pub fn flip_group(filter: &mut Filter, items: &Items, group: Group) {
    if filter.toggle_tag(group.tag()) {
        for (item, _) in members(items, group) {
            if filter.has(item) {
                filter.toggle(item);
            }
        }
    }
}

/// Everything in a group.
pub fn members(items: &Items, group: Group) -> impl Iterator<Item = (ItemId, &Entry<Item>)> {
    let all = items.iter();
    all.filter(move |(_, item)| item.kind.group == Some(group))
}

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
    /// What a loader takes.
    Loader(Filter),
    /// How a splitter treats its sides.
    Splitter(Sides),
    /// What a hatch lets out.
    Hatch(Vec<Pick>),
    /// What one lets out that also takes what is to stay in storage.
    Drain(Vec<Pick>),
}

impl Copied {
    /// Whether it goes on what is `held`.
    pub fn suits(&self, held: Held) -> bool {
        held.is_like(match self {
            Self::Loader(_) => Held::Machine(Machine::Loader),
            Self::Splitter(_) => Held::Splitter,
            Self::Hatch(_) | Self::Drain(_) => Held::Machine(Machine::Hatch),
        })
    }

    /// What a hatch lets out, if it is from one.
    pub fn line(&self) -> Option<&[Pick]> {
        match self {
            Self::Hatch(line) | Self::Drain(line) => Some(line),
            Self::Loader(_) | Self::Splitter(_) => None,
        }
    }

    /// Sets a hatch up like that, if it is from one. Returns whether anything changed.
    pub(crate) fn set_hatch(&self, hatch: &mut Station) -> Option<bool> {
        let line = self.line()?;
        let drains = matches!(self, Self::Drain(_));
        let differs = std::mem::replace(&mut hatch.outlet.drains, drains) != drains;
        Some(hatch.outlet.set(line.to_vec()) || differs)
    }

    /// Gives its items the numbers that they have now.
    pub(crate) fn renumber(&mut self, now: impl Fn(ItemId) -> Option<ItemId>) {
        match self {
            Self::Loader(filter) => filter.renumber(now),
            Self::Splitter(sides) => {
                for side in sides {
                    side.only.renumber(&now);
                }
            }
            Self::Hatch(line) | Self::Drain(line) => *line = renumbered(line.drain(..), now),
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
    /// A hatch, as an index like that of a loader.
    Hatch(usize),
}

impl Fixture {
    /// The one that a small station is.
    fn of(index: usize, machine: Machine) -> Option<Self> {
        match machine {
            Machine::Loader | Machine::SteelLoader => Some(Self::Loader(index)),
            Machine::Hatch => Some(Self::Hatch(index)),
            _ => None,
        }
    }
}

impl Station {
    /// What a loader takes.
    pub fn filter(&self) -> Filter {
        let slot = self.store.slots().first();
        match slot.and_then(|slot| slot.filter.as_ref()) {
            Some(Rule::Filter(filter)) => filter.clone(),
            // It was only one item once.
            Some(Rule::Only(items)) => Filter::items(items.iter().copied()),
            _ => Filter::default(),
        }
    }

    /// Makes a loader take only this. Returns whether that is anything new. What
    /// its arm holds still goes where it was going.
    pub(crate) fn set_filter(&mut self, filter: Filter) -> bool {
        let rule = (!filter.is_empty()).then_some(Rule::Filter(filter));
        let slot = self.store.slots().first();
        let differs = slot.is_some_and(|slot| slot.filter != rule);
        differs && self.store.set_filter(0, rule)
    }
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
        self.desk.is_some() || self.sorter.is_some() || self.overview
    }

    /// What a splitter's sides are set to, if there is one.
    pub fn sides(&self, pos: TilePos) -> Option<Sides> {
        self.belts.sides(pos)?;
        Some(self.sorts.get(&pos).cloned().unwrap_or_default())
    }

    /// The loader, splitter or hatch whose window is open.
    fn set_up(&self) -> Option<Fixture> {
        if let Some(sorter) = self.sorter {
            return Some(Fixture::Splitter(sorter.at));
        }
        let index = self.desk?.station;
        Fixture::of(index, self.stations.get(index)?.machine)
    }

    /// The settings that the next loader, splitter or hatch gets as well, if that is
    /// what is `held`.
    pub fn stamp(&self, held: Held) -> Option<&Copied> {
        let copied = self.clip.as_ref().filter(|_| self.stamps)?;
        copied.suits(held).then_some(copied)
    }
}

impl Mine {
    /// The loader, splitter or hatch that the player points at.
    pub fn fixture(&self) -> Option<Fixture> {
        if self.landing() {
            return None;
        }
        if let Some(small) = self.small() {
            return Fixture::of(small, self.base.stations[small].machine);
        }
        let pos = self.touched()?;
        let mut lanes = self.base.belts.lanes(pos);
        let splits = lanes.any(|lane| lane.splits);
        splits.then_some(Fixture::Splitter(pos))
    }

    /// Where it is, in tiles.
    pub fn place_of(&self, fixture: Fixture) -> TilePos {
        match fixture {
            Fixture::Loader(index) | Fixture::Hatch(index) => self.base.stations[index].at,
            Fixture::Splitter(pos) => pos,
        }
    }

    /// Sets the sides of a splitter. Returns whether there is one.
    pub fn set_sides(&mut self, at: TilePos, sides: Sides) -> bool {
        let known = self
            .base
            .belts
            .set_sides(at, spelled_out(&sides, &self.items));
        if known && sides != Sides::default() {
            self.base.sorts.insert(at, sides);
        } else {
            self.base.sorts.remove(&at);
        }
        known
    }

    /// Tells the belts again what every splitter was told, after a save was read:
    /// a group may have more in it by now. Older saves only have what the belts
    /// know.
    pub(crate) fn spell_out(&mut self) {
        let belts = self.base.belts.iter();
        let splitters = belts.filter(|(_, lane)| lane.splits).map(|(pos, _)| pos);
        for at in splitters.collect::<Vec<_>>() {
            let told = self.base.sorts.get(&at).cloned();
            let old = || {
                let sides = self.base.belts.sides(at).unwrap_or_default();
                sides.map(|side| Sort {
                    rank: side.rank,
                    only: Filter::items(side.only),
                    keeps: side.keeps,
                })
            };
            let sides = told.unwrap_or_else(old);
            self.set_sides(at, sides);
        }
    }

    /// Does what the mouse and the keys ask of loaders, splitters and hatches.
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
            Fixture::Loader(station) | Fixture::Hatch(station) => {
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
        let sides = self.base.sides(at).unwrap_or_default();
        let set = |way: &Way| sides[*way as usize] != Sort::default();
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
        let Some(mut sides) = self.base.sides(sorter.at) else {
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
            Order::Wield(_) | Order::Hand(_) | Order::Overview | Order::Mute(_) => return,
            Order::Side(side) => {
                self.base.sorter = Some(Sorter { side, ..sorter });
                true
            }
            Order::Rank(rank) => {
                side.rank = rank;
                true
            }
            Order::Name(item) if self.items.get(item).is_some() => {
                flip(&mut side.only, &self.items, item);
                true
            }
            Order::Group(group) => {
                flip_group(&mut side.only, &self.items, group);
                true
            }
            Order::Lock(None) => {
                side.only = Filter::default();
                true
            }
            Order::Alone(alone) if !side.only.is_empty() => {
                side.keeps = alone;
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
        for side in &mut sides {
            side.keeps &= !side.only.is_empty();
        }
        self.set_sides(sorter.at, sides);
        let noise = if done { Noise::Move } else { Noise::Refuse };
        self.say(noise, self.body.pos, Kind::AIR);
    }

    /// Copies the settings of the loader, splitter or hatch whose window is open, or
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
                Copied::Loader(station.filter())
            }
            Fixture::Splitter(at) => Copied::Splitter(self.base.sides(at).unwrap_or_default()),
            Fixture::Hatch(index) => {
                let outlet = &self.base.stations[index].outlet;
                let copied = if outlet.drains {
                    Copied::Drain
                } else {
                    Copied::Hatch
                };
                copied(outlet.line.clone())
            }
        };
        // One just like it, or else a better or a worse one.
        let same = |index: usize| match (fixture, KIT[index].1) {
            (Fixture::Loader(station), Held::Machine(machine)) => {
                self.base.stations[station].machine == machine
            }
            _ => true,
        };
        let suits = |&index: &usize| copied.suits(KIT[index].1) && self.owns(index);
        let index = (0..KIT.len())
            .filter(suits)
            .max_by_key(|&index| same(index));
        let index = index.filter(|_| !self.base.has_window());
        self.base.clip = Some(copied);
        self.base.stamps = index.is_some();
        self.held = index.unwrap_or(self.held);
        self.passed = Some(Passed::Copied);
        self.say(Noise::Move, self.body.pos, Kind::AIR);
    }

    /// Gives what was copied to the loader, splitter or hatch whose window is open, or
    /// to all that the pointer passes. It has to be the same kind of thing, and only
    /// when the key goes down is there something to say if not.
    pub(crate) fn paste(&mut self, begins: bool) {
        let open = self.base.set_up();
        let to = match open {
            Some(_) if !begins => None,
            Some(open) => Some(open),
            None => self.fixture(),
        };
        let stations = &mut self.base.stations;
        let changed = match (to, self.base.clip.clone()) {
            (Some(Fixture::Loader(index)), Some(Copied::Loader(filter))) => {
                Some(stations[index].set_filter(filter))
            }
            (Some(Fixture::Splitter(at)), Some(Copied::Splitter(sides))) => {
                let differs = self.base.sides(at).is_some_and(|before| before != sides);
                Some(differs && self.set_sides(at, sides))
            }
            (Some(Fixture::Hatch(index)), Some(copied)) => copied.set_hatch(&mut stations[index]),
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
        let plain = |sides: &Sides| *sides == Sides::default();
        if let Some(at) = at {
            let sides = self.base.sides(at).filter(|sides| !plain(sides));
            return sides.is_some_and(|mut sides| {
                sides.rotate_right(1);
                self.set_sides(at, sides)
            });
        }
        let stamps = self.base.stamps && KIT[self.held].1 == Held::Splitter;
        match &mut self.base.clip {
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
