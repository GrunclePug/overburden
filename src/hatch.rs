//! Hatches, which let conveyors and loaders in and out of machines and storage, and
//! the ducts that take storage along to them.
//!
//! A hatch is as good as a piece of the wall of what it is on: the pod, also by way
//! of a duct, or else a machine. Conveyors go straight into those as well, but
//! nothing comes out onto one without a hatch or a loader. A hatch fills every
//! conveyor that leads away from it, every line that begins beside it, and splitters,
//! which take from all their sides that aren't shut. A conveyor that only passes by
//! stays as it is.
//!
//! A machine lets out all that it made, or only what the player lined up. Storage
//! lets out nothing else.

use std::collections::BTreeMap;

use oxel_inventory::ItemId;
use oxel_inventory::container::{Container, Rule, Slot, Stack};
use oxel_tiles::{Belts, Joint, Kind, Lane, Net, TilePos, Way};
use serde::{Deserialize, Serialize};

use crate::base::{Base, Machine, Order, Station};
use crate::belts::{SPAN, Stroke};
use crate::game::{Mine, Noise};
use crate::items::{Group, Items, Recipe};

/// How many places a hatch's line has.
pub const LINE: usize = 8;
/// How far the robot sees that a line gets nothing, in tiles.
const NEAR: f64 = 12.0;
/// The most tiles that a drag goes on in a tick.
const FAST: i32 = 40;

/// Something in a hatch's line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Pick {
    /// This item.
    Item(ItemId),
    /// Whatever storage has of a group, one kind after the other.
    Any(Group),
}

/// What a hatch lets out.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Outlet {
    /// In this order, and then from the start again. What storage has none of is
    /// left out.
    pub line: Vec<Pick>,
    /// Whether it lets out all that storage has. Otherwise it goes by the limits of the
    /// player: see [`Base::keeps`] and [`Base::stops`].
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub drains: bool,
    /// How far each side is, in the order of [`Way::ALL`]. If they shared a turn,
    /// two conveyors side by side would each get only half of the line.
    #[serde(skip_serializing_if = "Outlet::is_new")]
    turns: [Turn; 4],
}

/// How far one side of a hatch is.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Turn {
    /// The place in the line that is next.
    at: usize,
    /// What left last of each group.
    last: Vec<(Group, ItemId)>,
}

/// Why a hatch leaves something in storage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stays {
    /// There is none.
    Gone,
    /// The player keeps this many.
    Kept(u64),
    /// There is enough of what machines make from it.
    Enough(ItemId),
}

/// How much the player wants there to be of everything.
struct Limits<'a> {
    keeps: &'a BTreeMap<ItemId, u64>,
    stops: &'a BTreeMap<ItemId, u64>,
    recipes: &'a [Recipe],
}

impl Limits<'_> {
    /// Why `item` stays in a storage that has so many of each, if it does. What a
    /// machine only adds to something else, or burns, is never held back for being
    /// enough.
    fn stays(&self, outlet: &Outlet, count: impl Fn(ItemId) -> u64, item: ItemId) -> Option<Stays> {
        let (some, least) = (count(item), outlet.least(self.keeps, item));
        if some == 0 {
            return Some(Stays::Gone);
        }
        if some <= least {
            return Some(Stays::Kept(least));
        }
        let own = self.recipes.iter().filter(|recipe| recipe.takes.0 == item);
        let mut made = own.map(|recipe| recipe.makes.0);
        let full = |made: ItemId| (self.stops.get(&made)).is_some_and(|&stop| count(made) >= stop);
        let first = made.next().filter(|_| !outlet.drains)?;
        (full(first) && made.all(full)).then_some(Stays::Enough(first))
    }
}

/// The one after `last`, or else the first.
pub(crate) fn after(items: impl Iterator<Item = ItemId>, last: Option<ItemId>) -> Option<ItemId> {
    let mut first = None;
    for item in items {
        if last.is_none_or(|last| item > last) {
            return Some(item);
        }
        first = first.or(Some(item));
    }
    first
}

