//! Life at the pod: landing, charging, selling, storing, building and the
//! machines' work.

use oxel_core::{InputFrame, TICK_DT};
use oxel_inventory::container::{Container, Rule, Stack};
use oxel_inventory::{Filter, ItemId};
use oxel_tiles::glam::DVec2;
use oxel_tiles::{Body, Grid, Kind, Shape, TilePos, TileSet};

use crate::base::{
    Base, CARBON, Desk, FLIGHT, FUEL, IMPACT, IN, Machine, OUT, Order, Page, Rocket, Station, again,
};
use crate::belts::SPAN;
use crate::game::{Act, Held, KIT, Mine, Noise, TOOLS};
use crate::items::{Group, Product, Section};
use crate::lift::TALL;
use crate::research::Standing;
use crate::rig::TANK;
use crate::setup::{Copied, flip, flip_group};
use crate::stores::{fetch, parts, stow};
use crate::world::{self, WIDTH};

/// How far from a station's edge the robot reaches it, in tiles.
pub(crate) const NEAR: f64 = 3.0;
/// How far it may go before the window closes.
const LEAVE: f64 = 5.0;
/// The share of the battery that the pod charges in a second.
const CHARGER: f64 = 0.25;
/// How far the robot is from where it places a machine, at most, in tiles.
const ARM: f64 = 9.0;

/// How far a point is from a station's edge, in tiles.
fn gap(station: &Station, from: DVec2) -> f64 {
    let [w, h] = station.machine.size();
    let min = DVec2::new(f64::from(station.at.x), f64::from(station.at.y));
    let max = min + DVec2::new(f64::from(w), f64::from(h));
    let far = from.distance(from.clamp(min, max));
    // A winch is wherever its car is, too.
    station.car(1.0).map_or(far, |floor| {
        let min = floor - DVec2::new(1.0, f64::from(TALL));
        let max = floor + DVec2::new(1.0, 0.0);
        far.min(from.distance(from.clamp(min, max)))
    })
}

/// Clears room for a machine with its top left tile at `at`, with solid ground
/// below it.
fn level(grid: &mut Grid, tiles: &TileSet, at: TilePos, size: [i32; 2], ground: Kind) {
    let [w, h] = size;
    for x in 0..w {
        for y in 0..h {
            grid.set_front(at.offset(x, y), Kind::AIR);
        }
        for y in h..h + 3 {
            let pos = at.offset(x, y);
            if !grid.solid(tiles, pos) {
                grid.set_front(pos, ground);
            }
        }
    }
}

impl Mine {
    /// Where the pod stands: in the middle of the world, on the highest ground
    /// below it.
    fn pad(&self) -> TilePos {
        let [w, h] = Machine::Pod.size();
        let x = i32::from(WIDTH) / 2 - w / 2;
        let tops = (x..x + w).map(|x| world::surface(self.noise, x));
        let top = tops.min().unwrap_or(world::SURFACE);
        TilePos { x, y: top - h }
    }

    /// Puts the pod on its pad. `landing` is how long it takes to get there.
    pub(crate) fn put_pod(&mut self, landing: u32) {
        let at = self.pad();
        let dirt = self.grass.dirt;
        level(&mut self.grid, &self.tiles, at, Machine::Pod.size(), dirt);
        let pod = Station::new(Machine::Pod, at, &self.items, &self.recipes);
        self.base.stations.insert(0, pod);
        self.base.landing = landing;
    }

    /// Moves the robot to the pod's hatch if the pod's ground is where it was.
    pub(crate) fn step_out(&mut self) {
        let free = self.body.fits(&self.grid, &self.tiles, DVec2::ZERO);
        if !free && let Some(pod) = self.base.stations.first() {
            let foot = pod.foot() - DVec2::new(0.0, 0.01);
            self.body = Body::standing(foot, self.body.half * 2.0);
        }
    }

    /// Whether the robot is still in the pod.
    pub fn landing(&self) -> bool {
        self.base.landing > 0
    }

    /// Brings the pod down. Returns whether the robot is still in it.
    pub(crate) fn land(&mut self) -> bool {
        if self.base.landing == 0 {
            return false;
        }
        self.base.landing -= 1;
        let Some(pod) = self.base.stations.first() else {
            return false;
        };
        let foot = pod.foot();
        // It gets out of the hatch.
        let half = self.body.half;
        self.body = Body::standing(foot - DVec2::new(0.0, 0.01), half * 2.0);
        if self.base.landing == IMPACT {
            self.say(Noise::Land, foot, self.grass.dirt);
        }
        self.base.landing > 0
    }

