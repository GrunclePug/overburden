//! What stands in the world: the drop pod and the machines the robot builds.

use std::collections::{BTreeMap, BTreeSet};

use oxel_core::Command;
use oxel_inventory::ItemId;
use oxel_inventory::container::{Container, Rule, Slot, Stack};
use oxel_tiles::glam::DVec2;
use oxel_tiles::{Belts, Net, Rank, TilePos, Way};
use serde::{Deserialize, Serialize};

use crate::blocks::Form;
use crate::flow::Flow;
use crate::hatch::Outlet;
use crate::items::{Group, Items, Recipe};
use crate::lift::Lift;
use crate::rig::bins;
use crate::setup::{Copied, Sides, Sorter};

/// How much ore and coal a furnace takes, and how much it makes before it stops.
const ORE: u64 = 100;
const COAL: u64 = 50;
const MADE: u64 = 100;
/// How many bars a blast furnace takes, and how much coal for its fire and for the steel
/// each. That is what they come to, and leaves some bars to build with.
const BARS: u64 = 40;
const SHARE: u64 = 20;
/// How many ticks a piece of coal burns.
pub const BURN: u32 = 8 * 60;
/// How many ticks the pod takes to come down and open.
pub const LANDING: u32 = 330;
/// The tick of the landing, counted down, at which the pod hits the ground.
pub const IMPACT: u32 = 120;
/// How many ticks a rocket takes to leave, which is when the goods are paid.
pub const FLIGHT: u32 = 150;

/// A furnace's slots.
pub const IN: usize = 0;
/// Where its coal goes.
pub const FUEL: usize = 1;
/// Where what it made waits.
pub const OUT: usize = 2;
/// Where a blast furnace has the coal that goes into the steel.
pub const CARBON: usize = 3;

/// A kind of station.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Machine {
    /// What the robot came in. There is one, and it stays where it landed.
    Pod,
    /// It burns coal to make bars.
    Furnace,
    /// It burns coal to make steel, which takes some of it too.
    BlastFurnace,
    /// It carries the robot up and down a shaft. See [`crate::lift`].
    Winch,
    /// It finds things out. See [`crate::research`].
    Lab,
    /// It brings up ore from a node. See [`crate::rig`].
    Rig,
    /// It burns coal to charge the robot.
    Post,
    /// It moves things from the tile behind it to the one before it. See
    /// [`crate::belts`].
    Loader,
    /// The same, but twice as fast.
    SteelLoader,
    /// It lets things in and out of storage. See [`crate::hatch`].
    Hatch,
    /// It opens when the robot comes. See [`crate::door`].
    Door,
}

impl Machine {
    /// Whether it takes a single tile anywhere, and the player clicks on it.
    pub fn is_small(self) -> bool {
        self.is_loader() || self == Self::Hatch
    }

    /// Whether it is a loader of any kind.
    pub fn is_loader(self) -> bool {
        matches!(self, Self::Loader | Self::SteelLoader)
    }

    /// Whether it is a furnace of any kind.
    pub fn smelts(self) -> bool {
        matches!(self, Self::Furnace | Self::BlastFurnace)
    }

    /// How many ticks a piece of coal burns in it.
    pub fn burn(self) -> u32 {
        match self {
            Self::BlastFurnace => 1200,
            _ => BURN,
        }
    }

    /// Its name, for the player.
    pub fn label(self) -> &'static str {
        match self {
            Self::Pod => "Drop pod",
            Self::Furnace => "Furnace",
            Self::BlastFurnace => "Blast furnace",
            Self::Winch => "Winch",
            Self::Lab => "Research station",
            Self::Rig => "Auto drill",
            Self::Post => "Charging post",
            Self::Loader => "Loader",
            Self::SteelLoader => "Steel loader",
            Self::Hatch => "Hatch",
            Self::Door => "Door",
        }
    }

    /// How many tiles wide and tall it is.
    pub fn size(self) -> [i32; 2] {
        match self {
            Self::Pod => [6, 7],
            Self::Furnace => [3, 3],
            Self::BlastFurnace => [4, 6],
            Self::Winch => [4, 5],
            Self::Lab => [5, 4],
            Self::Rig => [3, 4],
            Self::Post => [2, 3],
            Self::Door => [1, 3],
            Self::Loader | Self::SteelLoader | Self::Hatch => [1, 1],
        }
    }
}