impl Outlet {
    /// Whether nothing is lined up.
    pub fn is_empty(&self) -> bool {
        self.line.is_empty()
    }

    /// Whether the player changed nothing about it.
    pub(crate) fn is_plain(&self) -> bool {
        self.line.is_empty() && !self.drains
    }

    /// How many of an item stay in storage.
    pub fn least(&self, keeps: &BTreeMap<ItemId, u64>, item: ItemId) -> u64 {
        match self.drains {
            true => 0,
            false => keeps.get(&item).copied().unwrap_or(0),
        }
    }

    fn is_new(turns: &[Turn; 4]) -> bool {
        turns.iter().all(|turn| *turn == Turn::default())
    }

    /// Lines something up. Returns whether there was a place for it.
    fn add(&mut self, pick: Pick) -> bool {
        let fits = self.line.len() < LINE;
        if fits {
            self.line.push(pick);
        }
        fits
    }

    /// Lets out these from now on.
    pub(crate) fn set(&mut self, line: Vec<Pick>) -> bool {
        let differs = self.line != line;
        if differs {
            self.line = line;
            self.turns = Default::default();
        }
        differs
    }

    /// Gives its items the numbers that they have now.
    pub(crate) fn renumber(&mut self, now: impl Fn(ItemId) -> Option<ItemId>) {
        let line = std::mem::take(&mut self.line).into_iter();
        self.turns = Default::default();
        self.line = renumbered(line, now);
    }

    /// What leaves next on a side of all that is `there`, and its place in the line.
    fn next(
        &self,
        side: Way,
        items: &Items,
        there: impl Fn(&ItemId) -> bool,
    ) -> Option<(usize, ItemId)> {
        let turn = &self.turns[side as usize];
        let long = self.line.len();
        let mut places = (0..long).map(|i| (turn.at + i) % long);
        places.find_map(|at| {
            let item = match self.line[at] {
                Pick::Item(item) => Some(item).filter(&there),
                Pick::Any(group) => {
                    let all = items
                        .iter()
                        .filter(|(_, item)| item.kind.group == Some(group));
                    let mut last = turn.last.iter();
                    let last = last.find(|last| last.0 == group).map(|last| last.1);
                    after(all.map(|(id, _)| id).filter(&there), last)
                }
            };
            Some((at, item?))
        })
    }

    /// Goes on after something left.
    fn went(&mut self, side: Way, (at, item): (usize, ItemId)) {
        let turn = &mut self.turns[side as usize];
        turn.at = (at + 1) % self.line.len();
        if let Pick::Any(group) = self.line[at] {
            turn.last.retain(|last| last.0 != group);
            turn.last.push((group, item));
        }
    }
}

/// A line whose items have the numbers that they have now.
pub(crate) fn renumbered(
    line: impl Iterator<Item = Pick>,
    now: impl Fn(ItemId) -> Option<ItemId>,
) -> Vec<Pick> {
    let pick = |pick| match pick {
        Pick::Item(item) => now(item).map(Pick::Item),
        Pick::Any(_) => Some(pick),
    };
    line.filter_map(pick).collect()
}

/// The station on a tile, as conveyors and loaders see it: a hatch is what it is on.
/// `Err` if it is on nothing.
pub(crate) fn behind(stations: &[Station], pos: TilePos) -> Result<Option<usize>, ()> {
    let index = stations.iter().position(|station| station.covers(pos));
    match index {
        Some(index) if stations[index].machine == Machine::Hatch => {
            stations[index].host.map(Some).ok_or(())
        }
        _ => Ok(index),
    }
}

/// A tile and those on its sides.
pub(crate) fn around(pos: TilePos) -> impl Iterator<Item = TilePos> {
    let beside = Way::ALL.map(|way| way.after(pos));
    beside.into_iter().chain([pos])
}