    /// The station that Use would open, if the robot is at one.
    pub fn nearby(&self) -> Option<usize> {
        if self.landing() {
            return None;
        }
        // The player clicks on small ones instead, and doors open by themselves.
        let from = self.body.pos;
        let large = |&(i, _): &(usize, f64)| {
            let machine = self.base.stations[i].machine;
            !machine.is_small() && machine != Machine::Door
        };
        let gaps = self.base.stations.iter().map(|station| gap(station, from));
        let near = gaps
            .enumerate()
            .filter(|&(_, gap)| gap <= NEAR)
            .filter(large);
        // The one whose middle is nearest, since small ones stand by large ones.
        near.min_by(|&(a, _), &(b, _)| {
            let far = |i: usize| self.base.stations[i].middle().distance(from);
            far(a).total_cmp(&far(b))
        })
        .map(|(index, _)| index)
    }

    /// Whether a station stands on this tile, which keeps it from being dug.
    pub fn holds_up(&self, pos: TilePos) -> bool {
        self.base.stations.iter().any(|s| s.stands_on(pos))
    }

    /// Where the machine in hand would go, by its top left tile, and whether it
    /// can. It sits on the ground under the pointer.
    pub fn site(&self, machine: Machine) -> (TilePos, bool) {
        if machine == Machine::Winch {
            return self.winch_site();
        }
        if machine == Machine::Rig {
            return self.rig_site();
        }
        if machine.is_small() {
            let at = TilePos::at(self.body.pos + self.aim.offset());
            return (at, self.has_room(machine, at) && self.in_reach(machine, at));
        }
        let [w, h] = machine.size();
        let aim = TilePos::at(self.body.pos + self.aim.offset());
        let mut at = aim.offset(-(w / 2), 1 - h);
        let solid = |pos| self.grid.shape(&self.tiles, pos) != Shape::Open;
        let leg = |&x: &i32| machine.has_leg(x);
        let carried = |at: TilePos| (0..w).filter(leg).all(|x| solid(at.offset(x, h)));
        // It drops a little way to the ground.
        for _ in 0..4 {
            if carried(at) || (0..w).any(|x| solid(at.offset(x, h - 1))) {
                break;
            }
            at = at.offset(0, 1);
        }
        let fits = self.has_room(machine, at) && self.in_reach(machine, at);
        (at, fits && carried(at))
    }

    /// Whether nothing is where a machine would stand.
    pub(crate) fn has_room(&self, machine: Machine, at: TilePos) -> bool {
        let [w, h] = machine.size();
        let free = |pos: TilePos| {
            let empty = (self.grid.get(pos)).is_some_and(|cell| cell.front == Kind::AIR);
            let empty = empty || machine.is_small() && self.has_platform(pos);
            let clear = !self.base.belts.has(pos)
                || machine.is_loader() && self.fits_over(pos, self.base.way);
            empty && clear && !self.base.stations.iter().any(|s| s.covers(pos))
        };
        (0..w).all(|x| (0..h).all(|y| free(at.offset(x, y))))
    }

    /// Whether the robot is near enough to put a machine there.
    pub(crate) fn in_reach(&self, machine: Machine, at: TilePos) -> bool {
        let [w, h] = machine.size();
        let middle = DVec2::new(
            f64::from(at.x) + f64::from(w) / 2.0,
            f64::from(at.y) + f64::from(h) / 2.0,
        );
        middle.distance(self.body.pos) <= if machine.is_small() { SPAN } else { ARM }
    }

    /// The item that placing a machine takes.
    pub fn kit(&self, machine: Machine) -> Option<ItemId> {
        let mut items = self.items.iter();
        items.find_map(|(id, item)| (item.kind.builds == Some(machine)).then_some(id))
    }