/// Something that stands on the ground. The robot walks past in front of it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Station {
    /// What it is.
    pub machine: Machine,
    /// Its top left tile.
    pub at: TilePos,
    /// What is in it. A furnace has the slots [`IN`], [`FUEL`] and [`OUT`], a blast
    /// furnace [`CARBON`] as well, and
    /// a winch one for everything that its next length takes. An auto drill and
    /// a charging post keep coal in [`crate::rig::TANK`], and the drill what it
    /// brings up in [`crate::rig::STASH`]. A loader has one thing in its arm.
    pub store: Container,
    /// The ore that a furnace has melted, until there is enough of it for a batch.
    /// A little of one kind stays there while it works on another.
    #[serde(default = "nothing", skip_serializing_if = "Container::is_empty")]
    pub melt: Container,
    /// Ticks of heat left from the coal that burns now.
    pub heat: u32,
    /// Ticks of work done on the piece that a furnace melts or that an auto drill
    /// is at. In a charging post it isn't 0 while it works, and in a loader
    /// it is how far the arm has swung. Of a door it is how far that is open.
    pub done: u32,
    /// The car of a winch.
    #[serde(default)]
    pub lift: Option<Lift>,
    /// The way that a loader moves things.
    #[serde(default)]
    pub way: Way,
    /// What a hatch lets out: see [`crate::hatch`].
    #[serde(default, skip_serializing_if = "Outlet::is_plain")]
    pub outlet: Outlet,
    /// What a loader took out of storage last, if it takes turns.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last: Option<ItemId>,
    /// The station that a hatch is on.
    #[serde(skip)]
    pub host: Option<usize>,
}

/// Room for anything, with nothing in it.
fn nothing() -> Container {
    Container::loose(None)
}

impl Station {
    /// Any station but a winch with nothing in it. For those there is
    /// [`Station::winch`].
    pub fn new(machine: Machine, at: TilePos, items: &Items, recipes: &[Recipe]) -> Self {
        let store = match machine {
            // There is room for all that machines will ever bring.
            Machine::Pod | Machine::Winch => Container::loose(None),
            Machine::Furnace | Machine::BlastFurnace => {
                let own = recipes.iter().filter(|recipe| recipe.at == machine);
                let ores = own.map(|recipe| recipe.takes.0).collect();
                let coal: Vec<ItemId> = items.find("coal").into_iter().collect();
                let blast = machine == Machine::BlastFurnace;
                let (most, fuel) = if blast { (BARS, SHARE) } else { (ORE, COAL) };
                let mut slots = vec![
                    Slot::new(Rule::Only(ores), Some(most)),
                    Slot::new(Rule::Only(coal.clone()), Some(fuel)),
                    Slot::new(Rule::Output, Some(MADE)),
                ];
                if blast {
                    slots.push(Slot::new(Rule::Only(coal), Some(SHARE)));
                }
                Container::fixed(slots)
            }
            Machine::Rig | Machine::Post => bins(machine, items),
            Machine::Lab | Machine::Hatch | Machine::Door => Container::fixed(Vec::new()),
            Machine::Loader | Machine::SteelLoader => {
                Container::fixed(vec![Slot::new(Rule::Any, Some(1))])
            }
        };
        Self::holding(machine, at, store)
    }

    /// Any station but a winch with this in it.
    pub(crate) fn holding(machine: Machine, at: TilePos, store: Container) -> Self {
        Self {
            machine,
            at,
            store,
            melt: nothing(),
            heat: 0,
            done: 0,
            lift: None,
            way: Way::default(),
            outlet: Outlet::default(),
            last: None,
            host: None,
        }
    }