/// Whether the conveyor on a tile leads straight away from a hatch, which has the
/// tile on this side.
fn leads_away(belts: &Belts<ItemId>, pos: TilePos, side: Way) -> bool {
    let mut lanes = belts.lanes(pos);
    lanes.any(|lane| !lane.splits && lane.way == side)
}

/// Whether there is a splitter on a tile that takes what comes from a hatch, which
/// has the tile on this side.
fn splits(belts: &Belts<ItemId>, pos: TilePos, side: Way) -> bool {
    let mut lanes = belts.lanes(pos);
    lanes.any(|lane| lane.splits && lane.leads(side.back()))
}

/// The hatches that fill a splitter, and the way there from it.
pub(crate) fn spouts(stations: &[Station], belts: &Belts<ItemId>) -> Vec<(TilePos, Way)> {
    let hatches = stations
        .iter()
        .filter(|station| lets_out(stations, station));
    let sides = hatches.flat_map(|hatch| Way::ALL.map(|way| (hatch.at, way)));
    let sides = sides.filter(|&(at, way)| splits(belts, way.after(at), way));
    sides.map(|(at, way)| (at, way.back())).collect()
}

/// Whether a line begins on a tile and runs past a hatch, which has the tile on this
/// side.
fn begins_past(belts: &Belts<ItemId>, stations: &[Station], pos: TilePos, side: Way) -> bool {
    let mut lanes = belts.lanes(pos);
    let past = |lane: &Lane<ItemId>| !lane.closed && lane.way.upright() != side.upright();
    lanes.all(past) && begins(belts, stations, pos)
}

/// Whether a line begins on a tile, and nothing fills it there.
fn begins(belts: &Belts<ItemId>, stations: &[Station], pos: TilePos) -> bool {
    let mut lanes = belts.lanes(pos);
    let (Some(lane), None) = (lanes.next(), lanes.next()) else {
        return false;
    };
    let behind = lane.way.back();
    let mut others = Way::ALL.into_iter().filter(|&other| other != lane.way);
    let joined = others.any(|other| {
        let mut lanes = belts.lanes(other.after(pos));
        lanes.any(|from| from.leads(other.back()))
    });
    let fills = |station: &Station| match station.machine {
        Machine::Loader | Machine::SteelLoader => station.ends()[1] == pos,
        Machine::Hatch => station.covers(behind.after(pos)) && lets_out(stations, station),
        _ => false,
    };
    !lane.splits && !joined && !stations.iter().any(fills)
}

/// Whether a station is a hatch that things come out of.
fn lets_out(stations: &[Station], hatch: &Station) -> bool {
    hatch.host.is_some_and(|host| match stations[host].machine {
        Machine::Pod => !hatch.outlet.is_empty(),
        _ => stations[host].product().is_some(),
    })
}

/// The tiles around a station, and the way that leads there from it.
pub fn rim(station: &Station) -> impl Iterator<Item = (TilePos, Way)> {
    let [w, h] = station.machine.size();
    let sides = (0..h).flat_map(move |y| [(-1, y, Way::Left), (w, y, Way::Right)]);
    let ends = (0..w).flat_map(move |x| [(x, -1, Way::Up), (x, h, Way::Down)]);
    let at = station.at;
    sides
        .chain(ends)
        .map(move |(x, y, way)| (at.offset(x, y), way))
}

impl Base {
    /// Auto drills once dropped what they dug on conveyors that led away. Puts a
    /// loader between the two, so that all goes on as it did.
    pub(crate) fn add_loaders(&mut self) {
        let mut loaders = Vec::new();
        for rig in self.stations.iter().filter(|s| s.machine == Machine::Rig) {
            for (at, way) in rim(rig) {
                if !leads_away(&self.belts, at, way) || !begins(&self.belts, &self.stations, at) {
                    continue;
                }
                let ride = self
                    .belts
                    .take_up(at)
                    .into_iter()
                    .find_map(|lane| lane.ride);
                let stack = ride.map(|ride| Stack::new(ride.item, 1));
                let arm = Slot {
                    stack,
                    ..Slot::new(Rule::Any, Some(1))
                };
                loaders.push(Station {
                    way,
                    ..Station::holding(Machine::Loader, at, Container::fixed(vec![arm]))
                });
            }
        }
        self.stations.extend(loaders);
    }
}