    /// Places the machine in hand.
    pub(crate) fn erect(&mut self, machine: Machine) {
        let (at, fits) = self.site(machine);
        let paid = fits
            && self
                .kit(machine)
                .is_some_and(|kit| self.hold.take(kit, 1).is_ok());
        let mut station = match machine {
            Machine::Winch => Station::winch(at, &self.lengths),
            _ => Station::new(machine, at, &self.items, &self.recipes),
        };
        if machine.is_loader() {
            station.way = self.base.way;
        }
        let middle = station.middle();
        let stamp = self.base.stamp(Held::Machine(machine)).cloned();
        if paid {
            if machine == Machine::Winch {
                self.lay_footing(at);
            }
            match stamp {
                Some(Copied::Loader(filter)) => _ = station.set_filter(filter),
                Some(copied) => _ = copied.set_hatch(&mut station),
                None => {}
            }
            self.base.stations.push(station);
            self.settle(at);
            self.join();
        }
        let noise = if paid { Noise::Build } else { Noise::Refuse };
        self.say(noise, middle, Kind::AIR);
    }

    /// Does what the keys and the mouse ask of the windows.
    pub(crate) fn desk(&mut self, input: &InputFrame<Act>) {
        if let Some(desk) = self.base.desk {
            let near = |station: &Station| {
                let small = station.machine.is_small();
                gap(station, self.body.pos) <= if small { SPAN + 2.0 } else { LEAVE }
            };
            if !self.base.stations.get(desk.station).is_some_and(near) {
                self.order(Order::Close);
            }
        }
        if input.pressed(Act::Overview) {
            let open = self.base.overview;
            self.show_overview(!open);
        }
        let order = match self.base.desk {
            None if self.base.overview => input.pressed(Act::Use).then_some(Order::Close),
            None if self.base.sorter.is_some() => {
                let keys = [(Act::Use, Order::Close), (Act::Other, Order::Twist)];
                let mut keys = keys.into_iter();
                keys.find_map(|(act, order)| input.pressed(act).then_some(order))
            }
            None => {
                if input.pressed(Act::Use) {
                    self.open_up();
                }
                None
            }
            Some(desk) => {
                let machine = self.base.opened().map(|s| s.machine);
                let pod = machine == Some(Machine::Pod);
                let lab = machine == Some(Machine::Lab);
                let loader = machine.is_some_and(Machine::is_loader);
                let hatch = machine == Some(Machine::Hatch);
                let turn = Page::ALL[(desk.page as usize + 1) % Page::ALL.len()];
                let more = pod && desk.page == Page::Build && self.goes_on(desk.plan);
                if input.pressed(Act::Use) {
                    Some(match desk.page {
                        Page::Sell if pod => Order::SellHold(None),
                        Page::Build if pod => Order::Build(desk.plan),
                        Page::Limits if pod => Order::Close,
                        _ if lab => self.look_on(desk.plan),
                        _ if loader || hatch => Order::Close,
                        _ => Order::PutAll,
                    })
                } else if input.pressed(Act::Other) && machine == Some(Machine::Winch) {
                    self.trip(desk.station).map(|trip| Order::Go(trip.to()))
                } else if input.pressed(Act::Other) && loader {
                    Some(Order::Twist)
                } else if input.pressed(Act::Other) && hatch {
                    Some(Order::PutAll)
                } else if input.pressed(Act::Other) && pod && desk.page == Page::Sell {
                    Some(Order::SellAll)
                } else if input.pressed(Act::Other) {
                    let some = !pod || desk.page == Page::Store;
                    some.then_some(Order::TakeAll)
                } else if input.pressed(Act::Page) && pod {
                    Some(Order::Turn(turn))
                } else if more && self.pressing.is_some_and(again) {
                    Some(Order::More(desk.plan))
                } else {
                    None
                }
            }
        };
        self.pressing = match order {
            Some(Order::Build(_)) => Some(1),
            _ => (self.pressing.filter(|_| input.held(Act::Use))).map(|ticks| ticks + 1),
        };
        let said = input.command.and_then(Order::read);
        match said {
            Some(Order::Wield(item)) => self.wield(item),
            Some(Order::Hand(at)) => self.take_in_hand(at),
            Some(Order::Overview) => self.show_overview(true),
            Some(Order::Copy) => self.copy(),
            Some(Order::Paste) => self.paste(true),
            _ => {}
        }
        for order in [order, said].into_iter().flatten() {
            self.order(order);
        }
    }

