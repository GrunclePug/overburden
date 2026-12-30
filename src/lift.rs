//! Winches: a car in a shaft that the robot dug, which goes farther down with
//! every length that is put into the winch.

use oxel_core::TICK_DT;
use oxel_inventory::container::{Container, Rule, Slot, Stack};
use oxel_tiles::glam::DVec2;
use oxel_tiles::{Floor, Kind, Shape, TilePos, Way};
use serde::{Deserialize, Serialize};

use crate::base::{Machine, Station};
use crate::game::{Mine, Noise};
use crate::hatch::Outlet;
use crate::items::Length;
use crate::world::SURFACE;

/// How many tiles tall the car is. It is two wide and hangs in the middle.
pub const TALL: i32 = 3;
/// The winch's columns that stand on the ground, and those of the shaft.
const LEGS: [i32; 2] = [0, 3];
const SHAFT: [i32; 2] = [1, 2];
/// Speed that the car gains or loses in a second.
const ACCEL: f64 = 30.0;
/// How fast the robot is put in the middle of a car that wants to leave, in
/// tiles per tick.
const TUCK: f64 = 0.15;

/// The car of a winch. Places are in tiles below the winch's foot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Lift {
    /// How long it is, as an index into [`Mine::lengths`].
    pub length: usize,
    /// Where the car's floor is.
    pub y: f64,
    /// Where it was before the last tick, for drawing between ticks.
    pub prev: f64,
    /// How fast it goes down, in tiles per second.
    pub vel: f64,
    /// Where it goes by itself.
    pub to: Option<f64>,
}

impl Lift {
    /// Moves for one tick, by hand if `hand` is 1 for down or -1 for up, and no
    /// farther down than `bottom`. Returns whether it arrived somewhere.
    fn run(&mut self, hand: f64, bottom: f64, speed: f64) -> bool {
        self.prev = self.y;
        let end = if hand != 0.0 {
            self.to = None;
            if hand > 0.0 { bottom } else { 0.0 }
        } else if let Some(to) = self.to {
            to.clamp(0.0, bottom)
        } else if self.vel != 0.0 {
            // Let go of: it stops at the next whole tile that it can.
            let stop = self.y + self.vel * self.vel.abs() / (2.0 * ACCEL);
            let whole = if self.vel > 0.0 {
                stop.ceil()
            } else {
                stop.floor()
            };
            self.to = Some(whole.clamp(0.0, bottom));
            whole.clamp(0.0, bottom)
        } else {
            return false;
        };
        let gap = end - self.y;
        if gap == 0.0 {
            self.vel = 0.0;
            self.to = None;
            return false;
        }
        let way = gap.signum();
        // It brakes in time for the end.
        let top = speed.min((2.0 * ACCEL * gap.abs()).sqrt());
        self.vel = if self.vel * way >= 0.0 {
            way * (self.vel.abs() + ACCEL * TICK_DT).min(top)
        } else {
            self.vel + way * ACCEL * TICK_DT
        };
        let by = self.vel * TICK_DT;
        if by * way >= gap.abs() {
            self.y = end;
            self.vel = 0.0;
            self.to = None;
            return true;
        }
        self.y += by;
        false
    }
}

/// Somewhere that a winch's car can stop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stop {
    /// How many tiles below the winch's foot it is, for
    /// [`crate::base::Order::Go`].
    pub to: u32,
    /// How deep that is, in tiles below the grass.
    pub depth: i32,
    /// The layer that begins here, as an index into [`Mine::strata`]. The top
    /// and the bottom have none.
    pub layer: Option<usize>,
    /// Whether the car gets there yet.
    pub open: bool,
}

/// Where a car goes when the player asks for it without saying where.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trip {
    /// To the robot.
    Here(u32),
    /// With the robot to the top.
    Up,
    /// With the robot to the bottom.
    Down(u32),
}

impl Trip {
    /// Where that is, in tiles below the winch's foot.
    pub fn to(self) -> u32 {
        match self {
            Self::Here(to) | Self::Down(to) => to,
            Self::Up => 0,
        }
    }
}

/// Room for what the next length takes, and for nothing if there is none.
fn room(next: Option<&Length>) -> Container {
    let takes = next.iter().flat_map(|length| &length.takes);
    let slot = |&(item, count): &(_, u64)| Slot::new(Rule::Only(vec![item]), Some(count));
    Container::fixed(takes.map(slot).collect())
}

