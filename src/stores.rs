//! Storage. The pod keeps any number of anything, and whatever the robot
//! builds, studies or fills takes from the hold first and then from there.

use oxel_inventory::ItemId;
use oxel_inventory::container::{Container, Rule, Stack};

use crate::base::{IN, Machine, Station};
use crate::game::Mine;

/// So many of an item that go into a station.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Load {
    /// The item.
    pub item: ItemId,
    /// How many come from the hold.
    pub hold: u64,
    /// And how many from storage.
    pub storage: u64,
}

impl Load {
    /// How many that is.
    pub fn count(&self) -> u64 {
        self.hold + self.storage
    }
}

impl Mine {
    /// How many of an item there are to use: in the hold and in storage.
    pub fn supply(&self, item: ItemId) -> u64 {
        self.hold.count(item) + self.stored(item)
    }

    /// How many of an item are in storage.
    pub fn stored(&self, item: ItemId) -> u64 {
        let pod = self.base.stations.first();
        pod.map_or(0, |pod| pod.store.count(item))
    }

    /// The hold and storage without all of this, if it is there.
    pub(crate) fn without(&self, takes: &[(ItemId, u64)]) -> Option<(Container, Container)> {
        let mut hold = self.hold.clone();
        let mut store = self.base.stations.first()?.store.clone();
        for &(item, count) in takes {
            let carried = hold.count(item).min(count);
            hold.take(item, carried).ok()?;
            store.take(item, count - carried).ok()?;
        }
        Some((hold, store))
    }

    /// As many of an item as go into a station now. The pod itself only takes
    /// what is in the hold.
    pub fn load(&self, station: usize, item: ItemId) -> Load {
        // What a loader has in its arm is not for the robot.
        let takes = |station: &&Station| station.machine != Machine::Loader;
        let to = self.base.stations.get(station).filter(takes);
        let room = to.map_or(0, |station| {
            station.store.room(&self.items, &Stack::new(item, 1))
        });
        let hold = self.hold.count(item).min(room);
        let storage = match station {
            0 => 0,
            _ => self.stored(item).min(room - hold),
        };
        Load {
            item,
            hold,
            storage,
        }
    }

    /// The ore that a furnace gets when it is filled up: more of what is in it,
    /// or the one that it is locked to. Otherwise it is the best in the hold,
    /// and the best in storage if the hold has none.
    fn fuse(&self, station: usize) -> Option<ItemId> {
        let slot = self.base.stations.get(station)?.store.slots().get(IN)?;
        if let Some(stack) = slot.stack {
            return Some(stack.item);
        }
        if let Some(only) = slot.only(&self.items) {
            return Some(only);
        }
        let recipes = self.recipes.iter().rev().filter(|recipe| !recipe.by_hand);
        let ores: Vec<(ItemId, u64)> = recipes.map(|recipe| recipe.takes).collect();
        let held = |item: ItemId| self.hold.count(item);
        // Enough for a batch, unless there is nothing better.
        let batch = |have: &dyn Fn(ItemId) -> u64| {
            let mut ores = ores.iter();
            ores.find(|&&(item, n)| have(item) >= n).map(|ore| ore.0)
        };
        batch(&held)
            .or_else(|| batch(&|item| self.supply(item)))
            .or_else(|| ores.iter().map(|ore| ore.0).find(|&item| held(item) > 0))
    }

    /// What goes into a station when it is filled up, and where from.
    pub fn filling(&self, station: usize) -> Vec<Load> {
        let machine = self.base.stations.get(station).map(|s| s.machine);
        let items = match machine {
            Some(Machine::Furnace) => {
                let coal = self.items.find("coal");
                self.fuse(station).into_iter().chain(coal).collect()
            }
            _ => self.items.iter().map(|(item, _)| item).collect::<Vec<_>>(),
        };
        let loads = items.into_iter().map(|item| self.load(station, item));
        loads.filter(|load| load.count() > 0).collect()
    }

    /// Brings a load to its station. Returns how many of it got there.
    pub(crate) fn haul(&mut self, station: usize, load: Load) -> u64 {
        let Some((pod, others)) = self.base.stations.split_first_mut() else {
            return 0;
        };
        let (items, item) = (&self.items, load.item);
        let Some(index) = station.checked_sub(1) else {
            let to = &mut pod.store;
            return self.hold.move_to(items, to, item, load.hold);
        };
        let Some(to) = others.get_mut(index) else {
            return 0;
        };
        self.hold.move_to(items, &mut to.store, item, load.hold)
            + pod.store.move_to(items, &mut to.store, item, load.storage)
    }

    /// Lets a furnace take only one kind of ore, or a loader only one item, or any
    /// again. What a furnace had of others goes to storage. Returns whether
    /// anything changed.
    pub(crate) fn lock(&mut self, station: usize, item: Option<ItemId>) -> bool {
        let Some((pod, others)) = self.base.stations.split_first_mut() else {
            return false;
        };
        let station = station.checked_sub(1).and_then(|i| others.get_mut(i));
        let picky =
            |station: &&mut Station| matches!(station.machine, Machine::Furnace | Machine::Loader);
        let Some(furnace) = station.filter(picky) else {
            return false;
        };
        if furnace.machine == Machine::Loader {
            // What its arm holds still goes where it was going.
            let filter = item.map(|item| Rule::Only(vec![item]));
            let changed = furnace.store.slots()[0].filter != filter;
            return changed && furnace.store.set_filter(0, filter);
        }
        let slot = &furnace.store.slots()[IN];
        let filter = item.map(|item| Rule::Only(vec![item]));
        if slot.filter == filter || item.is_some_and(|item| !slot.rule.takes(item)) {
            return false;
        }
        let other = slot.stack.map(|stack| stack.item);
        if let Some(other) = other.filter(|&other| item.is_some_and(|item| item != other)) {
            let to = &mut pod.store;
            furnace.store.move_to(&self.items, to, other, u64::MAX);
            furnace.done = 0;
        }
        furnace.store.set_filter(IN, filter)
    }
}