    /// What the use key does at a research station: studies the topic picked, or
    /// goes on to the next one when that is known.
    fn look_on(&self, topic: usize) -> Order {
        let next = self.next_topic();
        let known = |topic| self.standing(topic) == Standing::Known;
        if known(topic) && !known(next) {
            Order::Pick(next)
        } else {
            Order::Study(topic)
        }
    }

    /// Opens the window of the station nearby, or calls the car of the winch
    /// whose shaft the robot is at.
    fn open_up(&mut self) {
        if let Some(station) = self.nearby() {
            let lab = self.base.stations[station].machine == Machine::Lab;
            let plan = if lab {
                self.next_topic()
            } else {
                self.last_plan()
            };
            self.base.desk = Some(Desk {
                station,
                page: Page::default(),
                plan,
            });
            self.say(Noise::Open, self.body.pos, Kind::AIR);
        } else if let Some(winch) = self.callable()
            && let Some(trip) = self.trip(winch)
            && self.send(winch, trip.to())
        {
            self.say(Noise::Move, self.body.pos, Kind::AIR);
        }
    }

    /// Opens the overview of the mine in the place of any other window, or closes it.
    fn show_overview(&mut self, open: bool) {
        if self.base.overview == open {
            return;
        }
        self.base.overview = open;
        self.base.desk = None;
        self.base.sorter = None;
        let noise = if open { Noise::Open } else { Noise::Close };
        self.say(noise, self.body.pos, Kind::AIR);
    }

