//! Auto drills, which bring up ore from a node for as long as they have coal, and
//! charging posts.

use oxel_core::TICK_DT;
use oxel_inventory::ItemId;
use oxel_inventory::container::{Container, Rule, Slot, Stack};
use oxel_tiles::Kind;

use crate::base::{BURN, Machine, Station};
use crate::game::Mine;
use crate::items::Items;

/// How many pieces an auto drill keeps.
const BIN: u64 = 200;
/// How much coal it and a charging post take.
const COAL: u64 = 50;
/// How many ticks a piece of coal lasts an auto drill.
pub const LASTS: u32 = 20 * 60;
/// How much faster a charging post burns coal than a furnace.
pub const HUNGRY: u32 = 3;

/// Where the coal goes in an auto drill and a charging post.
pub const TANK: usize = 0;
/// Where an auto drill keeps what it brings up.
pub const STASH: usize = 1;

/// What an auto drill is up to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bore {
    /// It digs.
    Digging,
    /// It is out of coal.
    Cold,
    /// There is no room for what it would dig up next.
    Full,
    /// It isn't good enough for what is below it.
    Hard,
}

/// Room for coal, and for what an auto drill brings up.
pub(crate) fn bins(machine: Machine, items: &Items) -> Container {
    let coal = items.find("coal").into_iter().collect();
    let mut slots = vec![Slot::new(Rule::Only(coal), Some(COAL))];
    if machine == Machine::Rig {
        slots.push(Slot::new(Rule::Output, Some(BIN)));
    }
    Container::fixed(slots)
}

impl Station {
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
    /// What an auto drill brings up, and how many ticks a piece of it takes. It
    /// is nothing if the drill isn't good enough.
    pub fn yields(&self, station: &Station) -> Option<(ItemId, u32)> {
        let ore = self.node_under(station)?.ore;
        let tile = self.tiles.get(ore);
        let speed = self.perks.rig.speed(tile);
        let ticks = (tile.hardness / speed / TICK_DT).round() as u32;
        (speed > 0.0).then_some((self.piece(ore)?, ticks.max(1)))
    }

    /// Whether an auto drill has room for another piece of this.
    fn stows(&self, station: &Station, item: ItemId) -> bool {
        (station.store).can_make(&self.items, &[Stack::new(item, 1)])
    }

    /// What an auto drill is up to.
    pub fn bore(&self, station: &Station) -> Bore {
        match self.yields(station) {
            None => Bore::Hard,
            Some((item, _)) if !self.stows(station, item) => Bore::Full,
            Some(_) if !station.has_coal() => Bore::Cold,
            Some(_) => Bore::Digging,
        }
    }

    /// Runs the auto drill with this number for a tick. Coal feeds the fire
    /// first.
    pub(crate) fn run_rig(&mut self, index: usize) {
        let station = &self.base.stations[index];
        let ready = (self.yields(station)).filter(|&(item, _)| self.stows(station, item));
        let station = &mut self.base.stations[index];
        let Some((item, ticks)) = ready else {
            station.done = 0;
            return;
        };
        if !station.stoke(LASTS, 1) {
            return;
        }
        station.done += 1;
        if station.done > ticks {
            station.done = 1;
            let kept = station.store.make(&self.items, Stack::new(item, 1));
            debug_assert!(kept.is_ok(), "there was room for it");
        }
    }

    /// Packs up auto drills that stand on no node, as they could in version 5,
    /// and leaves them in the pod.
    pub(crate) fn gather_rigs(&mut self) {
        let stations = std::mem::take(&mut self.base.stations);
        let (lost, mut stations): (Vec<Station>, Vec<Station>) =
            stations.into_iter().partition(|station| {
                station.machine == Machine::Rig && self.node_under(station).is_none()
            });
        if let Some(pod) = stations.first_mut() {
            for station in lost {
                let kit = self.kit(Machine::Rig).map(|kit| Stack::new(kit, 1));
                for stack in kit.into_iter().chain(station.store.stacks().copied()) {
                    pod.store.put_some(&self.items, stack);
                }
            }
        }
        self.base.stations = stations;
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