impl Mine {
    /// Whether a hatch here would fill the conveyor or the splitter on this side.
    pub fn would_fill(&self, hatch: TilePos, side: Way) -> bool {
        let (belts, pos) = (&self.base.belts, side.after(hatch));
        leads_away(belts, pos, side)
            || splits(belts, pos, side)
            || begins_past(belts, &self.base.stations, pos, side)
    }

    /// Whether there is a hatch that things come out of on this side of a tile.
    pub fn has_spout(&self, pos: TilePos, side: Way) -> bool {
        let stations = &self.base.stations;
        let mut hatches = stations.iter().filter(|s| s.at == side.after(pos));
        hatches.any(|station| lets_out(stations, station))
    }

    /// How things go through a side of a splitter: to a conveyor or a machine, or from
    /// one, or not at all.
    pub fn joint(&self, splitter: TilePos, side: Way) -> Option<Joint> {
        if self.has_spout(splitter, side) {
            return Some(Joint::In);
        }
        let to = side.after(splitter);
        let belts = &self.base.belts;
        let machine = behind(&self.base.stations, to).ok().flatten();
        let machine = machine.map(|index| self.base.stations[index].machine);
        let feeds = machine.is_some_and(|machine| {
            machine.smelts() || matches!(machine, Machine::Pod | Machine::Rig | Machine::Post)
        });
        let ends = (feeds && !belts.has(to)).then_some(Joint::Out);
        belts.joint(splitter, side).or(ends)
    }

    /// The way that things come onto the conveyor on a tile, if its line begins there
    /// and a hatch beside it fills it.
    pub fn filled_from(&self, pos: TilePos) -> Option<Way> {
        let stations = &self.base.stations;
        Way::ALL.into_iter().find(|side| {
            let hatch = side.back().after(pos);
            let mut hatches = stations.iter().filter(|station| station.at == hatch);
            hatches.any(|station| lets_out(stations, station))
                && begins_past(&self.base.belts, stations, pos, *side)
        })
    }

    /// Whether a line by the robot begins at a machine that makes something, but there
    /// is neither a hatch nor a loader in between.
    pub fn is_dry(&self) -> bool {
        let (belts, stations) = (&self.base.belts, &self.base.stations);
        let near = |station: &&Station| station.middle().distance(self.body.pos) < NEAR;
        let makes = |station: &&Station| station.product().is_some();
        let dry = |(pos, way)| leads_away(belts, pos, way) && begins(belts, stations, pos);
        let mut machines = stations.iter().filter(makes).filter(near);
        machines.any(|station| rim(station).any(dry))
    }

    /// Finds out what every hatch is on.
    pub(crate) fn join(&mut self) {
        let net = self.piped();
        for index in 0..self.base.stations.len() {
            let station = &self.base.stations[index];
            let hatch = (station.machine == Machine::Hatch).then_some(station.at);
            self.base.stations[index].host = hatch.and_then(|at| self.host(&net, at));
        }
    }

    /// What a hatch on this tile would be on.
    pub fn would_join(&self, at: TilePos) -> Option<usize> {
        self.host(&self.piped(), at)
    }

    /// What a hatch on this tile is on, with the ducts that are joined to the pod.
    /// The pod goes first, and then machines that make something.
    fn host(&self, net: &Net, at: TilePos) -> Option<usize> {
        let stations = &self.base.stations;
        let pod = stations.first()?;
        if around(at).any(|pos| net.has(pos) || pod.covers(pos)) {
            return Some(0);
        }
        let beside = |station: &Station| around(at).any(|pos| station.covers(pos));
        let makes = |station: &Station| station.product().is_some() && beside(station);
        let burns = |station: &Station| station.machine == Machine::Post && beside(station);
        let first = stations.iter().position(makes);
        first.or_else(|| stations.iter().position(burns))
    }