    /// Follows an order in the window that is open.
    fn order(&mut self, order: Order) {
        if matches!(order, Order::Copy | Order::Paste) {
            // Those need no window, and are done already.
            return;
        }
        if self.base.overview {
            match order {
                Order::Close => self.show_overview(false),
                Order::Mute(at) => {
                    let done = self.mute(at);
                    let noise = if done { Noise::Move } else { Noise::Refuse };
                    self.say(noise, self.body.pos, Kind::AIR);
                }
                _ => {}
            }
            return;
        }
        if let Some(sorter) = self.base.sorter {
            self.sort(sorter, order);
            return;
        }
        let Some(mut desk) = self.base.desk else {
            if order == Order::Close && self.hidden {
                self.hidden = false;
                self.say(Noise::Move, self.body.pos, Kind::AIR);
            }
            return;
        };
        let Some(station) = self.base.stations.get_mut(desk.station) else {
            self.base.desk = None;
            return;
        };
        let machine = station.machine;
        if machine == Machine::Hatch
            && let Some(done) = self.line_up(desk.station, order)
        {
            let noise = if done { Noise::Move } else { Noise::Refuse };
            self.say(noise, self.body.pos, Kind::AIR);
            return;
        }
        let Some(station) = self.base.stations.get_mut(desk.station) else {
            return;
        };
        let pod = machine == Machine::Pod;
        let items = &self.items;
        let done = match order {
            Order::Close => {
                self.base.desk = None;
                self.say(Noise::Close, self.body.pos, Kind::AIR);
                return;
            }
            Order::Turn(page) => {
                desk.page = page;
                self.base.desk = Some(desk);
                pod.then_some(Noise::Open)
            }
            Order::Pick(plan) => {
                let lab = machine == Machine::Lab;
                let all = if lab {
                    self.topics.len()
                } else {
                    self.plans.len()
                };
                desk.plan = plan.min(all.saturating_sub(1));
                self.base.desk = Some(desk);
                if pod {
                    self.base.plan = desk.plan;
                }
                (pod || lab).then_some(Noise::Move)
            }
            Order::Put(item) => {
                let load = self.load(desk.station, item);
                (self.haul(desk.station, load) > 0).then_some(Noise::Move)
            }
            Order::PutAll => {
                let mut moved = 0;
                for load in self.filling(desk.station) {
                    moved += self.haul(desk.station, load);
                }
                (moved > 0).then_some(Noise::Move)
            }
            Order::Twist => {
                let loader = machine.is_loader();
                if loader {
                    let way = station.way.turned();
                    self.turn_loader(desk.station, way);
                }
                loader.then_some(Noise::Move)
            }
            Order::Lock(item) => self.lock(desk.station, item).then_some(Noise::Move),
            Order::Name(item) if machine.is_loader() && items.get(item).is_some() => {
                let mut filter = station.filter();
                flip(&mut filter, items, item);
                station.set_filter(filter).then_some(Noise::Move)
            }
            Order::Group(group) if machine.is_loader() => {
                let mut filter = station.filter();
                flip_group(&mut filter, items, group);
                station.set_filter(filter).then_some(Noise::Move)
            }
            Order::Group(group) => {
                let filter = Rule::Filter(Filter::tag(group.tag()));
                self.keep_for(desk.station, Some(filter))
                    .then_some(Noise::Move)
            }
            Order::Take(item, count) => {
                let moved = fetch(station, items, &mut self.hold, item, u64::from(count));
                (moved > 0).then_some(Noise::Move)
            }
            Order::TakeAll if pod => {
                let parts: Vec<_> = parts(items).collect();
                let mut moved = 0;
                for item in parts {
                    moved += fetch(station, items, &mut self.hold, item, u64::MAX);
                }
                (moved > 0).then_some(Noise::Move)
            }
            Order::TakeAll => {
                let made = match machine {
                    Machine::Furnace | Machine::BlastFurnace => OUT..OUT + 1,
                    Machine::Rig => TANK + 1..station.store.slots().len(),
                    _ => 0..0,
                };
                let mut moved = 0;
                for slot in made {
                    let Some(stack) = station.store.get(slot).cloned() else {
                        continue;
                    };
                    let (item, all) = (stack.item, stack.count);
                    let mut count = self.hold.put_some(items, stack);
                    count += u64::from(count < all && stow(&mut self.hold, items, item));
                    station.store.take_from(slot, count);
                    moved += count;
                }
                (moved > 0).then_some(Noise::Move)
            }
            Order::Sell(item) => {
                let sold = pod && self.sell(Some(item), false);
                sold.then_some(Noise::Launch)
            }
            Order::SellHold(Some(item)) => {
                let sold = pod && self.sell(Some(item), true);
                sold.then_some(Noise::Launch)
            }
            Order::SellHold(None) | Order::SellAll => {
                let sold = pod && self.sell(None, order != Order::SellAll);
                if sold {
                    // Out of the way of the rocket.
                    self.base.desk = None;
                }
                sold.then_some(Noise::Launch)
            }
            Order::Keep(item, count) | Order::Stop(item, count) => {
                let known = pod && items.get(item).is_some();
                if known {
                    let limits = match order {
                        Order::Keep(..) => &mut self.base.keeps,
                        _ => &mut self.base.stops,
                    };
                    match count {
                        Some(count) => limits.insert(item, u64::from(count)),
                        None => limits.remove(&item),
                    };
                }
                known.then_some(Noise::Move)
            }
            Order::Build(plan) => {
                let built = pod && self.build(plan);
                built.then_some(Noise::Build)
            }
            Order::More(plan) => {
                if !pod || !self.goes_on(plan) || !self.build(plan) {
                    return;
                }
                Some(Noise::Place)
            }
            Order::PackUp => {
                let packed = !pod && self.pack_up(desk.station);
                packed.then_some(Noise::Build)
            }
            Order::Go(to) => {
                let goes = self.send(desk.station, to);
                goes.then_some(Noise::Move)
            }
            Order::Study(topic) => {
                if machine == Machine::Lab && self.study(topic) {
                    return;
                }
                None
            }
            // Those are done already.
            Order::Wield(_)
            | Order::Hand(_)
            | Order::Copy
            | Order::Paste
            | Order::Overview
            | Order::Mute(_) => return,
            Order::Side(_)
            | Order::Rank(_)
            | Order::Name(_)
            | Order::Alone(_)
            | Order::Cut(_)
            | Order::Drain(_) => None,
        };
        if matches!(order, Order::Put(_) | Order::PutAll) && self.extend(desk.station) {
            return;
        }
        self.say(done.unwrap_or(Noise::Refuse), self.body.pos, Kind::AIR);
    }

    /// How many of an item are for sale: everything above what is to be kept.
    /// Nothing leaves storage until the player says how many should stay.
    pub fn surplus(&self, item: ItemId) -> u64 {
        if self.worth(item) == 0 {
            return 0;
        }
        match self.base.keeps.get(&item) {
            Some(&keep) => self.supply(item).saturating_sub(keep),
            None => self.hold.count(item),
        }
    }

    /// What all of that sells for.
    pub fn price(&self) -> u64 {
        self.total(|item| self.surplus(item))
    }