    /// Makes a furnace take what `recipes` do, with everything left in it. Returns what
    /// it doesn't work on any more, as after an update.
    pub(crate) fn refit_slots(&mut self, items: &Items, recipes: &[Recipe]) -> Vec<Stack> {
        let new = Self::new(self.machine, self.at, items, recipes).store;
        let slots = new.slots().iter().zip(self.store.slots());
        let slots = slots.map(|(new, old)| Slot {
            stack: old.stack,
            filter: old.filter.clone(),
            ..new.clone()
        });
        let mut slots: Vec<Slot> = slots.collect();
        let rule = slots[IN].rule.clone();
        let goes = |item: ItemId| rule.takes(item);
        let other = slots[IN].stack.take_if(|stack| !goes(stack.item));
        let ids = || items.iter().map(|(id, _)| id);
        let some = |filter: &Rule| ids().any(|id| goes(id) && items.takes(filter, id));
        slots[IN].filter.take_if(|filter| !some(filter));
        self.store = Container::fixed(slots);
        let melted: Vec<Stack> = self.melt.stacks().copied().collect();
        let melted = melted.into_iter().filter(|stack| !goes(stack.item));
        let mut over: Vec<Stack> = other.into_iter().collect();
        for stack in melted {
            if self.melt.take(stack.item, stack.count).is_ok() {
                over.push(stack);
            }
        }
        over
    }

    /// Splits the coal of a blast furnace evenly between its fire and the steel, a piece
    /// at a time. What burns already counts for the fire.
    pub(crate) fn share_coal(&mut self, items: &Items) {
        if self.machine != Machine::BlastFurnace {
            return;
        }
        let there = |slot| self.store.get(slot).map_or(0, |stack: &Stack| stack.count);
        let (fuel, carbon) = (there(FUEL), there(CARBON));
        let fire = fuel + u64::from(self.heat > 0);
        if fuel > 0 && fire > carbon + 1 {
            self.store.shift(items, FUEL, CARBON, 1);
        } else if carbon > fire + 1 {
            self.store.shift(items, CARBON, FUEL, 1);
        }
    }

    /// Whether a furnace has too little coal to go on with a recipe.
    pub fn lacks_coal(&self, recipe: &Recipe) -> bool {
        let carbon = self.store.get(CARBON).map_or(0, |stack| stack.count);
        let cold = self.heat == 0 && self.store.get(FUEL).is_none();
        cold || recipe.with.is_some_and(|(_, count)| carbon < count)
    }

    /// Its middle, in tiles.
    pub fn middle(&self) -> DVec2 {
        let [w, h] = self.machine.size();
        let (x, y) = (f64::from(self.at.x), f64::from(self.at.y));
        DVec2::new(x + f64::from(w) / 2.0, y + f64::from(h) / 2.0)
    }

    /// The middle of its lower edge, in tiles.
    pub fn foot(&self) -> DVec2 {
        let [_, h] = self.machine.size();
        self.middle() + DVec2::new(0.0, f64::from(h) / 2.0)
    }

    /// Whether a tile is part of it.
    pub fn covers(&self, pos: TilePos) -> bool {
        let [w, h] = self.machine.size();
        (self.at.x..self.at.x + w).contains(&pos.x) && (self.at.y..self.at.y + h).contains(&pos.y)
    }

    /// Whether it stands on this tile.
    pub fn stands_on(&self, pos: TilePos) -> bool {
        let leg = self.machine.has_leg(pos.x - self.at.x);
        leg && self.covers(pos.offset(0, -1)) && !self.covers(pos)
    }

    /// How many pieces for the next batch of a recipe a furnace has melted. There is
    /// always at least one to go.
    pub fn melted(&self, recipe: &Recipe) -> u64 {
        let last = recipe.takes.1.saturating_sub(1);
        self.melt.count(recipe.takes.0).min(last)
    }