    /// The ducts that are joined to the pod.
    fn piped(&self) -> Net {
        let Some(pod) = self.base.stations.first() else {
            return Net::default();
        };
        let [w, h] = pod.machine.size();
        let inside = (0..w).flat_map(|x| (0..h).map(move |y| (x, y)));
        let inside = inside.map(|(x, y)| pod.at.offset(x, y));
        self.base.ducts.reach(inside.flat_map(around))
    }

    /// Fills the conveyors that lead away from hatches, those that begin beside them,
    /// and splitters.
    pub(crate) fn run_hatches(&mut self, belts: &mut Belts<ItemId>) {
        // Halfway through building or taking up a line that is to pass a hatch, it
        // may begin there for a moment.
        let settled = !matches!(
            self.stroke,
            Stroke::Lay(_) | Stroke::Clear(_) | Stroke::Wrench { .. }
        );
        for index in 1..self.base.stations.len() {
            let stations = &mut self.base.stations;
            if !lets_out(stations, &stations[index]) {
                continue;
            }
            let Some(host) = stations[index].host else {
                continue;
            };
            let slot = stations[host].product();
            for way in Way::ALL {
                let pos = way.after(stations[index].at);
                let free = |lane: &Lane<ItemId>| lane.ride.is_none();
                if !belts.lanes(pos).any(free)
                    || !(leads_away(belts, pos, way)
                        || splits(belts, pos, way)
                        || settled && begins_past(belts, stations, pos, way))
                {
                    continue;
                }
                let (line, store) = (&stations[index].outlet, &stations[host].store);
                let next = match slot.map(|slot| store.get(slot)) {
                    // All that a machine made.
                    Some(made) if line.is_empty() => made.map(|made| (None, made.item)),
                    Some(made) => {
                        let there = |item: &ItemId| made.is_some_and(|made| made.item == *item);
                        let next = line.next(way, &self.items, there);
                        next.map(|(at, item)| (Some(at), item))
                    }
                    None => {
                        let limits = Limits {
                            keeps: &self.base.keeps,
                            stops: &self.base.stops,
                            recipes: &self.recipes,
                        };
                        let count = |item| store.count(item);
                        let there = |item: &ItemId| limits.stays(line, count, *item).is_none();
                        let next = line.next(way, &self.items, there);
                        next.map(|(at, item)| (Some(at), item))
                    }
                };
                let Some((at, item)) = next else {
                    break;
                };
                if !belts.put_along(pos, way, item) {
                    continue;
                }
                let store = &mut stations[host].store;
                match slot {
                    Some(slot) => _ = store.take_from(slot, 1),
                    None => _ = store.take(item, 1),
                }
                if let Some(at) = at {
                    stations[index].outlet.went(way, (at, item));
                }
            }
        }
    }

    /// Why a hatch leaves an item in storage, if it does.
    pub fn stays(&self, hatch: &Station, item: ItemId) -> Option<Stays> {
        let limits = Limits {
            keeps: &self.base.keeps,
            stops: &self.base.stops,
            recipes: &self.recipes,
        };
        limits.stays(&hatch.outlet, |item| self.stored(item), item)
    }