    /// What everything in the hold sells for.
    pub fn hold_price(&self) -> u64 {
        self.total(|item| self.hold.count(item))
    }

    /// What so many of every item sell for.
    fn total(&self, count: impl Fn(ItemId) -> u64) -> u64 {
        let price = |(item, _)| self.worth(item).saturating_mul(count(item));
        self.items.iter().map(price).fold(0, u64::saturating_add)
    }

    /// What one of an item sells for.
    pub fn worth(&self, item: ItemId) -> u64 {
        self.items.get(item).map_or(0, |item| item.kind.worth)
    }

    /// Sells an item, or everything: all that the `hold` has of it, or else what
    /// there is too much of.
    fn sell(&mut self, item: Option<ItemId>, hold: bool) -> bool {
        let all = self.items.iter().map(|(id, _)| id);
        let sold = all.filter(|&id| item.is_none_or(|item| item == id));
        let count = |id| match hold {
            true if self.worth(id) == 0 => 0,
            true => self.hold.count(id),
            false => self.surplus(id),
        };
        let sold: Vec<_> = sold.map(|id| (id, count(id))).collect();
        let Some((hold, store)) = self.without(&sold) else {
            return false;
        };
        let price = |&(item, count): &(ItemId, u64)| self.worth(item).saturating_mul(count);
        let price = sold.iter().map(price).fold(0, u64::saturating_add);
        self.hold = hold;
        self.base.stations[0].store = store;
        self.base.waiting = self.base.waiting.saturating_add(price);
        price > 0
    }

    /// Whether the robot has this thing in [`KIT`] at hand. Tools have to be
    /// built first, and there has to be one of what is placed in the hold.
    pub fn owns(&self, index: usize) -> bool {
        let tool = self.tools.get(index).copied();
        tool.unwrap_or_else(|| self.stock(index) != Some(0))
    }

    /// How many the hold has of this thing in [`KIT`], if it runs out.
    pub fn stock(&self, index: usize) -> Option<u64> {
        if let Held::Tool | Held::Wrench | Held::Torch = KIT.get(index)?.1 {
            return None;
        }
        let item = self.item_of(index);
        Some(item.map_or(0, |item| self.hold.count(item)))
    }

    /// The item that putting down this thing in [`KIT`] takes, if any.
    pub fn item_of(&self, index: usize) -> Option<ItemId> {
        match KIT.get(index)?.1 {
            Held::Tool | Held::Wrench | Held::Torch | Held::Behind(_) | Held::Nothing => None,
            Held::Charge => Some(self.charge),
            Held::Machine(machine) => self.kit(machine),
            Held::Belt(grade) => self.belts.get(usize::from(grade)).copied(),
            Held::Splitter => Some(self.splitter),
            Held::Duct => Some(self.duct),
            Held::Platform => Some(self.platform.0),
            Held::Block => Some(self.block()),
        }
    }

    /// The best mining tool, as an index into [`KIT`]. It takes the place of the
    /// one before, and the pickaxe stays for careful work. Without any this is
    /// the first there is to build.
    pub fn digger(&self) -> usize {
        let best = (1..TOOLS).rev().find(|&tool| self.tools[tool]);
        best.unwrap_or(1)
    }

    /// What is at hand, as indices into [`KIT`]: the pickaxe, a place for the
    /// mining tool, the wrench, the torches, one for blocks, and what else there is to put
    /// down. [`KEYS`] take them in this order.
    pub fn bar(&self) -> Vec<usize> {
        let stays = |index: usize| KIT[index].1 == Held::Block;
        let others = (TOOLS..KIT.len()).filter(|&index| self.owns(index) || stays(index));
        [0, self.digger()].into_iter().chain(others).collect()
    }

    /// Whether a plan makes a tool that the robot already has, or has a better
    /// one for.
    pub fn built(&self, plan: usize) -> bool {
        match self.plans.get(plan).map(|plan| plan.makes) {
            Some(Product::Tool(tool)) => self.tools[tool..].contains(&true),
            Some(Product::Head(tool, head)) => self.heads[tool] >= head,
            Some(Product::Item(_)) | None => false,
        }
    }

    /// Whether there is any sense in a plan now. A tool gets one head after the
    /// other.
    pub fn offers(&self, plan: usize) -> bool {
        match self.plans.get(plan).map(|plan| plan.makes) {
            Some(Product::Head(tool, head)) => self.next_head(tool, head),
            makes => makes.is_some(),
        }
    }

