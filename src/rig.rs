//! Auto drills, which bring up ore from a node for as long as they have coal, and
//! charging posts.

use oxel_core::TICK_DT;
use oxel_inventory::ItemId;
use oxel_inventory::container::{Container, Rule, Slot, Stack};
use oxel_tiles::Kind;

use crate::base::{BURN, Machine, Station};
use crate::flow::Flow;
use crate::game::Mine;
use crate::items::Items;

/// How many pieces an auto drill keeps.
const BIN: u64 = 200;
/// How much coal it and a charging post take.
const COAL: u64 = 50;
/// How much of the coal that it brings up an auto drill keeps for its fire.
pub const KEEP: u64 = 10;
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
    /// Puts a piece that an auto drill brought up where it belongs, and returns
    /// whether there was room. The first few pieces of coal go to the fire.
    fn stash(&mut self, items: &Items, item: ItemId) -> bool {
        let tank = &self.store.slots()[TANK];
        let there = tank.stack.map_or(0, |stack| stack.count);
        let spare = if tank.rule.takes(item) && there >= KEEP {
            tank.most.unwrap_or(there).saturating_sub(there)
        } else {
            0
        };
        // What a machine makes goes to the first slot that takes it, so that
        // one is full while the piece goes in.
        let kept = self.store.make(items, Stack::new(item, spare + 1)).is_ok();
        if kept && spare > 0 {
            self.store.take_from(TANK, spare);
        }
        kept
    }

    /// Whether there is coal in it, or some still burns.
    pub(crate) fn has_coal(&self) -> bool {
        self.heat > 0 || self.store.get(TANK).is_some()
    }

    /// Burns coal for a tick. Returns whether there was any.
    fn stoke(&mut self, lasts: u32, by: u32, flow: &mut Flow) -> bool {
        if self.heat == 0
            && let Some(coal) = self.store.take_from(TANK, 1)
        {
            self.heat = lasts;
            flow.used(coal.item, coal.count);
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
        let node = self.node_under(station)?;
        let speed = self.perks.rig.speed(self.tiles.get(node.ore));
        let hardness = self.tiles.get(node.tile).hardness;
        let ticks = (hardness / speed / TICK_DT).round() as u32;
        (speed > 0.0).then_some((self.piece(node.ore)?, ticks.max(1)))
    }

    /// Whether an auto drill has room for another piece of this.
    fn stows(&self, station: &Station, item: ItemId) -> bool {
        station.clone().stash(&self.items, item)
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

    /// Runs the auto drill with this number for a tick.
    pub(crate) fn run_rig(&mut self, index: usize) {
        let station = &self.base.stations[index];
        let ready = (self.yields(station)).filter(|&(item, _)| self.stows(station, item));
        let flow = &mut self.base.flow;
        let station = &mut self.base.stations[index];
        let Some((item, ticks)) = ready else {
            station.done = 0;
            return;
        };
        if !station.stoke(LASTS, 1, flow) {
            return;
        }
        station.done += 1;
        if station.done > ticks {
            station.done = 1;
            let kept = station.stash(&self.items, item);
            debug_assert!(kept, "there was room for it");
            flow.made(item, 1);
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
        let flow = &mut self.base.flow;
        for station in &mut self.base.stations {
            if station.machine == Machine::Post {
                let on = !charges && near(station) && station.stoke(BURN, HUNGRY, flow);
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
