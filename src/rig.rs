//! Auto drills, which dig up the ore around them, and charging posts.

use oxel_core::TICK_DT;
use oxel_inventory::ItemId;
use oxel_inventory::container::{Container, Rule, Slot, Stack};
use oxel_tiles::glam::DVec2;
use oxel_tiles::{Dig, Kind, TilePos};

use crate::base::{BURN, Machine, Station};
use crate::game::{Mine, Noise};
use crate::items::Items;

/// How many kinds of ore an auto drill keeps, and how much of each.
const BINS: usize = 4;
const BIN: u64 = 60;
/// How much coal it and a charging post take.
const COAL: u64 = 50;
/// How many ticks a piece of coal lasts an auto drill.
pub const LASTS: u32 = 20 * 60;
/// How much faster a charging post burns coal than a furnace.
pub const HUNGRY: u32 = 3;
/// How many ticks an auto drill waits before it looks for ore again.
const PAUSE: u32 = 60;

/// Where the coal goes in an auto drill and a charging post.
pub const TANK: usize = 0;

/// What an auto drill is up to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bore {
    /// It digs.
    Digging,
    /// It is out of coal.
    Cold,
    /// There is no room for what it would dig up next.
    Full,
    /// It has dug up everything it reaches.
    Done,
}

/// Room for coal, and for what an auto drill digs up.
pub(crate) fn bins(machine: Machine, items: &Items) -> Container {
    let coal = items.find("coal").into_iter().collect();
    let mut slots = vec![Slot::new(Rule::Only(coal), Some(COAL))];
    if machine == Machine::Rig {
        slots.extend((0..BINS).map(|_| Slot::new(Rule::Output, Some(BIN))));
    }
    Container::fixed(slots)
}

impl Station {
    /// The point that an auto drill reaches out from: the ground below it.
    pub fn mouth(&self) -> DVec2 {
        self.foot() + DVec2::new(0.0, 0.5)
    }

    /// Whether there is coal in it, or some still burns.
    fn has_coal(&self) -> bool {
        self.heat > 0 || self.store.get(TANK).is_some()
    }

    /// Burns coal for a tick. Returns whether there was any.
    fn stoke(&mut self, lasts: u32, by: u32) -> bool {
        if self.heat == 0 && self.store.take_from(TANK, 1).is_some() {
            self.heat = lasts;
        }
        let hot = self.heat > 0;
        self.heat = self.heat.saturating_sub(by);
        hot
    }
}

impl Mine {
    /// What an auto drill would dig up here, if it can.
    fn ore(&self, pos: TilePos) -> Option<ItemId> {
        let kind = self.grid.get(pos)?.front;
        let ore = self.strata.iter().any(|layer| layer.ores.contains(&kind));
        let soft = ore && self.tiles.get(kind).tier <= self.perks.rig.tier;
        if !soft || self.holds_up(pos) {
            return None;
        }
        self.piece(kind)
    }

    /// Every piece of ore that an auto drill reaches, with how far it is.
    fn ores(&self, station: &Station) -> impl Iterator<Item = (f64, TilePos, ItemId)> {
        let mouth = station.mouth();
        let (at, reach) = (TilePos::at(mouth), self.perks.reach);
        let far = reach.ceil() as i32;
        let around = (-far..=far).flat_map(move |y| (-far..=far).map(move |x| at.offset(x, y)));
        around.filter_map(move |pos| {
            let away = pos.center().distance(mouth);
            let item = (away <= reach).then(|| self.ore(pos))??;
            Some((away, pos, item))
        })
    }

    /// How much of each kind of ore an auto drill still reaches, lowest tier
    /// first.
    pub fn ores_near(&self, station: &Station) -> Vec<(ItemId, u64)> {
        let mut found: Vec<(ItemId, u64)> = Vec::new();
        for (_, _, item) in self.ores(station) {
            match found.binary_search_by_key(&item, |ore| ore.0) {
                Ok(at) => found[at].1 += 1,
                Err(at) => found.insert(at, (item, 1)),
            }
        }
        found
    }

    /// The tile that an auto drill digs at, or would.
    fn goal(&self, station: &Station) -> Option<TilePos> {
        if let Some(pos) = station.goal.filter(|&pos| self.ore(pos).is_some()) {
            return Some(pos);
        }
        let nearest = self.ores(station).min_by(|a, b| a.0.total_cmp(&b.0));
        nearest.map(|(_, pos, _)| pos)
    }

    /// Whether an auto drill has room for what it digs up here.
    fn stows(&self, station: &Station, pos: TilePos) -> bool {
        let piece = self.ore(pos).map(|item| Stack::new(item, 1));
        piece.is_some_and(|piece| station.store.can_make(&self.items, &[piece]))
    }

    /// What an auto drill is up to.
    pub fn bore(&self, station: &Station) -> Bore {
        match self.goal(station) {
            None => Bore::Done,
            Some(pos) if !self.stows(station, pos) => Bore::Full,
            Some(_) if !station.has_coal() => Bore::Cold,
            Some(_) => Bore::Digging,
        }
    }

    /// Runs the auto drill with this number for a tick.
    pub(crate) fn run_rig(&mut self, index: usize, tick: u64) {
        let station = &self.base.stations[index];
        // Without a goal, `done` counts down to the next look around.
        if station.goal.is_none() && station.done > 0 {
            self.base.stations[index].done -= 1;
            return;
        }
        let goal = self.goal(station);
        let stows = goal.is_some_and(|pos| self.stows(station, pos));
        let station = &mut self.base.stations[index];
        station.goal = goal;
        station.done = 0;
        let Some(pos) = goal else {
            station.done = PAUSE;
            return;
        };
        if !stows || !station.stoke(LASTS, 1) {
            return;
        }
        station.done = 1;
        let tool = self.perks.rig;
        let done = self
            .digs
            .dig(&mut self.grid, &self.tiles, pos, tool, TICK_DT, tick);
        if let Dig::Broke(kind) = done {
            self.say(Noise::Break, pos.center(), kind);
            let station = &mut self.base.stations[index];
            station.goal = None;
            station.done = 0;
            if let Some(item) = self.piece(kind) {
                let store = &mut self.base.stations[index].store;
                let kept = store.make(&self.items, Stack::new(item, 1));
                debug_assert!(kept.is_ok(), "there was room for it");
            }
        }
    }

    /// Whether a charging post with coal in it charges the robot. It burns some
    /// if so.
    pub(crate) fn run_posts(&mut self, near: impl Fn(&Station) -> bool) -> bool {
        let mut charges = false;
        for station in &mut self.base.stations {
            if station.machine == Machine::Post {
                let on = !charges && near(station) && station.stoke(BURN, HUNGRY);
                station.done = u32::from(on);
                charges |= on;
            }
        }
        charges
    }

    /// The kinds of tile that count as ore.
    pub fn is_ore(&self, kind: Kind) -> bool {
        self.strata.iter().any(|layer| layer.ores.contains(&kind))
    }
}