    /// Follows an order in a hatch's window. Returns whether it did anything, or
    /// `None` if the order isn't one for hatches.
    pub(crate) fn line_up(&mut self, index: usize, order: Order) -> Option<bool> {
        let hatch = &mut self.base.stations[index];
        let pod = hatch.host == Some(0);
        let outlet = &mut hatch.outlet;
        Some(match order {
            Order::Name(item) => {
                let known = self.items.get(item).is_some_and(|i| i.kind.group.is_some());
                known && outlet.add(Pick::Item(item))
            }
            Order::Group(group) => outlet.add(Pick::Any(group)),
            Order::Cut(at) if at < outlet.line.len() => {
                let mut line = outlet.line.clone();
                line.remove(at);
                outlet.set(line)
            }
            Order::Lock(None) => outlet.set(Vec::new()),
            Order::Drain(drains) if pod => std::mem::replace(&mut outlet.drains, drains) != drains,
            // The robot can put things in as well.
            Order::Put(item) if pod => {
                let load = self.load(0, item);
                self.haul(0, load) > 0
            }
            Order::PutAll if pod => {
                let loads = self.filling(0).into_iter();
                loads.map(|load| self.haul(0, load)).sum::<u64>() > 0
            }
            Order::Put(_) | Order::PutAll | Order::Cut(_) | Order::Lock(_) | Order::Drain(_) => {
                false
            }
            _ => return None,
        })
    }

    /// Whether a duct can go on a tile. It passes behind everything but the ground.
    fn takes_duct(&self, pos: TilePos) -> bool {
        self.lets_through(pos) && !self.passes(pos)
    }

    /// Whether there is a duct already, or the pod, which needs none.
    fn passes(&self, pos: TilePos) -> bool {
        let pod = self.base.stations.first();
        self.base.ducts.has(pos) || pod.is_some_and(|pod| pod.covers(pos))
    }

    /// Where the duct in hand would go, and whether it can.
    pub fn duct_spot(&self) -> Option<(TilePos, bool)> {
        let pos = self.touched()?;
        Some((pos, self.takes_duct(pos)))
    }

    /// Lays one if there is one in the hold.
    fn put_duct(&mut self, pos: TilePos) -> bool {
        let laid = self.takes_duct(pos) && self.hold.take(self.duct, 1).is_ok();
        if laid {
            self.base.ducts.lay(pos);
            self.join();
            self.say(Noise::Place, pos.center(), Kind::AIR);
        }
        laid
    }

    /// Begins to draw a duct where the pointer is.
    pub(crate) fn begin_duct(&mut self) {
        let spot = self.touched();
        let spot = spot.filter(|&pos| self.passes(pos) || self.put_duct(pos));
        self.stroke = match spot {
            Some(from) => Stroke::Duct {
                from,
                upright: None,
            },
            None => {
                self.say(Noise::Refuse, self.body.pos, Kind::AIR);
                Stroke::Spent
            }
        };
    }

    /// Goes on with it up to the pointer, straight along the way that it began.
    pub(crate) fn draw_duct(&mut self, from: TilePos, upright: Option<bool>) {
        let to = TilePos::at(self.body.pos + self.aim.offset().clamp_length_max(SPAN));
        let (dx, dy) = (to.x - from.x, to.y - from.y);
        let upright = upright.or((to != from).then_some(dy.abs() > dx.abs()));
        let (dx, dy) = match upright {
            Some(true) => (0, dy),
            Some(false) => (dx, 0),
            None => (0, 0),
        };
        let mut last = from;
        for _ in 0..(dx + dy).abs().min(FAST) {
            let pos = last.offset(dx.signum(), dy.signum());
            if !self.passes(pos) && !self.put_duct(pos) {
                if self.takes_duct(pos) {
                    // None left.
                    self.stroke = Stroke::Spent;
                    self.say(Noise::Refuse, self.body.pos, Kind::AIR);
                    return;
                }
                break;
            }
            last = pos;
        }
        self.stroke = Stroke::Duct {
            from: last,
            upright,
        };
    }

    /// Takes the duct on a tile up. Returns whether there was one.
    pub(crate) fn take_duct(&mut self, pos: TilePos) -> bool {
        let there = self.base.ducts.take_up(pos);
        if there {
            self.join();
            self.give(self.duct);
            self.say(Noise::Place, pos.center(), Kind::AIR);
        }
        there
    }
}