    /// What a furnace makes of what is in it now.
    pub fn recipe<'a>(&self, recipes: &'a [Recipe]) -> Option<&'a Recipe> {
        let ore = self.store.get(IN)?.item;
        let mut own = recipes.iter().filter(|recipe| recipe.at == self.machine);
        own.find(|recipe| recipe.takes.0 == ore)
    }

    /// Whether a furnace, an auto drill or a charging post is at work.
    pub fn works(&self) -> bool {
        match self.machine {
            Machine::Furnace | Machine::BlastFurnace | Machine::Rig => {
                self.heat > 0 && self.done > 0
            }
            Machine::Post => self.done > 0,
            Machine::Pod
            | Machine::Winch
            | Machine::Lab
            | Machine::Loader
            | Machine::SteelLoader
            | Machine::Hatch
            | Machine::Door => false,
        }
    }
}

/// A page of the pod's window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Page {
    /// Sell the hold, and what storage has too much of.
    #[default]
    Sell,
    /// Store things and take them out.
    Store,
    /// Build things.
    Build,
    /// Say how much of everything there should be.
    Limits,
}

impl Page {
    /// Every page, from left to right.
    pub const ALL: [Self; 4] = [Self::Sell, Self::Store, Self::Build, Self::Limits];
}

/// The window that is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Desk {
    /// The station it belongs to, as an index into [`Base::stations`].
    pub station: usize,
    /// The page of the pod's that shows.
    pub page: Page,
    /// The plan that is picked on the build page, or the topic at a research
    /// station.
    pub plan: usize,
}

/// Goods on their way to the ship.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rocket {
    /// Ticks since it was launched. It is gone after [`FLIGHT`].
    pub age: u32,
    /// What the goods bring.
    pub money: u64,
}

/// Everything that stands, and what it is up to.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Base {
    /// The pod, which comes first, and the machines in the order they were built.
    pub stations: Vec<Station>,
    /// The window that is open.
    pub desk: Option<Desk>,
    /// The splitter's window that is open instead.
    pub sorter: Option<Sorter>,
    /// Ticks until the pod is down and open. The robot is in it until then.
    pub landing: u32,
    /// The rocket that is leaving.
    pub rocket: Option<Rocket>,
    /// What was sold while a rocket was leaving. The next takes it.
    pub waiting: u64,
    /// Whether the robot is at the pod, where its battery charges.
    pub charging: bool,
    /// The winch whose car the robot stands in.
    pub riding: Option<usize>,
    /// How many of an item stay when the rest is sold. Of the others, storage
    /// sells nothing.
    pub keeps: BTreeMap<ItemId, u64>,
    /// How many of an item are enough. Once storage has them, hatches hold back what
    /// machines would only make more of them from.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub stops: BTreeMap<ItemId, u64>,
    /// What there has ever been in the hold or in storage. The windows of the pod keep
    /// a place for it when it runs out.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub had: BTreeSet<ItemId>,
    /// The plan that the build page was last at.
    #[serde(skip_serializing_if = "is_zero")]
    pub plan: usize,
    /// The conveyors, and what rides on them.
    pub belts: Belts<ItemId>,
    /// The way that the next one goes, and the next loader.
    pub way: Way,
    /// The item that is placed as blocks, unless it is dirt.
    pub block: Option<ItemId>,
    /// What bricks are put down as.
    #[serde(skip_serializing_if = "Form::is_first")]
    pub form: Form,
    /// The pieces of wall that are left of the last brick of each kind.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub spare: BTreeMap<ItemId, u8>,
    /// Whether a tool digs only the tile under the pointer. Otherwise it finds
    /// what is in the way there.
    pub precise: bool,
    /// Whether the labels over machines, nodes and the elevator stay hidden, so that they
    /// aren't in the way. The keys on them work all the same.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub unlabelled: bool,
    /// How splitters treat their sides, unless they just share evenly. The belts
    /// only know the items that this comes down to.
    pub sorts: BTreeMap<TilePos, Sides>,
    /// The ducts, which join hatches to the pod.
    pub ducts: Net,
    /// What the player copied off a loader, a splitter or a hatch.
    pub clip: Option<Copied>,
    /// Whether the one in hand gets that when it is placed.
    pub stamps: bool,
    /// What the machines make and use, and what is wrong with them.
    pub flow: Flow,
    /// Whether the window with all of that is open.
    pub overview: bool,
}

