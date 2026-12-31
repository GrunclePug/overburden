//! Hatches, which let conveyors and loaders in and out of storage, and the ducts
//! that take storage along to them.
//!
//! A hatch goes on the pod or on a duct. While it is joined to the pod it is as
//! good as a piece of its wall. Besides, it lets out what the player lined up on
//! every conveyor that leads away from it, and on every line that begins beside it.
//! One that only passes by stays as it is.

use oxel_inventory::ItemId;
use oxel_inventory::container::Container;
use oxel_tiles::{Belts, Kind, Lane, Net, TilePos, Way};
use serde::{Deserialize, Serialize};

use crate::base::{Machine, Order, Station};
use crate::belts::{SPAN, Stroke};
use crate::game::{Mine, Noise};
use crate::items::{Group, Items};

/// How many places a hatch's line has.
pub const LINE: usize = 8;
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
            *self = Self {
                line,
                turns: Default::default(),
            };
        }
        differs
    }

    /// Gives its items the numbers that they have now.
    pub(crate) fn renumber(&mut self, now: impl Fn(ItemId) -> Option<ItemId>) {
        let line = std::mem::take(&mut self.line).into_iter();
        *self = Self::default();
        self.line = renumbered(line, now);
    }

    /// What leaves next on a side, and its place in the line.
    fn next(&self, side: Way, items: &Items, store: &Container) -> Option<(usize, ItemId)> {
        let turn = &self.turns[side as usize];
        let there = |item: &ItemId| store.count(*item) > 0;
        let long = self.line.len();
        let mut places = (0..long).map(|i| (turn.at + i) % long);
        places.find_map(|at| {
            let item = match self.line[at] {
                Pick::Item(item) => Some(item).filter(there),
                Pick::Any(group) => {
                    let all = items
                        .iter()
                        .filter(|(_, item)| item.kind.group == Some(group));
                    let mut last = turn.last.iter();
                    let last = last.find(|last| last.0 == group).map(|last| last.1);
                    after(all.map(|(id, _)| id).filter(there), last)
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

/// The station on a tile, as conveyors and loaders see it: a hatch that is joined
/// to the pod is the pod. `Err` if the hatch leads nowhere.
pub(crate) fn behind(stations: &[Station], pos: TilePos) -> Result<Option<usize>, ()> {
    let index = stations.iter().position(|station| station.covers(pos));
    match index {
        Some(index) if stations[index].machine == Machine::Hatch => {
            if stations[index].joined {
                Ok(Some(0))
            } else {
                Err(())
            }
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

/// Whether a line begins on a tile and runs past a hatch, which has the tile on this
/// side. If anything else fills the line there, it doesn't begin with the hatch.
fn begins(belts: &Belts<ItemId>, stations: &[Station], pos: TilePos, side: Way) -> bool {
    let mut lanes = belts.lanes(pos);
    let (Some(lane), None) = (lanes.next(), lanes.next()) else {
        return false;
    };
    if lane.splits || lane.way.upright() == side.upright() {
        return false;
    }
    let behind = lane.way.back();
    let mut others = Way::ALL.into_iter().filter(|&other| other != lane.way);
    let joined = others.any(|other| {
        let mut lanes = belts.lanes(other.after(pos));
        lanes.any(|from| from.splits || from.way == other.back())
    });
    let fills = |station: &Station| match station.machine {
        Machine::Loader => station.ends()[1] == pos,
        Machine::Rig => station.covers(behind.after(pos)),
        Machine::Hatch => station.lets_out() && station.covers(behind.after(pos)),
        _ => false,
    };
    !joined && !stations.iter().any(fills)
}

impl Station {
    /// Whether this is a hatch that lets things out of storage.
    pub fn lets_out(&self) -> bool {
        self.joined && !self.outlet.is_empty()
    }
}

impl Mine {
    /// Whether a hatch here would fill the conveyor on this side of it.
    pub fn would_fill(&self, hatch: TilePos, side: Way) -> bool {
        let (belts, pos) = (&self.base.belts, side.after(hatch));
        leads_away(belts, pos, side) || begins(belts, &self.base.stations, pos, side)
    }

    /// The way that things come onto the conveyor on a tile, if its line begins there
    /// and a hatch beside it fills it.
    pub fn filled_from(&self, pos: TilePos) -> Option<Way> {
        let stations = &self.base.stations;
        Way::ALL.into_iter().find(|side| {
            let hatch = side.back().after(pos);
            let mut hatches = stations.iter().filter(|station| station.lets_out());
            hatches.any(|station| station.at == hatch)
                && begins(&self.base.belts, stations, pos, *side)
        })
    }

    /// Finds out which hatches are joined to the pod.
    pub(crate) fn join(&mut self) {
        let net = self.piped();
        let Some((pod, others)) = self.base.stations.split_first_mut() else {
            return;
        };
        for hatch in others {
            hatch.joined = hatch.machine == Machine::Hatch
                && around(hatch.at).any(|pos| net.has(pos) || pod.covers(pos));
        }
    }

    /// Whether a hatch on this tile would be joined to the pod.
    pub fn would_join(&self, at: TilePos) -> bool {
        let Some(pod) = self.base.stations.first() else {
            return false;
        };
        let net = self.piped();
        let mut near = around(at);
        near.any(|pos| net.has(pos) || pod.covers(pos))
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

    /// Fills the conveyors that lead away from hatches, and those that begin beside
    /// them.
    pub(crate) fn run_hatches(&mut self, belts: &mut Belts<ItemId>) {
        // Halfway through building or taking up a line that is to pass a hatch, it
        // may begin there for a moment.
        let settled = !matches!(
            self.stroke,
            Stroke::Lay(_) | Stroke::Clear(_) | Stroke::Wrench { .. }
        );
        for index in 1..self.base.stations.len() {
            let stations = &mut self.base.stations;
            if !stations[index].lets_out() {
                continue;
            }
            for way in Way::ALL {
                let pos = way.after(stations[index].at);
                let free = |lane: &Lane<ItemId>| !lane.splits && lane.ride.is_none();
                if !belts.lanes(pos).any(free)
                    || !(leads_away(belts, pos, way)
                        || settled && begins(belts, stations, pos, way))
                {
                    continue;
                }
                let Some((pod, others)) = stations.split_first_mut() else {
                    return;
                };
                let hatch = &mut others[index - 1];
                let Some(next) = hatch.outlet.next(way, &self.items, &pod.store) else {
                    break;
                };
                if belts.put_along(pos, way, next.1) && pod.store.take(next.1, 1).is_ok() {
                    hatch.outlet.went(way, next);
                }
            }
        }
    }

    /// Follows an order in a hatch's window. Returns whether it did anything, or
    /// `None` if the order isn't one for hatches.
    pub(crate) fn line_up(&mut self, index: usize, order: Order) -> Option<bool> {
        let hatch = &mut self.base.stations[index];
        let joined = hatch.joined;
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
            // The robot can put things in as well.
            Order::Put(item) if joined => {
                let load = self.load(0, item);
                self.haul(0, load) > 0
            }
            Order::PutAll if joined => {
                let loads = self.filling(0).into_iter();
                loads.map(|load| self.haul(0, load)).sum::<u64>() > 0
            }
            Order::Put(_) | Order::PutAll | Order::Cut(_) | Order::Lock(_) => false,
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