impl Station {
    /// A winch with its first length and the car at the top.
    pub fn winch(at: TilePos, lengths: &[Length]) -> Self {
        Self {
            machine: Machine::Winch,
            at,
            store: room(lengths.get(1)),
            heat: 0,
            done: 0,
            lift: Some(Lift::default()),
            way: Way::default(),
            outlet: Outlet::default(),
            last: None,
            joined: false,
        }
    }

    /// The middle of its car's floor, `alpha` of the way from the last tick to
    /// this one, if it has a car.
    pub fn car(&self, alpha: f64) -> Option<DVec2> {
        let lift = self.lift.as_ref()?;
        let y = lift.prev + (lift.y - lift.prev) * alpha;
        Some(self.foot() + DVec2::new(0.0, y))
    }

    /// The floor of its car.
    fn floor(&self) -> Option<Floor> {
        let lift = self.lift.as_ref()?;
        let foot = self.foot();
        Some(Floor {
            left: foot.x - 1.0,
            right: foot.x + 1.0,
            y: foot.y + lift.y,
            was: foot.y + lift.prev,
        })
    }

    /// Where the shaft begins: its left tile right below the winch.
    fn shaft(&self) -> TilePos {
        let [_, h] = self.machine.size();
        self.at.offset(SHAFT[0], h)
    }

    /// Whether a tile is in the way of its car, or of the ropes above that.
    pub(crate) fn hauls(&self, pos: TilePos) -> bool {
        let Some(floor) = self.floor() else {
            return false;
        };
        let top = self.shaft();
        let across = (top.x..top.x + 2).contains(&pos.x);
        across && pos.y >= top.y && f64::from(pos.y) < floor.y
    }
}

impl Mine {
    /// How far down a winch goes now, if it is one.
    pub fn length(&self, station: &Station) -> Option<&Length> {
        self.lengths.get(station.lift.as_ref()?.length)
    }

    /// The next length of a winch, which it takes what is in its store for.
    pub fn next_length(&self, station: &Station) -> Option<&Length> {
        self.lengths.get(station.lift.as_ref()?.length + 1)
    }

    /// How many tiles below a winch are free for its car, of those it reaches.
    fn clear(&self, station: &Station) -> u32 {
        let reach = self.length(station).map_or(0, |length| length.reach);
        let top = station.shaft();
        let open = |pos| {
            let inside = self.grid.get(pos).is_some();
            inside && self.grid.shape(&self.tiles, pos) == Shape::Open
        };
        let mut rows = (0..reach).zip(0..);
        let end = rows.find(|&(_, y)| !(open(top.offset(0, y)) && open(top.offset(1, y))));
        end.map_or(reach, |(row, _)| row)
    }

    /// How far down a winch's car can go: as far as the winch reaches and the
    /// shaft is dug.
    pub fn bottom(&self, station: &Station) -> u32 {
        self.clear(station)
    }

    /// Whether the shaft ends before the winch does. Digging on makes it go
    /// farther.
    pub fn blocked(&self, station: &Station) -> bool {
        let reach = self.length(station).map_or(0, |length| length.reach);
        self.clear(station) < reach
    }

    /// How deep a place below a winch's foot is, in tiles below the grass.
    pub fn depth_below(&self, station: &Station, to: u32) -> i32 {
        let row = station.shaft().y - SURFACE;
        row.saturating_add_unsigned(to).max(0)
    }

    /// Where a winch's car stops: at the top, where each layer begins, and at
    /// the bottom. Layers that it doesn't reach yet come last.
    pub fn stops(&self, station: &Station) -> Vec<Stop> {
        let bottom = self.bottom(station);
        let foot = station.shaft().y;
        let stop = |to: u32, layer: Option<usize>| Stop {
            to,
            depth: self.depth_below(station, to),
            layer,
            open: to <= bottom,
        };
        let mut stops = vec![stop(0, None)];
        for (index, layer) in self.strata.iter().enumerate() {
            let to = u32::try_from(SURFACE + layer.from - foot).unwrap_or(0);
            if to > 0 && index > 0 {
                stops.push(stop(to, Some(index)));
            }
        }
        let open = stops.partition_point(|stop| stop.open);
        if stops[open - 1].to < bottom {
            stops.insert(open, stop(bottom, None));
        }
        stops
    }

