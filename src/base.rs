//! What stands in the world: the drop pod and the machines the robot builds.

use oxel_core::Command;
use oxel_inventory::ItemId;
use oxel_inventory::container::{Container, Rule, Slot};
use oxel_tiles::TilePos;
use oxel_tiles::glam::DVec2;
use serde::{Deserialize, Serialize};

use crate::items::{Items, Recipe};
use crate::lift::Lift;
use crate::rig::bins;

/// How many kilograms the pod stores.
const STORE: u64 = 2000;
/// How much ore and coal a furnace takes, and how much it makes before it stops.
const ORE: u64 = 100;
const COAL: u64 = 50;
const MADE: u64 = 100;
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

/// A kind of station.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Machine {
    /// What the robot came in. There is one, and it stays where it landed.
    Pod,
    /// It burns coal to make bars.
    Furnace,
    /// It carries the robot up and down a shaft. See [`crate::lift`].
    Winch,
    /// It finds things out. See [`crate::research`].
    Lab,
    /// It digs up the ore around it. See [`crate::rig`].
    Rig,
    /// It burns coal to charge the robot.
    Post,
}

impl Machine {
    /// Its name, for the player.
    pub fn label(self) -> &'static str {
        match self {
            Self::Pod => "Drop pod",
            Self::Furnace => "Furnace",
            Self::Winch => "Winch",
            Self::Lab => "Research station",
            Self::Rig => "Auto drill",
            Self::Post => "Charging post",
        }
    }

    /// How many tiles wide and tall it is.
    pub fn size(self) -> [i32; 2] {
        match self {
            Self::Pod => [6, 7],
            Self::Furnace => [3, 3],
            Self::Winch => [4, 5],
            Self::Lab => [5, 4],
            Self::Rig => [3, 4],
            Self::Post => [2, 3],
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
    /// What is in it. A furnace has the slots [`IN`], [`FUEL`] and [`OUT`], and
    /// a winch one for everything that its next length takes. An auto drill and
    /// a charging post keep coal in [`crate::rig::TANK`], and the drill what it
    /// digs up in the others.
    pub store: Container,
    /// Ticks of heat left from the coal that burns now.
    pub heat: u32,
    /// Ticks of work done on the batch in the furnace. In an auto drill and a
    /// charging post it isn't 0 while they work.
    pub done: u32,
    /// The car of a winch.
    #[serde(default)]
    pub lift: Option<Lift>,
    /// The tile that an auto drill digs at.
    #[serde(default)]
    pub goal: Option<TilePos>,
}

impl Station {
    /// Any station but a winch with nothing in it. For those there is
    /// [`Station::winch`].
    pub fn new(machine: Machine, at: TilePos, items: &Items, recipes: &[Recipe]) -> Self {
        let store = match machine {
            Machine::Pod | Machine::Winch => Container::loose(Some(STORE)),
            Machine::Furnace => {
                let ores = recipes.iter().map(|recipe| recipe.takes.0).collect();
                let coal = items.find("coal").into_iter().collect();
                Container::fixed(vec![
                    Slot::new(Rule::Only(ores), Some(ORE)),
                    Slot::new(Rule::Only(coal), Some(COAL)),
                    Slot::new(Rule::Output, Some(MADE)),
                ])
            }
            Machine::Rig | Machine::Post => bins(machine, items),
            Machine::Lab => Container::fixed(Vec::new()),
        };
        Self {
            machine,
            at,
            store,
            heat: 0,
            done: 0,
            lift: None,
            goal: None,
        }
    }

    /// Makes a furnace take what `recipes` do, with everything left in it.
    pub(crate) fn refit_slots(&mut self, items: &Items, recipes: &[Recipe]) {
        let new = Self::new(self.machine, self.at, items, recipes).store;
        let slots = new.slots().iter().zip(self.store.slots());
        let slots = slots.map(|(new, old)| Slot {
            stack: old.stack.clone(),
            ..new.clone()
        });
        self.store = Container::fixed(slots.collect());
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
        let leg = self.has_leg(pos.x - self.at.x);
        leg && self.covers(pos.offset(0, -1)) && !self.covers(pos)
    }

    /// What a furnace makes of what is in it now.
    pub fn recipe<'a>(&self, recipes: &'a [Recipe]) -> Option<&'a Recipe> {
        let ore = self.store.get(IN)?.item;
        recipes.iter().find(|recipe| recipe.takes.0 == ore)
    }

    /// Whether a furnace, an auto drill or a charging post is at work.
    pub fn works(&self) -> bool {
        match self.machine {
            Machine::Furnace => self.heat > 0 && self.done > 0,
            Machine::Rig => self.goal.is_some() && self.done > 0,
            Machine::Post => self.done > 0,
            Machine::Pod | Machine::Winch | Machine::Lab => false,
        }
    }
}

/// A page of the pod's window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Page {
    /// Sell the hold.
    #[default]
    Sell,
    /// Store things and take them out.
    Store,
    /// Build things.
    Build,
}

impl Page {
    /// Every page, from left to right.
    pub const ALL: [Self; 3] = [Self::Sell, Self::Store, Self::Build];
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
}

impl Base {
    /// The station whose window is open.
    pub fn opened(&self) -> Option<&Station> {
        self.stations.get(self.desk?.station)
    }
}

/// Something the player does in a station's window. Items move between the
/// hold and the station whose window is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// Close the window.
    Close,
    /// Turn to a page of the pod's.
    Turn(Page),
    /// Put all of an item in, or as much as fits.
    Put(ItemId),
    /// Put in everything that fits.
    PutAll,
    /// Take all of an item out, or as much as fits in the hold.
    Take(ItemId),
    /// Take out everything that fits. From a furnace, what it made.
    TakeAll,
    /// Sell all of an item in the hold.
    Sell(ItemId),
    /// Sell the hold.
    SellAll,
    /// Pick a plan, or a topic at a research station.
    Pick(usize),
    /// Build the plan with this number into the hold.
    Build(usize),
    /// Pack up a machine with everything in it.
    PackUp,
    /// Send a winch's car this many tiles below its foot.
    Go(u32),
    /// Study the topic with this number at a research station.
    Study(usize),
}

impl From<Order> for Command {
    fn from(order: Order) -> Self {
        let small = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        let (kind, a) = match order {
            Order::Close => (0, 0),
            Order::Turn(page) => (1, page as u32),
            Order::Put(item) => (2, item.0),
            Order::PutAll => (3, 0),
            Order::Take(item) => (4, item.0),
            Order::TakeAll => (5, 0),
            Order::Sell(item) => (6, item.0),
            Order::SellAll => (7, 0),
            Order::Pick(plan) => (8, small(plan)),
            Order::Build(plan) => (9, small(plan)),
            Order::PackUp => (10, 0),
            Order::Go(to) => (11, to),
            Order::Study(topic) => (12, small(topic)),
        };
        Self { kind, a, b: 0 }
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
            4 => Self::Take(ItemId(a)),
            5 => Self::TakeAll,
            6 => Self::Sell(ItemId(a)),
            7 => Self::SellAll,
            8 => Self::Pick(a as usize),
            9 => Self::Build(a as usize),
            10 => Self::PackUp,
            11 => Self::Go(a),
            12 => Self::Study(a as usize),
            _ => return None,
        })
    }
}