impl Base {
    /// The station whose window is open.
    pub fn opened(&self) -> Option<&Station> {
        self.stations.get(self.desk?.station)
    }
}

fn is_zero(number: &usize) -> bool {
    *number == 0
}

/// Whether a button that builds or takes, held down for so many ticks, does it again now.
/// It gets faster after a while.
pub fn again(ticks: u32) -> bool {
    let gap = if ticks < 90 { 6 } else { 3 };
    ticks >= 24 && ticks.is_multiple_of(gap)
}

/// Something the player does in a station's window. Items move between the
/// hold and the station whose window is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// Close the window.
    Close,
    /// Turn to a page of the pod's.
    Turn(Page),
    /// Put all of an item in, or as much as fits. Machines get it from storage
    /// too: see [`crate::stores`].
    Put(ItemId),
    /// Put in everything that fits, as [`Mine::filling`] says. Bricks and parts to build
    /// with only go to storage once there is nothing else.
    ///
    /// [`Mine::filling`]: crate::game::Mine::filling
    PutAll,
    /// Let a furnace take only one kind of ore, or a loader only one item, or any
    /// again. On the picked side of a splitter and for a hatch only the latter.
    Lock(Option<ItemId>),
    /// Take so many of an item out, or as many as fit in the hold.
    Take(ItemId, u32),
    /// Take out everything that a machine made, or the parts to build with that
    /// storage has.
    TakeAll,
    /// Sell what [`Mine::surplus`] says of an item.
    ///
    /// [`Mine::surplus`]: crate::game::Mine::surplus
    Sell(ItemId),
    /// Sell that of everything.
    SellAll,
    /// Sell all that the hold has of an item, or of everything. Storage keeps what
    /// it has.
    SellHold(Option<ItemId>),
    /// Keep this many of an item when the rest is sold, or all that storage has.
    Keep(ItemId, Option<u32>),
    /// Stop making an item once storage has this many, or never.
    Stop(ItemId, Option<u32>),
    /// Pick a plan, or a topic at a research station.
    Pick(usize),
    /// Build the plan with this number into the hold.
    Build(usize),
    /// Build it once more, because the button is still held down.
    More(usize),
    /// Pack up a machine with everything in it.
    PackUp,
    /// Send a winch's car this many tiles below its foot.
    Go(u32),
    /// Study the topic with this number at a research station.
    Study(usize),
    /// Turn a loader, or all that a splitter's sides are set to.
    Twist,
    /// Take an item out of the hold in hand, to put it down. Needs no window.
    Wield(ItemId),
    /// Take what is at this place of [`Mine::bar`] in hand. Needs no window.
    ///
    /// [`Mine::bar`]: crate::game::Mine::bar
    Hand(usize),
    /// Pick a side of a splitter.
    Side(Way),
    /// Say when that side gets its turn.
    Rank(Rank),
    /// Let only this item leave on that side, with others that were named, or no
    /// longer. A loader takes it as well, or no longer. A hatch lets it out next in
    /// line.
    Name(ItemId),
    /// Say whether what was named for that side leaves nowhere else.
    Alone(bool),
    /// The same for a whole group. A furnace takes nothing else.
    Group(Group),
    /// Take what is at this place out of a hatch's line.
    Cut(usize),
    /// Say whether a hatch lets out all that storage has, also what is to stay there.
    Drain(bool),
    /// Copy the settings of a loader, a splitter or a hatch.
    Copy,
    /// Give it those that were copied.
    Paste,
    /// Open the overview of the mine. Needs no window.
    Overview,
    /// Mute the trouble at this tile and all that is like it, or no longer.
    Mute(TilePos),
}