    /// Where a winch's car goes when it is asked for, unless it is there.
    pub fn trip(&self, index: usize) -> Option<Trip> {
        let station = self.base.stations.get(index)?;
        let lift = station.lift.as_ref()?;
        let bottom = self.bottom(station);
        if self.base.riding == Some(index) {
            return if lift.y > 0.5 {
                Some(Trip::Up)
            } else {
                (bottom > 0).then_some(Trip::Down(bottom))
            };
        }
        let level = self.body.feet().y - station.foot().y;
        let level = level.round().clamp(0.0, f64::from(bottom));
        let there = lift.to.unwrap_or(lift.y);
        ((there - level).abs() > 0.5).then_some(Trip::Here(level as u32))
    }

    /// The winch whose car Use would call: the robot is at its shaft and the
    /// car is elsewhere.
    pub fn callable(&self) -> Option<usize> {
        if self.landing() || self.nearby().is_some() {
            return None;
        }
        let feet = self.body.feet();
        let far = |station: &Station| {
            let below = feet.y - station.foot().y;
            let within = (0.0..=f64::from(self.bottom(station)) + 0.5).contains(&below);
            let aside = ((feet.x - station.foot().x).abs() - 1.0).max(0.0);
            (within && aside <= crate::camp::NEAR).then_some(aside)
        };
        let winches = self.base.stations.iter().enumerate();
        winches
            .filter(|(_, station)| station.machine == Machine::Winch)
            .filter_map(|(index, station)| Some((index, far(station)?)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(index, _)| index)
    }

    /// Sends a winch's car somewhere below its foot. Returns whether it goes.
    pub(crate) fn send(&mut self, index: usize, to: u32) -> bool {
        let Some(station) = self.base.stations.get(index) else {
            return false;
        };
        let to = f64::from(to.min(self.bottom(station)));
        let lift = self.base.stations[index].lift.as_mut();
        let Some(lift) = lift.filter(|lift| lift.to.unwrap_or(lift.y) != to) else {
            return false;
        };
        lift.to = Some(to);
        true
    }

    /// Whether the robot is in a car that is going somewhere.
    pub(crate) fn carried(&self) -> bool {
        let ride = self.base.riding.and_then(|i| self.base.stations.get(i));
        let lift = ride.and_then(|station| station.lift.as_ref());
        lift.is_some_and(|lift| lift.vel != 0.0 || lift.to.is_some())
    }

    /// Moves every car. `hand` is which way the robot drives the one it is in:
    /// down (1), up (-1) or nowhere.
    pub(crate) fn run_lifts(&mut self, hand: f64) {
        for index in 0..self.base.stations.len() {
            let station = &self.base.stations[index];
            let (Some(mut lift), Some(length)) = (station.lift, self.length(station)) else {
                continue;
            };
            let speed = length.speed;
            let bottom = f64::from(self.bottom(station));
            let (middle, foot) = (station.foot().x, station.foot());
            let riding = self.base.riding == Some(index);
            let hand = if riding { hand } else { 0.0 };
            let before = lift;
            let arrived = lift.run(hand, bottom, speed);
            let by = lift.y - before.y;
            if riding && by != 0.0 {
                // The robot stands inside before it goes.
                let aside = self.body.pos.x - middle;
                let over = aside.abs() - (1.0 - self.body.half.x);
                let tuck = -aside.signum() * over.clamp(0.0, TUCK);
                self.body.pos.x += tuck;
                let up = DVec2::new(0.0, by);
                if over > TUCK || !self.body.fits(&self.grid, &self.tiles, up) {
                    lift = before;
                    lift.prev = lift.y;
                    lift.vel = 0.0;
                }
            }
            if arrived && lift.y != before.y {
                self.say(Noise::Stop, foot + DVec2::new(0.0, lift.y), Kind::AIR);
            }
            self.base.stations[index].lift = Some(lift);
        }
    }

    /// Puts the robot on the car that it stands in, after it moved.
    pub(crate) fn board(&mut self) {
        self.base.riding = None;
        for (index, station) in self.base.stations.iter().enumerate() {
            let Some(floor) = station.floor() else {
                continue;
            };
            if self.body.stand_on(floor, &self.grid, &self.tiles) {
                self.base.riding = Some(index);
                break;
            }
        }
        if self.carried()
            && let Some(station) = self.base.riding.and_then(|i| self.base.stations.get(i))
        {
            // Nobody gets out on the way.
            let room = 1.0 - self.body.half.x;
            let middle = station.foot().x;
            let x = self.body.pos.x.clamp(middle - room, middle + room);
            if x != self.body.pos.x {
                self.body.pos.x = x;
                self.body.vel.x = 0.0;
            }
        }
    }

    /// Makes a winch longer if everything for it is in. Returns whether it did.
    pub(crate) fn extend(&mut self, index: usize) -> bool {
        let Some(station) = self.base.stations.get(index) else {
            return false;
        };
        let Some(next) = self.next_length(station) else {
            return false;
        };
        let done = |&(item, count): &(_, u64)| station.store.count(item) >= count;
        if !next.takes.iter().all(done) {
            return false;
        }
        let foot = station.foot();
        let station = &mut self.base.stations[index];
        if let Some(lift) = &mut station.lift {
            lift.length += 1;
            station.store = room(self.lengths.get(lift.length + 1));
        }
        self.say(Noise::Extend, foot, Kind::AIR);
        true
    }

    /// Everything that was put into a winch's lengths so far.
    pub(crate) fn spent(&self, station: &Station) -> Vec<Stack> {
        let built = station.lift.as_ref().map_or(0, |lift| lift.length);
        let lengths = self.lengths.iter().take(built + 1);
        let takes = lengths.flat_map(|length| &length.takes);
        takes.map(|&(item, n)| Stack::new(item, n)).collect()
    }

    /// Makes a saved winch agree with the lengths there are now.
    pub(crate) fn refit(&self, station: &mut Station) {
        let Some(lift) = &mut station.lift else {
            return;
        };
        lift.length = lift.length.min(self.lengths.len() - 1);
        let old = std::mem::replace(&mut station.store, room(self.lengths.get(lift.length + 1)));
        for stack in old.stacks() {
            station.store.put_some(&self.items, *stack);
        }
    }

    /// Whether the legs of a winch find ground, or a place for some: at the edge
    /// of a shaft that is a little wide, or for one leg over a step down.
    fn footing(&self, at: TilePos) -> bool {
        let [_, h] = Machine::Winch.size();
        let solid = |pos| self.grid.solid(&self.tiles, pos);
        let legs = [(LEGS[0], -1), (LEGS[1], 1)].map(|(x, away)| {
            let pos = at.offset(x, h);
            let beside = pos.offset(away, 0);
            let edge = !solid(beside.offset(0, -1));
            let firm = solid(pos) || edge && solid(beside);
            (firm, firm || edge && solid(pos.offset(0, 1)))
        });
        legs.iter().any(|leg| leg.0) && legs.iter().all(|leg| leg.1)
    }

    /// Where the winch in hand would go, and whether it can: over the shaft
    /// under the pointer, or on the ground there.
    pub(crate) fn winch_site(&self) -> (TilePos, bool) {
        let machine = Machine::Winch;
        let [w, h] = machine.size();
        let aim = TilePos::at(self.body.pos + self.aim.offset());
        let fits = |at: TilePos| self.has_room(machine, at) && self.footing(at);
        let dug = |at: TilePos| {
            let open = |x| !self.grid.solid(&self.tiles, at.offset(x, h));
            SHAFT.into_iter().all(open)
        };
        let base = aim.offset(-(w / 2), 1 - h);
        let near = [0, 1, -1, 2, -2, 3, -3, 4, -4, 5, -5]
            .into_iter()
            .flat_map(|y| [0, 1, -1].map(|x| base.offset(x, y)));
        let mut fitting = near.filter(|&at| fits(at));
        let first = fitting.next();
        let best = first
            .filter(|&at| dug(at))
            .or_else(|| fitting.find(|&at| dug(at)));
        match best.or(first) {
            Some(at) => (at, self.in_reach(machine, at)),
            None => (base, false),
        }
    }

    /// Puts ground under the legs of a winch where there is none.
    pub(crate) fn lay_footing(&mut self, at: TilePos) {
        let [_, h] = Machine::Winch.size();
        for x in LEGS {
            let pos = at.offset(x, h);
            if !self.grid.solid(&self.tiles, pos) {
                self.grid.set_front(pos, self.grass.dirt);
            }
        }
    }
}