    /// Whether a plan can be built now.
    pub fn can_build(&self, plan: usize) -> bool {
        self.after_building(plan).is_some()
    }

    /// Whether holding the button down builds a plan again and again. What costs
    /// money takes a press each.
    pub fn goes_on(&self, plan: usize) -> bool {
        let plan = self.plans.get(plan);
        plan.is_some_and(|plan| plan.coins == 0 && matches!(plan.makes, Product::Item(_)))
    }

    /// The hold and storage after building a plan, if it can be.
    fn after_building(&self, index: usize) -> Option<(Container, Container)> {
        let plan = self.plans.get(index)?;
        let waits = self.built(index) || !self.offers(index) || self.secret(index).is_some();
        if waits || self.money < plan.coins {
            return None;
        }
        let (mut hold, store) = self.without(&plan.takes)?;
        if let Product::Item(item) = plan.makes {
            hold.put(&self.items, Stack::new(item, plan.count)).ok()?;
        }
        Some((hold, store))
    }

    /// Builds a plan with what is in the hold and in storage.
    fn build(&mut self, index: usize) -> bool {
        let Some((hold, store)) = self.after_building(index) else {
            return false;
        };
        let plan = &self.plans[index];
        self.money -= plan.coins;
        match plan.makes {
            Product::Item(_) => {}
            Product::Tool(tool) => {
                self.tools[tool] = true;
                self.held = tool;
            }
            Product::Head(tool, head) => {
                self.heads[tool] = head;
                self.held = tool;
            }
        }
        self.hold = hold;
        self.base.stations[0].store = store;
        true
    }

    /// Takes a machine down. What doesn't fit in the hold goes to storage.
    pub(crate) fn pack_up(&mut self, index: usize) -> bool {
        if self.base.riding == Some(index) {
            return false;
        }
        let station = self.base.stations.remove(index);
        self.base.desk = None;
        self.settle(station.at);
        self.join();
        // Those after it moved up by one.
        self.base.riding = self.base.riding.map(|i| i - usize::from(i > index));
        let kit = self.kit(station.machine).map(|kit| Stack::new(kit, 1));
        let inside = station.store.stacks().chain(station.melt.stacks()).copied();
        let spent = self.spent(&station);
        for stack in kit.into_iter().chain(inside).chain(spent) {
            let left = stack.count - self.hold.put_some(&self.items, stack);
            if left > 0 {
                self.put_away(Stack::new(stack.item, left));
            }
        }
        true
    }

    /// Everything that goes on by itself: machines, the charger and rockets.
    pub(crate) fn run_base(&mut self) {
        for index in 0..self.base.stations.len() {
            if self.base.stations[index].machine == Machine::Rig {
                self.run_rig(index);
            }
        }
        self.run_doors();
        let mut made = Vec::new();
        let flow = &mut self.base.flow;
        for station in &mut self.base.stations {
            if !station.machine.smelts() {
                continue;
            }
            station.share_coal(&self.items);
            let recipe = station.recipe(&self.recipes).copied();
            // Each piece melts by itself, so that a few of one ore never keep another
            // out. The last one of a batch waits until there is room for the bars.
            let ready = recipe.filter(|recipe| {
                let batch = Stack::new(recipe.makes.0, recipe.makes.1);
                let room = station.melted(recipe) + 1 < recipe.takes.1
                    || station.store.can_make(&self.items, &[batch]);
                room && !station.lacks_coal(recipe)
            });
            if ready.is_some()
                && station.heat == 0
                && let Some(coal) = station.store.take_from(FUEL, 1)
            {
                station.heat = station.machine.burn();
                flow.used(coal.item, coal.count);
            }
            let hot = station.heat > 0;
            // The fire waits for more, so that little by little takes no more coal.
            if ready.is_some() {
                station.heat = station.heat.saturating_sub(1);
            }
            match ready {
                Some(recipe) if hot => {
                    station.done += 1;
                    let melted = station.melted(&recipe);
                    let piece = recipe.until(melted + 1) - recipe.until(melted);
                    if u64::from(station.done) >= piece {
                        station.done = 0;
                        let ore = recipe.takes.0;
                        let batch = Stack::new(recipe.makes.0, recipe.makes.1);
                        // While the ore is still in its slot, a bar that could go
                        // there too can only come out.
                        let goes = if melted + 1 < recipe.takes.1 {
                            station.melt.put_some(&self.items, Stack::new(ore, 1)) > 0
                        } else {
                            let makes = station.store.make(&self.items, batch).is_ok()
                                && station.melt.take(ore, melted).is_ok();
                            if makes {
                                if let Some((coal, count)) = recipe.with {
                                    station.store.take_from(CARBON, count);
                                    flow.used(coal, count);
                                }
                                made.push((station.middle(), batch.item));
                                flow.made(batch.item, batch.count);
                            }
                            makes
                        };
                        if goes {
                            flow.used(ore, 1);
                            station.store.take_from(IN, 1);
                        }
                    }
                }
                Some(_) => {}
                None => station.done = 0,
            }
        }
        for (at, item) in made {
            self.say_item(Noise::Made, at, item);
        }
        self.run_belts();
        self.charge();
        self.fly_rocket();
        self.look_for_trouble();
        self.base.flow.tick();
        self.remember();
    }

