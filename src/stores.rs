//! Storage. The pod keeps any number of anything, and whatever the robot
//! builds, studies or fills takes from the hold first and then from there.

use oxel_inventory::container::{Container, Item as Entry, Rule, Stack};
use oxel_inventory::{Filter, ItemId};

use crate::base::{IN, Station};
use crate::game::Mine;
use crate::items::{Item, Items, Recipe};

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

/// The heaviest thing that the last bit of room in the hold is enough for, in
/// kilograms.
const SMALL: u64 = 12;

/// How many a click takes out of storage with [`Act::Whole`] held.
pub const ARMFUL: u64 = 100;

/// Whether one more of an item goes in the hold. As long as there is any room, a
/// small one does, or else a kilogram could be left that nothing fits in.
pub(crate) fn has_room(hold: &Container, items: &Items, item: ItemId) -> bool {
    let small = items.get(item).is_some_and(|item| item.weight <= SMALL);
    let some = || hold.limit().is_none_or(|limit| hold.weight(items) < limit);
    hold.room(items, &Stack::new(item, 1)) > 0 || small && some()
}

/// Puts one of an item in the hold, if there is room as [`has_room`] says.
pub(crate) fn stow(hold: &mut Container, items: &Items, item: ItemId) -> bool {
    if !has_room(hold, items, item) {
        return false;
    }
    let limit = hold.limit();
    hold.set_limit(None);
    let done = hold.put(items, Stack::new(item, 1)).is_ok();
    hold.set_limit(limit);
    done
}

/// Takes up to so many of an item out of a station, as many as fit in the hold.
/// Returns how many that is.
pub(crate) fn fetch(
    station: &mut Station,
    items: &Items,
    hold: &mut Container,
    item: ItemId,
    count: u64,
) -> u64 {
    let moved = station.store.move_to(items, hold, item, count);
    let more = moved < count && station.store.count(item) > 0 && stow(hold, items, item);
    moved + u64::from(more && station.store.take(item, 1).is_ok())
}

/// The parts that the robot has with it to build with: all that is there to be put
/// down and isn't heavy, but no bricks, of which there can be any number.
pub fn parts(items: &Items) -> impl Iterator<Item = ItemId> {
    let part = |item: &Entry<Item>| item.kind.group.is_none() && item.weight <= SMALL;
    items
        .iter()
        .filter(move |(_, item)| part(item))
        .map(|(id, _)| id)
}

impl Mine {
    /// How many of an item a click takes out of storage: a handful, or one if it is
    /// something to be set up. With [`Act::Whole`] held it is up to [`ARMFUL`], and
    /// with [`Act::Precise`] all.
    pub fn handful(&self, item: ItemId) -> u64 {
        const HANDFUL: u64 = 10;
        let one = (self.items.get(item))
            .is_some_and(|item| item.kind.group.is_none() && item.weight >= HANDFUL / 2);
        match (self.all, self.whole) {
            (true, _) => u64::MAX,
            (_, true) => ARMFUL,
            _ if one => 1,
            _ => HANDFUL,
        }
    }

    /// How many of an item there are to use: in the hold and in storage.
    pub fn supply(&self, item: ItemId) -> u64 {
        self.hold.count(item) + self.stored(item)
    }

    /// How many of an item are in storage.
    pub fn stored(&self, item: ItemId) -> u64 {
        let pod = self.base.stations.first();
        pod.map_or(0, |pod| pod.store.count(item))
    }

    /// Puts things in storage, which has room for any number of them.
    pub(crate) fn put_away(&mut self, stack: Stack) {
        if let Some(pod) = self.base.stations.first_mut() {
            pod.store.put_some(&self.items, stack);
        }
    }

    /// How many more of an item go in the hold. The last one may be a bit too heavy
    /// for what room there is.
    pub fn room(&self, item: ItemId) -> u64 {
        let room = self.hold.room(&self.items, &Stack::new(item, 1));
        let weight = self.items.get(item).map_or(0, |item| item.weight);
        let left = self.capacity().saturating_sub(self.kg());
        let more = weight <= SMALL && left > room.saturating_mul(weight);
        room.saturating_add(u64::from(more))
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
        let takes = |station: &&Station| !station.machine.is_small();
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
        let goes = |recipe: &&Recipe| !recipe.by_hand && slot.takes(&self.items, recipe.takes.0);
        let recipes = self.recipes.iter().rev().filter(goes);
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
            Some(machine) if machine.smelts() => {
                let coal = self.items.find("coal");
                self.fuse(station).into_iter().chain(coal).collect()
            }
            _ => self.items.iter().map(|(item, _)| item).collect::<Vec<_>>(),
        };
        let loads = items.into_iter().map(|item| self.load(station, item));
        let mut loads: Vec<_> = loads.filter(|load| load.count() > 0).collect();
        let part = |load: &Load| {
            let item = self.items.get(load.item);
            item.is_some_and(|item| item.kind.is_for_building())
        };
        if station == 0 && !loads.iter().all(part) {
            // What there is to build with stays until everything else is away.
            loads.retain(|load| !part(load));
        }
        loads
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
    /// again. Returns whether anything changed.
    pub(crate) fn lock(&mut self, station: usize, item: Option<ItemId>) -> bool {
        let there = self.base.stations.get_mut(station);
        if let Some(loader) = there.filter(|station| station.machine.is_loader()) {
            return loader.set_filter(Filter::items(item));
        }
        self.keep_for(station, item.map(|item| Rule::Only(vec![item])))
    }

    /// Lets a furnace take only what this rule does, as long as that is anything
    /// that it could use. What it had of others goes to storage. Returns whether
    /// anything changed.
    pub(crate) fn keep_for(&mut self, station: usize, filter: Option<Rule>) -> bool {
        let Some((pod, others)) = self.base.stations.split_first_mut() else {
            return false;
        };
        let furnace = station.checked_sub(1).and_then(|i| others.get_mut(i));
        let furnace = furnace.filter(|station| station.machine.smelts());
        let Some(furnace) = furnace else {
            return false;
        };
        let items = &self.items;
        let slot = &furnace.store.slots()[IN];
        let goes = |item| filter.as_ref().is_none_or(|rule| items.takes(rule, item));
        let mut all = items.iter().map(|(id, _)| id);
        if slot.filter == filter || !all.any(|id| slot.rule.takes(id) && goes(id)) {
            return false;
        }
        let other = slot.stack.map(|stack| stack.item);
        if let Some(other) = other.filter(|&other| !goes(other)) {
            let to = &mut pod.store;
            furnace.store.move_to(items, to, other, u64::MAX);
            furnace.done = 0;
        }
        furnace.store.set_filter(IN, filter)
    }
}