impl From<Order> for Command {
    fn from(order: Order) -> Self {
        let small = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        let mut b = 0;
        let (kind, a) = match order {
            Order::Close => (0, 0),
            Order::Turn(page) => (1, page as u32),
            Order::Put(item) => (2, item.0),
            Order::PutAll => (3, 0),
            Order::Take(item, count) => {
                b = count;
                (4, item.0)
            }
            Order::TakeAll => (5, 0),
            Order::Sell(item) => (6, item.0),
            Order::SellAll => (7, 0),
            Order::Pick(plan) => (8, small(plan)),
            Order::Build(plan) => (9, small(plan)),
            Order::More(plan) => (26, small(plan)),
            Order::PackUp => (10, 0),
            Order::Go(to) => (11, to),
            Order::Study(topic) => (12, small(topic)),
            Order::Twist => (15, 0),
            Order::Wield(item) => (16, item.0),
            Order::Hand(at) => (17, small(at)),
            Order::Side(way) => (19, way as u32),
            Order::Rank(rank) => (20, rank as u32),
            Order::Name(item) => (21, item.0),
            Order::Copy => (22, 0),
            Order::Paste => (23, 0),
            Order::Overview => (28, 0),
            Order::Mute(at) => {
                b = at.y as u32;
                (29, at.x as u32)
            }
            Order::Group(group) => (24, group as u32),
            Order::Cut(at) => (25, small(at)),
            Order::Alone(alone) => (27, u32::from(alone)),
            Order::Drain(drains) => (30, u32::from(drains)),
            Order::Keep(item, keep) => {
                b = keep.map_or(0, |keep| keep.saturating_add(1));
                (14, item.0)
            }
            Order::Stop(item, stop) => {
                b = stop.map_or(0, |stop| stop.saturating_add(1));
                (31, item.0)
            }
            Order::SellHold(item) => {
                b = u32::from(item.is_some());
                (18, item.map_or(0, |item| item.0))
            }
            Order::Lock(item) => {
                b = u32::from(item.is_some());
                (13, item.map_or(0, |item| item.0))
            }
        };
        Self { kind, a, b }
    }
}

impl Order {
    /// Reads an order back from the input, if it is one.
    pub fn read(command: Command) -> Option<Self> {
        let a = command.a;
        Some(match command.kind {
            0 => Self::Close,
            1 => Self::Turn(*Page::ALL.get(a as usize)?),
            2 => Self::Put(ItemId(a)),
            3 => Self::PutAll,
            4 => Self::Take(ItemId(a), command.b),
            5 => Self::TakeAll,
            6 => Self::Sell(ItemId(a)),
            7 => Self::SellAll,
            8 => Self::Pick(a as usize),
            9 => Self::Build(a as usize),
            10 => Self::PackUp,
            11 => Self::Go(a),
            12 => Self::Study(a as usize),
            13 => Self::Lock((command.b == 1).then_some(ItemId(a))),
            14 => Self::Keep(ItemId(a), command.b.checked_sub(1)),
            15 => Self::Twist,
            16 => Self::Wield(ItemId(a)),
            17 => Self::Hand(a as usize),
            18 => Self::SellHold((command.b == 1).then_some(ItemId(a))),
            19 => Self::Side(*Way::ALL.get(a as usize)?),
            20 => Self::Rank(crate::setup::rank(a)?),
            21 => Self::Name(ItemId(a)),
            22 => Self::Copy,
            23 => Self::Paste,
            27 => Self::Alone(a == 1),
            24 => Self::Group(*Group::ALL.get(a as usize)?),
            25 => Self::Cut(a as usize),
            26 => Self::More(a as usize),
            28 => Self::Overview,
            30 => Self::Drain(a == 1),
            31 => Self::Stop(ItemId(a), command.b.checked_sub(1)),
            29 => Self::Mute(TilePos::new(a as i32, command.b as i32)),
            _ => return None,
        })
    }
}