    /// Notes what there is in the hold and in storage.
    fn remember(&mut self) {
        let Base { stations, had, .. } = &mut self.base;
        let stores = stations.first().map(|pod| pod.store.stacks());
        let stacks = self.hold.stacks().chain(stores.into_iter().flatten());
        had.extend(stacks.map(|stack| stack.item));
    }

    /// Where the windows of the pod have an item.
    pub fn section(&self, item: ItemId) -> Section {
        let group = self.items.get(item).and_then(|item| item.kind.group);
        match group {
            Some(Group::Ground | Group::Ore | Group::Fuel) => Section::Raw,
            Some(Group::Bar | Group::Goods) => Section::Made,
            Some(Group::Brick) => Section::Blocks,
            None => (self.plan_for(item)).map_or(Section::Tools, |plan| self.plans[plan].section),
        }
    }

    fn plan_for(&self, item: ItemId) -> Option<usize> {
        let mut plans = self.plans.iter();
        plans.position(|plan| plan.makes == Product::Item(item))
    }

    /// What there has ever been of a section, in the order of the build page. It only
    /// changes when there is something for the first time.
    pub fn kept(&self, section: Section) -> Vec<ItemId> {
        let all = self.base.had.iter().copied();
        let mut kept: Vec<_> = all.filter(|&item| self.section(item) == section).collect();
        kept.sort_by_key(|&item| self.plan_for(item));
        kept
    }

    /// Whether a machine makes this.
    pub fn is_made(&self, item: ItemId) -> bool {
        self.recipes.iter().any(|recipe| recipe.makes.0 == item)
    }

    /// The plan that the build page was last at, or the next in its section if there is
    /// no sense in that one any more.
    fn last_plan(&self) -> usize {
        let last = self.base.plan.min(self.plans.len().saturating_sub(1));
        let section = self.plans.get(last).map(|plan| plan.section);
        let mut plans = (last..self.plans.len()).chain(0..last);
        let next = plans.find(|&plan| {
            let same = Some(self.plans[plan].section) == section;
            same && self.offers(plan) && !self.built(plan)
        });
        next.unwrap_or(last)
    }

    fn charge(&mut self) {
        let (from, wants) = (self.body.pos, self.power < 1.0 && !self.stride.flying);
        let near = move |station: &Station| wants && gap(station, from) <= NEAR;
        let pod = self.base.stations.first().is_some_and(near);
        let post = self.run_posts(|station| !pod && near(station));
        self.base.charging = pod || post;
        if self.base.charging {
            self.power = (self.power + CHARGER * TICK_DT).min(1.0);
        }
    }

    fn fly_rocket(&mut self) {
        match &mut self.base.rocket {
            Some(rocket) => {
                rocket.age += 1;
                if rocket.age >= FLIGHT {
                    self.money = self.money.saturating_add(rocket.money);
                    self.base.rocket = None;
                    self.say(Noise::Paid, self.body.pos, Kind::AIR);
                }
            }
            None if self.base.waiting > 0 => {
                let money = std::mem::take(&mut self.base.waiting);
                self.base.rocket = Some(Rocket { age: 0, money });
            }
            None => {}
        }
    }
}
