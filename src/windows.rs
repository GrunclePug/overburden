//! The windows of what stands in the world: the drop pod's three pages, the
//! furnace and the winch. They show the game and send [`Order`]s.

use oxel_2d::{Art, ArtError, Canvas, Hud, SpriteId};
use oxel_core::libm;
use oxel_inventory::ItemId;
use oxel_inventory::container::{Slot, Stack};
use oxel_tiles::TilePos;

use overburden::base::{CARBON, Desk, FLIGHT, FUEL, IN, Machine, OUT, Order, Page, Station};
use overburden::game::{Act, Held, KIT, Mine};
use overburden::heads;
use overburden::items::{Group, Item, Plan, Product, Recipe, Section};
use overburden::setup::Sorter;
use overburden::stores::{ARMFUL, parts};

use crate::alerts::Alerts;
use crate::feeders::{self, Feeders};
use crate::hud::ease;
use crate::options::{short, tight};
use crate::overview::Overview;
use crate::panel::{CREAM, GOLD, Panel, RED, ROW, Row, WHITE, ink, over, places};
use crate::picker;
use crate::sides;
use crate::spout;
use crate::stock::{self, Goods, Line, Purse, label};
use crate::tree::{self, Tree};
use crate::widgets::{DIM, Extra, Hand, Press};
use crate::winch::Winch;

/// Ticks a window takes to settle, and to change its height with its page.
const SETTLE: f32 = 8.0;
/// Ticks the player has to say yes to packing up.
const SURE: u32 = 180;
/// How much of the world's light an open window takes.
const SHADE: f32 = 0.4;
/// Where the depth strip ends.
const LEFT: i32 = 42;
/// The gap between a window and the hold.
const GAP: i32 = 9;
/// What the hotbar takes from the bottom, and the robot's state from the top
/// left.
const BOTTOM: i32 = 56;
const STATUS: [i32; 2] = [160, 62];
/// How wide the pod's window is, and how tall at most.
const POD: [i32; 2] = [372, 262];
const FURNACE: [i32; 2] = [346, 200];
/// As with the pod, there may be more room than the winch needs.
const WINCH: [i32; 2] = [346, 226];
/// The least height that its lists need.
const LOW: i32 = 200;
/// How far down the pages of the pod's window begin.
const TOP: i32 = 60;
/// The room for the buttons below them.
pub const FOOT: i32 = 38;
/// The least height the pod's window needs for its lists.
const LEAST: i32 = 220;
/// How wide a number is with a button on each side of it.
const STEPPER: i32 = 56;
/// The same for the limits, where four digits are common.
const DIAL: i32 = 62;
/// The room for the sections beside a list, and from one of them to the next.
const RAIL: i32 = 26;
const TAB: i32 = 25;
/// The room below the plans for what the one picked is for.
const ABOUT: i32 = 16;
/// The least room for two columns of items beside each other.
const PAIR: i32 = 300;
/// Screen pixels that a notch of the wheel moves Oxel's lists by.
const NOTCH: f32 = 36.0;
/// The ID of the first list, for Oxel.
const LISTS: u64 = 0x6f62_0000_0000;
/// A furnace that burns.
pub const FIRE: u32 = 0xffb35c;
/// What filling a machine up adds, and a lock on a slot.
const MORE: u32 = 0x9dff8a;
const LOCK: [u32; 3] = [0xfff3b0, GOLD, 0xc98a1e];

/// The sections of each page of the pod's, some of them side by side.
const SELLS: &[&[Section]] = &[&[Section::Raw], &[Section::Made]];
const STORES: &[&[Section]] = &[
    &[Section::Raw, Section::Made],
    &[Section::Blocks],
    &[Section::Belts],
    &[Section::Machines],
    &[Section::Tools],
];
const BUILDS: &[&[Section]] = &[
    &[Section::Tools],
    &[Section::Machines],
    &[Section::Belts],
    &[Section::Blocks],
];

const PAGES: [(Page, &str); 4] = [
    (Page::Sell, "Sell"),
    (Page::Store, "Storage"),
    (Page::Build, "Build"),
    (Page::Limits, "Limits"),
];

/// What the mouse is at during a picture, and what comes of it.
pub struct Touch {
    pub hand: Hand,
    /// What the player clicked on.
    pub order: Option<Order>,
    /// What keeps the mouse out of the world, in pixels of the canvas.
    pub claims: Vec<[i32; 4]>,
    /// What to say beside the pointer, and whether it is bad news.
    pub hint: Option<(String, bool)>,
}

impl Touch {
    pub fn new(hand: Hand) -> Self {
        Self {
            hand,
            order: None,
            claims: Vec::new(),
            hint: None,
        }
    }

    /// Whether the mouse is over something that does `order` when clicked.
    pub fn press(&mut self, rect: [i32; 4], order: Order) -> bool {
        let near = self.hand.over(rect);
        // Holding the button down takes more and more.
        let more = self.hand.again && matches!(order, Order::Take(..));
        if near && (self.hand.clicked || more) {
            self.order = Some(order);
        }
        near
    }

    /// As [`Touch::press`], for an [`Offer`]. It says what a click would do.
    pub fn take_up(&mut self, rect: [i32; 4], offer: Offer) -> bool {
        if !self.hand.over(rect) {
            return false;
        }
        let order = offer.as_ref().ok().map(|&(order, _)| order);
        self.hint = Some(match offer {
            Ok((_, text)) => (text, false),
            Err(text) => (text, true),
        });
        order.is_some_and(|order| self.press(rect, order))
    }
}

/// What a click on an item does and how to say it, or why it does nothing.
pub type Offer = Result<(Order, String), String>;

/// So many of an item, in a sentence.
pub fn count_of(count: &str, label: &str) -> String {
    let name = label.to_lowercase();
    let end = plural(&name).filter(|_| count != "1").unwrap_or("");
    format!("{count} {name}{end}")
}

/// What to add to a name for more than one, unless it can't be counted.
fn plural(name: &str) -> Option<&'static str> {
    const THINGS: [&str; 13] = [
        "bar", "brick", "crystal", "furnace", "charge", "station", "drill", "post", "conveyor",
        "loader", "splitter", "duct", "platform",
    ];
    if THINGS.iter().any(|end| name.ends_with(end)) {
        Some("s")
    } else {
        let hisses = ["winch", "lens", "hatch"].iter();
        hisses
            .into_iter()
            .any(|end| name.ends_with(end))
            .then_some("es")
    }
}

/// Any number of an item, in a sentence.
pub fn many(label: &str) -> String {
    let name = label.to_lowercase();
    let end = plural(&name).unwrap_or("");
    name + end
}

/// What a click on an item in the hold does while a window is open.
pub fn give(game: &Mine, goods: &Goods, item: ItemId) -> Option<Offer> {
    if let Some(sorter) = game.base.sorter {
        return sides::give(game, sorter, item);
    }
    let desk = game.base.desk?;
    let station = game.base.opened()?;
    let have = game.hold.count(item);
    let pod = station.machine == Machine::Pod;
    let lab = station.machine == Machine::Lab;
    if pod && desk.page == Page::Build || lab || have == 0 {
        return None;
    }
    if station.machine.is_loader() {
        return picker::give(game, station, item);
    }
    if station.machine == Machine::Hatch {
        return Some(spout::give(game, goods, station, item));
    }
    Some(if pod && desk.page == Page::Sell {
        hold_sale(game, goods, item)
    } else {
        put(game, goods, desk.station, item)
    })
}

/// What a click on an item in the hold does while no window is open: it takes in
/// hand what can be put down.
pub fn wield(game: &Mine, item: ItemId) -> Option<Offer> {
    let index = game.hand_for(item).filter(|_| game.hold.count(item) > 0)?;
    let name = label(game, item).to_lowercase();
    let text = match KIT[index].1 {
        _ if index == game.held && game.item_of(index) == Some(item) => {
            format!("Put the {name} away")
        }
        Held::Block => format!("Build with {name}"),
        _ => format!("Take the {name}"),
    };
    Some(Ok((Order::Wield(item), text)))
}

/// What a click does that sells what the hold has of an item.
fn hold_sale(game: &Mine, goods: &Goods, item: ItemId) -> Offer {
    if game.worth(item) == 0 {
        return Err("Nobody buys this".to_owned());
    }
    let count = goods.number(game.hold.count(item));
    let text = format!("Sell {}", count_of(&count, label(game, item)));
    Ok((Order::SellHold(Some(item)), text))
}

/// What a click does that sells what there is too much of.
fn sale(game: &Mine, goods: &Goods, item: ItemId) -> Offer {
    let count = game.surplus(item);
    if count > 0 {
        let some = count_of(&goods.number(count), label(game, item));
        return Ok((Order::Sell(item), format!("Sell {some}")));
    }
    Err(match game.base.keeps.get(&item) {
        _ if game.worth(item) == 0 => "Nobody buys this".to_owned(),
        Some(&keep) => format!("You keep {} of these", goods.number(keep)),
        None => "Storage keeps all of these. Lower it with -".to_owned(),
    })
}

/// How many of an item the player can choose to keep.
const KEEPS: [u64; 11] = [0, 10, 25, 50, 100, 250, 500, 1000, 2500, 5000, 10_000];

/// The next smaller and the next larger choice, with `None` for everything in
/// storage. From there it goes to the first that leaves some of `supply` over.
fn nearest(keep: Option<u64>, supply: u64) -> (Option<Option<u64>>, Option<Option<u64>>) {
    let most = keep.unwrap_or(supply.max(1));
    let less = KEEPS.iter().rev().find(|&&step| step < most);
    let more = KEEPS.iter().find(|&&step| step > most);
    (
        less.map(|&step| Some(step)),
        keep.is_some().then_some(more.copied()),
    )
}

/// The next smaller and the next larger limit, with `None` below them all.
fn climb(limit: Option<u64>) -> [Option<Option<u64>>; 2] {
    let mut steps = KEEPS.iter().copied().filter(|&step| step > 0);
    let less = limit.map(|limit| steps.clone().rev().find(|&step| step < limit));
    let more = steps.find(|&step| step > limit.unwrap_or(0));
    [less, more.map(Some)]
}

/// A limit in an order.
fn limited(to: Option<u64>) -> Option<u32> {
    to.map(|to| u32::try_from(to).unwrap_or(u32::MAX - 1))
}

/// What a click does that puts an item in a station.
pub fn put(game: &Mine, goods: &Goods, index: usize, item: ItemId) -> Offer {
    let load = game.load(index, item);
    if load.count() > 0 {
        let many = count_of(&goods.number(load.count()), label(game, item));
        let from = match (load.hold, load.storage) {
            (_, 0) => String::new(),
            (0, _) => " from storage".to_owned(),
            (_, some) => format!(", {} from storage", goods.number(some)),
        };
        return Ok((Order::Put(item), format!("Put in {many}{from}")));
    }
    let station = &game.base.stations[index];
    let mut slots = station.store.slots().iter();
    let locked = |slot: &Slot| slot.filter.is_some() && slot.rule.takes(item);
    Err(if slots.clone().any(|slot| slot.takes(&game.items, item)) {
        if game.supply(item) == 0 {
            "You have none"
        } else if station.machine == Machine::Winch {
            "It has enough of this"
        } else {
            "No room for it now"
        }
    } else if slots.any(locked) {
        "It is locked to something else"
    } else {
        "It doesn't go in here"
    }
    .to_owned())
}

/// What a click on an item in a station does. Out of storage it takes a handful.
pub fn take(game: &Mine, goods: &Goods, station: &Station, item: ItemId) -> Offer {
    let have = station.store.count(item);
    match game.room(item) {
        0 => Err("The hold is full".to_owned()),
        room => {
            let most = have.min(room);
            let handful = match station.machine {
                Machine::Pod => game.handful(item).min(most),
                _ => most,
            };
            let count = goods.number(handful);
            let some = goods.key(Act::Whole).filter(|_| handful < most.min(ARMFUL));
            let all = goods
                .key(Act::Precise)
                .filter(|_| ARMFUL.max(handful) < most);
            let text = match (some, all) {
                (Some(some), Some(all)) => {
                    format!("Take {count}, {ARMFUL} with {some}, or all with {all}")
                }
                (Some(key), None) | (None, Some(key)) => {
                    format!("Take {count}, or all with {key}")
                }
                (None, None) => format!("Take {}", count_of(&count, label(game, item))),
            };
            let count = u32::try_from(handful).unwrap_or(u32::MAX);
            Ok((Order::Take(item, count), text))
        }
    }
}

/// What a furnace is up to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Working,
    NeedsOre,
    NeedsCoal,
    Full,
}

impl State {
    pub fn of(station: &Station, game: &Mine) -> Self {
        let Some(recipe) = station.recipe(&game.recipes) else {
            return Self::NeedsOre;
        };
        let batch = Stack::new(recipe.makes.0, recipe.makes.1);
        let last = station.melted(recipe) + 1 >= recipe.takes.1;
        if last && !station.store.can_make(&game.items, &[batch]) {
            Self::Full
        } else if station.lacks_coal(recipe) {
            Self::NeedsCoal
        } else {
            Self::Working
        }
    }

    fn text(self) -> (&'static str, u32) {
        match self {
            Self::Working => ("Working", FIRE),
            Self::NeedsOre => ("Needs ore", GOLD),
            Self::NeedsCoal => ("Needs coal", RED),
            Self::Full => ("Full", RED),
        }
    }
}

/// How many batches a furnace still makes, the ticks until it stops, and whether
/// its coal lasts for all that it could do.
fn ahead(station: &Station, recipe: &Recipe) -> (u64, u64, bool) {
    let slot = &station.store.slots()[OUT];
    let made = slot.stack.map_or(0, |stack| stack.count);
    let room = slot.most.unwrap_or(u64::MAX).saturating_sub(made) / recipe.makes.1;
    // It stops before the last piece of a batch that there is no room for.
    let (melted, each) = (station.melted(recipe), recipe.takes.1);
    let most = room.saturating_mul(each).saturating_add(each - 1);
    let pieces = most.min(melted + station.store.count(recipe.takes.0));
    let done = recipe.until(melted) + u64::from(station.done);
    let there = |slot| {
        station
            .store
            .get(slot)
            .map_or(0, |stack: &Stack| stack.count)
    };
    let burn = u64::from(station.machine.burn());
    let need = recipe.until(pieces).saturating_sub(done);
    let Some((_, carbon)) = recipe.with else {
        let heat = u64::from(station.heat) + there(FUEL) * burn;
        return if heat >= need {
            (pieces / each, need, true)
        } else {
            ((heat + done) / u64::from(recipe.ticks), heat, false)
        };
    };
    // It splits its coal, so what counts is how much there is of it.
    let coal = there(FUEL) + there(CARBON);
    let heat = |batches: u64| (u64::from(recipe.ticks) * batches).saturating_sub(done);
    let takes = |batches: u64| {
        let fire = heat(batches).saturating_sub(u64::from(station.heat));
        fire.div_ceil(burn) + batches * carbon
    };
    let all = pieces / each;
    let batches = (0..=all).rev().find(|&batches| takes(batches) <= coal);
    let batches = batches.unwrap_or(0);
    if batches == all {
        (all, need, true)
    } else {
        (batches, heat(batches), false)
    }
}

/// How long ticks are, for the player.
pub fn span(ticks: u64) -> String {
    let seconds = ticks.div_ceil(60);
    match (seconds / 60, seconds % 60) {
        (0, seconds) => format!("{seconds} s"),
        (minutes, 0) => format!("{minutes} min"),
        (minutes, seconds) => format!("{minutes} min {seconds} s"),
    }
}

/// Where a window goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spot {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    /// How tall it can be.
    pub h: i32,
    /// Whether it covers the robot's battery and money.
    pub covers: bool,
}

/// Finds a place for a window that takes up to `size`: in the middle of the
/// canvas, unless that is in the way of the hold, which begins at `hold`, or of
/// the robot's state. Where there is no room for `least` rows of pixels below
/// that, the window covers it.
fn place([width, height]: [i32; 2], size: [i32; 2], least: i32, hold: i32) -> Spot {
    let w = size[0].min(hold - GAP - LEFT);
    let x = ((width - w) / 2).min(hold - GAP - w).max(LEFT);
    let end = height - BOTTOM;
    let beside = x >= STATUS[0];
    let covers = !beside && end - STATUS[1] < least;
    let top = if beside || covers { 8 } else { STATUS[1] };
    let h = size[1].min(end - top);
    let y = (8 + (end - 8 - h) / 2).max(top);
    Spot { x, y, w, h, covers }
}

/// Finds a place for a window that everything else makes room for.
fn alone([width, height]: [i32; 2], size: [i32; 2]) -> Spot {
    let [w, h] = [size[0].min(width - 16), size[1].min(height - 16)];
    Spot {
        x: (width - w) / 2,
        y: (height - h) / 2,
        w,
        h,
        covers: true,
    }
}

/// How tall each of so many rows is in a list, and how many of them show. A list closes
/// up a little if all of it fits then.
fn spacing(tall: i32, rows: usize) -> (i32, usize) {
    // For the grass on the first ground, and the edges of up to four of them.
    let room = tall - 11;
    let most = |each: i32| (room / each).max(1) as usize;
    let mut tries = (ROW - 2..=ROW).rev();
    let each = tries.find(|&each| most(each) >= rows).unwrap_or(ROW);
    (each, most(each))
}

/// How many rows of a list show, and from which one on.
fn part(all: usize, most: usize, first: usize) -> std::ops::Range<usize> {
    let first = first.min(all.saturating_sub(most));
    first..all.min(first + most)
}

/// The part of a window's bottom that a button takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Half {
    Left,
    Right,
    Both,
    /// As [`Half::Both`], for the button that is on the right elsewhere.
    Whole,
}

/// What a window shows.
#[derive(Clone, Copy)]
pub struct Sight<'a> {
    pub goods: &'a Goods,
    pub game: &'a Mine,
    pub station: &'a Station,
    pub desk: Desk,
}

/// The plans on the build page, and what of them is new.
struct Shelf {
    /// Which plans are known.
    known: Vec<bool>,
    /// Which became known and weren't picked since.
    new: Vec<bool>,
    /// The plans from the top of the page down.
    order: Vec<usize>,
}

impl Shelf {
    /// The shelf of a game as it is, where nothing is new.
    fn new(game: &Mine) -> Self {
        let known = |plan| game.secret(plan).is_none();
        let mut shelf = Self {
            known: (0..game.plans.len()).map(known).collect(),
            new: vec![false; game.plans.len()],
            order: Vec::new(),
        };
        shelf.sort(game);
        shelf
    }

    /// Follows the game for a tick. `picked` is the plan the player is at.
    fn follow(&mut self, game: &Mine, picked: Option<usize>) {
        for (plan, (known, new)) in self.known.iter_mut().zip(&mut self.new).enumerate() {
            let now = game.secret(plan).is_none();
            *new = (*new || now && !*known) && picked != Some(plan);
            *known = now;
        }
        // The next head for a tool comes below the one it got just now.
        let next = (0..game.plans.len()).filter(|&plan| {
            let head = matches!(game.plans[plan].makes, Product::Head(..));
            head && game.offers(plan)
        });
        for plan in next {
            if !self.order.contains(&plan) {
                let above = self.order.iter().position(|&other| other + 1 == plan);
                let at = above.map_or(self.order.len(), |above| above + 1);
                self.order.insert(at, plan);
            }
        }
    }

    /// Leaves out the tools that the robot has. The page does this when it opens, so
    /// that nothing moves under the mouse.
    fn sort(&mut self, game: &Mine) {
        self.order = (0..game.plans.len())
            .filter(|&plan| game.offers(plan) && !game.built(plan))
            .collect();
    }

    /// The plans of a section, from the top of the page down.
    fn of(&self, game: &Mine, section: Section) -> Vec<usize> {
        let order = self.order.iter().copied();
        order
            .filter(|&plan| game.plans[plan].section == section)
            .collect()
    }
}

/// What a section has to tell from the side of its page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Mark {
    Nothing,
    /// There is a new plan in it.
    New,
    /// Some of it sells.
    Sells,
    /// The first steps lead there.
    Lead,
}

/// What a window belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Open {
    Station(usize, Machine),
    Splitter(TilePos),
    /// The overview of the mine.
    Overview,
}

/// The windows, and what moves in them.
pub struct Windows {
    pod: SpriteId,
    furnace: SpriteId,
    blast: SpriteId,
    winch: (SpriteId, Winch),
    lab: (SpriteId, Tree),
    feeders: Feeders,
    /// The first ones, and those of steel.
    loader: [SpriteId; 2],
    splitter: SpriteId,
    hatch: SpriteId,
    pub overview: Overview,
    /// What is wrong in the mine.
    pub alerts: Alerts,
    shelf: Shelf,
    /// Whose window is open.
    open: Option<Open>,
    /// Ticks since then.
    age: u32,
    page: Page,
    /// The sections that the pages of the pod's were last at, for as long as the game
    /// runs. The build page is where its plan is.
    racks: [usize; 2],
    /// The plans that were last picked, one of each section.
    picks: Vec<usize>,
    /// What is in the station.
    store: Vec<Line>,
    /// Ticks left to say yes to packing up.
    sure: u32,
    /// Where the list is that the wheel moves, in pixels of the canvas, and
    /// how many of its rows don't show.
    list: Option<([i32; 4], usize)>,
    first: usize,
    /// How many windows there have been, which tells their lists apart. Those of the
    /// pod's window stay the same, and stay where they are.
    lists: u64,
    /// The list that `list` is about.
    drawn: u64,
    /// The page that the first steps lead to, and the plan there.
    pub lead: Option<(Page, Option<usize>)>,
}

impl Windows {
    pub fn new(art: &Art, game: &Mine) -> Result<Self, ArtError> {
        Ok(Self {
            pod: art.sprite("icon_pod")?,
            furnace: art.sprite("icon_furnace")?,
            blast: art.sprite("icon_blast_furnace")?,
            winch: (art.sprite("icon_winch")?, Winch::default()),
            lab: (art.sprite("icon_lab")?, Tree::new(art, game)?),
            feeders: Feeders::new(art, game)?,
            loader: [art.sprite("icon_loader")?, art.sprite("icon_steel_loader")?],
            splitter: art.sprite("icon_splitter")?,
            hatch: art.sprite("icon_hatch")?,
            overview: Overview::new(art)?,
            alerts: Alerts::default(),
            shelf: Shelf::new(game),
            open: None,
            age: 0,
            page: Page::Sell,
            racks: [0; 2],
            picks: Vec::new(),
            store: Vec::new(),
            sure: 0,
            list: None,
            first: 0,
            lists: 0,
            drawn: 0,
            lead: None,
        })
    }

    /// Follows the game, once after every tick.
    pub fn tick(&mut self, game: &Mine, goods: &Goods) {
        self.alerts.tick(game, goods);
        let station = game.base.opened();
        let desk = game.base.desk.filter(|desk| desk.page == Page::Build);
        let pod = station.is_some_and(|station| station.machine == Machine::Pod);
        let picked = desk.filter(|_| pod).map(|desk| desk.plan);
        self.shelf.follow(game, picked);
        if let Some(picked) = picked {
            let section = game.plans[picked].section;
            self.picks
                .retain(|&plan| game.plans[plan].section != section);
            self.picks.push(picked);
        }
        if game.base.overview {
            if self.open == Some(Open::Overview) {
                self.age = self.age.saturating_add(1);
            } else {
                self.open = Some(Open::Overview);
                self.age = 0;
                self.list = None;
                self.overview.open(game, self.alerts.all());
            }
            self.overview.tick(self.alerts.all());
            return;
        }
        if let Some(sorter) = game.base.sorter {
            let open = Some(Open::Splitter(sorter.at));
            let stays = self.open == open;
            self.age = if stays { self.age.saturating_add(1) } else { 0 };
            self.open = open;
            self.list = None;
            return;
        }
        let (Some(desk), Some(station)) = (game.base.desk, station) else {
            self.open = None;
            self.list = None;
            return;
        };
        self.sure = self.sure.saturating_sub(1);
        self.age = self.age.saturating_add(1);
        let counts = game.items.iter().map(|(id, _)| station.store.count(id));
        let open = Some(Open::Station(desk.station, station.machine));
        if self.open != open {
            self.open = open;
            self.shelf.sort(game);
            self.age = 0;
            self.sure = 0;
            self.lists += 1;
            self.page = desk.page;
            self.store = counts.map(Line::new).collect();
            self.winch.1.open(game, station);
            self.lab.1.open(game);
        } else {
            self.winch.1.tick(game, station);
            self.lab.1.tick(game);
            for (line, count) in self.store.iter_mut().zip(counts) {
                line.follow(count, 0);
            }
        }
        if self.page != desk.page {
            self.shelf.sort(game);
            self.page = desk.page;
        }
    }

    /// Whether a window shows.
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// Whether it is the pod's.
    pub fn is_pod(&self) -> bool {
        matches!(self.open, Some(Open::Station(_, Machine::Pod)))
    }

    /// Whether the window takes all the room there is.
    pub fn is_alone(&self) -> bool {
        matches!(
            self.open,
            Some(Open::Station(_, Machine::Lab) | Open::Overview)
        )
    }

    /// Whether the hold shows prices.
    pub fn sells(&self) -> bool {
        self.page == Page::Sell && self.is_pod()
    }

    /// Whether the pod's store shows.
    pub fn stores(&self) -> bool {
        self.page == Page::Store && self.is_pod()
    }

    /// Darkens the world behind a window.
    pub fn shade(&self, panel: &mut Panel<'_>) {
        if self.is_open() {
            panel.shade(SHADE * self.settled());
        }
    }

    fn settled(&self) -> f32 {
        ease((self.age + 1) as f32 / SETTLE)
    }

    /// Moves the list with the wheel, by a row for each notch. A pixel of the
    /// canvas is `scale` on the screen.
    pub fn wheel(&mut self, game: &Mine, hud: &mut Hud<'_>, scale: u32) {
        if self.open == Some(Open::Overview) {
            self.overview.wheel(hud, scale);
            return;
        }
        let id = self.list_id(game);
        let Some((rect, hidden)) = self.list.filter(|_| self.drawn == id) else {
            // Only the next picture tells how long it is. Until then it stays put.
            let down = hud.ui.scroll_region(id, [-1.0, -1.0, 0.0, 0.0], f32::MAX);
            self.first = (down / NOTCH).round() as usize;
            return;
        };
        let rect = rect.map(|side| side as f32 * scale as f32);
        let tall = rect[3] + hidden as f32 * NOTCH;
        let down = hud.ui.scroll_region(id, rect, tall);
        self.first = (down / NOTCH).round() as usize;
    }

    /// The ID of the list that shows, for Oxel. It keeps how far down each one is.
    fn list_id(&self, game: &Mine) -> u64 {
        LISTS
            + if self.is_pod() {
                self.page as u64 * 8 + self.rack(game) as u64
            } else {
                64 + self.lists
            }
    }

    /// The section that shows, by its number on the page.
    fn rack(&self, game: &Mine) -> usize {
        match self.page {
            Page::Sell | Page::Limits => self.racks[0],
            Page::Store => self.racks[1],
            Page::Build => {
                let plan = game.base.desk.and_then(|desk| game.plans.get(desk.plan));
                let mut racks = BUILDS.iter();
                let at = plan.and_then(|plan| racks.position(|rack| rack[0] == plan.section));
                at.unwrap_or(0)
            }
        }
    }

    /// Where the window that is open goes. `hold` is where the hold begins.
    pub fn spot(&self, canvas: [i32; 2], hold: i32) -> Option<Spot> {
        let machine = match self.open? {
            Open::Splitter(_) => return Some(place(canvas, sides::SIZE, sides::SIZE[1], hold)),
            Open::Overview => return Some(alone(canvas, tree::SIZE)),
            Open::Station(_, machine) => machine,
        };
        Some(match machine {
            Machine::Pod => place(canvas, POD, LEAST, hold),
            Machine::Furnace | Machine::BlastFurnace => place(canvas, FURNACE, FURNACE[1], hold),
            Machine::Winch => place(canvas, WINCH, LOW, hold),
            Machine::Lab => alone(canvas, tree::SIZE),
            Machine::Rig => place(canvas, feeders::RIG, feeders::RIG[1], hold),
            Machine::Post => place(canvas, feeders::POST, feeders::POST[1], hold),
            Machine::Loader | Machine::SteelLoader => {
                place(canvas, picker::SIZE, picker::SIZE[1], hold)
            }
            Machine::Hatch => place(canvas, spout::SIZE, spout::SIZE[1], hold),
            // It has none.
            Machine::Door => return None,
        })
    }

    /// Draws the window that is open.
    pub fn draw(
        &mut self,
        panel: &mut Panel<'_>,
        goods: &Goods,
        (carried, purse): (&[Line], &Purse),
        game: &Mine,
        touch: &mut Touch,
        hold: i32,
    ) {
        self.list = None;
        self.drawn = self.list_id(game);
        if game.base.overview {
            self.mine(panel, goods, game, touch, hold);
            return;
        }
        if let Some(sorter) = game.base.sorter {
            self.sorter(panel, goods, game, touch, sorter, hold);
            return;
        }
        let (Some(desk), Some(station)) = (game.base.desk, game.base.opened()) else {
            return;
        };
        if self.open != Some(Open::Station(desk.station, station.machine)) {
            return;
        }
        let Some(spot) = self.spot(panel.canvas().size(), hold) else {
            return;
        };
        let Spot { x, y, w, .. } = spot;
        let pod = station.machine == Machine::Pod;
        let h = spot.h;
        let y = self.drop(y);
        let rect = [x, y, w, h];
        let sight = Sight {
            goods,
            game,
            station,
            desk,
        };
        let icon = match station.machine {
            Machine::Pod => self.pod,
            Machine::Furnace => self.furnace,
            Machine::BlastFurnace => self.blast,
            Machine::Winch => self.winch.0,
            Machine::Lab => self.lab.0,
            Machine::Rig | Machine::Post => self.feeders.icon(station.machine),
            Machine::Loader => self.loader[0],
            Machine::SteelLoader => self.loader[1],
            Machine::Hatch | Machine::Door => self.hatch,
        };
        let name = station.machine.label();
        let esc = Self::head(panel, touch, rect, icon, name);
        if station.machine == Machine::Winch {
            self.winch.1.draw(panel, sight, touch, icon, rect);
            let aboard = game.base.riding == Some(desk.station);
            self.pack(panel, touch, [x + w - 30 - esc, y + 6], aboard);
            return;
        }
        if !pod {
            let pack = [x + w - 30 - esc, y + 6];
            match station.machine {
                Machine::Lab => {
                    self.list = self.lab.1.draw(panel, sight, touch, rect, self.first);
                    if spot.covers {
                        // Between the title and the chip to pack up.
                        let chip = panel.canvas().width(self.pack_text()) + 20;
                        let title = panel.canvas().width(name);
                        let at = [pack[0] - chip, y + 12];
                        Self::money(panel, goods, at, purse, x + 39 + title);
                    }
                }
                Machine::Rig => {
                    let moves = (&*self.store, self.age);
                    self.feeders.rig(panel, sight, touch, rect, moves);
                }
                Machine::Post => self.feeders.post(panel, sight, touch, rect, self.age),
                machine @ (Machine::Loader | Machine::SteelLoader | Machine::Hatch) => {
                    if machine.is_loader() {
                        picker::draw(panel, sight, touch, rect);
                    } else {
                        spout::draw(panel, sight, touch, rect, self.age);
                    }
                    let chip = panel.canvas().width(self.pack_text()) + 18;
                    let fits = sides::fits(game, Held::Machine(machine));
                    sides::passing(panel, goods, touch, [pack[0] - chip, pack[1]], fits);
                }
                _ => {
                    self.furnace(panel, sight, touch, rect);
                    return;
                }
            }
            self.pack(panel, touch, pack, false);
            return;
        }
        self.tabs(panel, goods, touch, [x, y, w]);
        // It has to be somewhere.
        let idle = game.base.rocket.is_none() && game.base.waiting == 0;
        if !idle && self.page == Page::Sell {
            Self::rocket(panel, goods, game, [x + w - 27 - esc, y + 7]);
        } else if spot.covers && self.page != Page::Store {
            Self::money(panel, goods, [x + w - 27 - esc, y + 12], purse, x);
        }
        match self.page {
            Page::Sell => self.sell(panel, sight, carried, touch, rect),
            Page::Store => self.keep(panel, sight, touch, rect),
            Page::Build => self.build(panel, sight, touch, rect),
            Page::Limits => self.limits(panel, sight, touch, rect),
        }
    }

    /// Where a window's top is while it drops into place and the world goes dark.
    fn drop(&self, y: i32) -> i32 {
        y - ((1.0 - self.settled()) * 14.0).round() as i32
    }

    /// The frame of a window with its title bar. Returns how wide the word on its
    /// key is.
    fn head(
        panel: &mut Panel<'_>,
        touch: &mut Touch,
        [x, y, w, h]: [i32; 4],
        icon: SpriteId,
        title: &str,
    ) -> i32 {
        panel.frame(x, y, w, h);
        touch.claims.push([x, y, w, h]);
        let esc = panel.canvas().width("Esc");
        let close = [x + w - 24 - esc, y + 6, esc + 18, 20];
        let near = touch.press(close, Order::Close);
        panel.key(x + w - 19 - esc, y + 10, "Esc", near);
        panel.sprite(icon, x + 10, y + 7);
        panel.text(x + 31, y + 12, title, CREAM);
        panel.groove(x + 8, y + 28, w - 16);
        esc
    }

    /// The overview of the mine.
    fn mine(
        &mut self,
        panel: &mut Panel<'_>,
        goods: &Goods,
        game: &Mine,
        touch: &mut Touch,
        hold: i32,
    ) {
        if self.open != Some(Open::Overview) {
            return;
        }
        let Some(spot) = self.spot(panel.canvas().size(), hold) else {
            return;
        };
        let rect = [spot.x, self.drop(spot.y), spot.w, spot.h];
        let icon = self.feeders.icon(Machine::Rig);
        let esc = Self::head(panel, touch, rect, icon, "Mine overview");
        let alerts = self.alerts.all();
        let end = rect[0] + rect[2] - 30 - esc;
        self.overview
            .draw(panel, goods, (game, alerts), touch, rect, end);
    }

    /// The window of a splitter.
    fn sorter(
        &self,
        panel: &mut Panel<'_>,
        goods: &Goods,
        game: &Mine,
        touch: &mut Touch,
        sorter: Sorter,
        hold: i32,
    ) {
        if self.open != Some(Open::Splitter(sorter.at)) {
            return;
        }
        let Some(spot) = self.spot(panel.canvas().size(), hold) else {
            return;
        };
        let rect = [spot.x, self.drop(spot.y), spot.w, spot.h];
        let esc = Self::head(panel, touch, rect, self.splitter, "Splitter");
        let end = [rect[0] + rect[2] - 30 - esc, rect[1] + 6];
        sides::passing(panel, goods, touch, end, sides::fits(game, Held::Splitter));
        sides::draw(panel, goods, game, touch, rect, (sorter, self.age));
    }

    /// What a window says in its title bar.
    fn status(panel: &mut Panel<'_>, [x, y, w, _]: [i32; 4], text: &str, color: u32) {
        let esc = panel.canvas().width("Esc");
        panel.text_to(x + w - 27 - esc, y + 12, text, color);
    }

    /// The money, ending at `x`, unless it would begin before `least`.
    fn money(panel: &mut Panel<'_>, goods: &Goods, [x, y]: [i32; 2], purse: &Purse, least: i32) {
        let sum = goods.number(purse.shown());
        let from = x - panel.canvas().width(&sum);
        if from - 12 >= least {
            panel.text(from, y, &sum, GOLD);
            panel.sprite(goods.coin, from - 12, y);
        }
    }

    /// The pod's pages, and the key that turns them.
    fn tabs(&self, panel: &mut Panel<'_>, goods: &Goods, touch: &mut Touch, [x, y, w]: [i32; 3]) {
        let key = goods.key(Act::Page);
        let cap = key.as_ref().map_or(0, |key| panel.canvas().width(key) + 16);
        let pages = PAGES.len() as i32;
        let wide = (w - 18 - cap - 4 * (pages - 1)) / pages;
        let mut at = x + 9;
        for (page, name) in PAGES {
            let rect = [at, y + 34, wide, 19];
            let on = page == self.page;
            let near = touch.hand.over(rect);
            if !on {
                touch.press(rect, Order::Turn(page));
            }
            let leads = self.lead.is_some_and(|(to, _)| to == page);
            if leads && !on {
                let beat = libm::sinf(self.age as f32 * 0.1) * 0.5 + 0.5;
                panel.round(
                    [at - 1, y + 33, wide + 2, 20],
                    3,
                    over(GOLD, 0.35 + 0.6 * beat),
                );
                panel.round([at, y + 34, wide, 18], 3, ink(0x2b2023));
            }
            panel.page([at, y + 34, wide], name, on, near);
            if page == Page::Build && !on && self.shelf.new.contains(&true) {
                let middle = at + wide / 2 + panel.canvas().width(name) / 2;
                panel.lamp(middle + 5, y + 40, [0xfff3b0, GOLD]);
            }
            at += wide + 4;
        }
        if let Some(key) = key {
            panel.key(at + 2, y + 37, &key, false);
        }
    }

    /// The sections of a page, down its left side. Returns the one that was clicked on.
    fn rail(
        &self,
        panel: &mut Panel<'_>,
        sight: Sight<'_>,
        touch: &mut Touch,
        [x, y]: [i32; 2],
        racks: &[&[Section]],
        marks: impl Fn(Section) -> Mark,
    ) -> Option<usize> {
        const SIDE: i32 = 22;
        let Sight { goods, game, .. } = sight;
        let shown = self.rack(game);
        let beat = libm::sinf(self.age as f32 * 0.1) * 0.5 + 0.5;
        let mut clicked = None;
        for (i, rack) in racks.iter().enumerate() {
            let at = y + TAB * i as i32;
            let (on, near) = (i == shown, touch.hand.over([x, at, SIDE, SIDE]));
            let mark = rack.iter().map(|&section| marks(section));
            let mark = mark.max().unwrap_or(Mark::Nothing);
            if mark == Mark::Lead && !on {
                let around = [x - 1, at - 1, SIDE + 2, SIDE + 1];
                panel.round(around, 3, over(GOLD, 0.35 + 0.6 * beat));
                panel.round([x, at, SIDE, SIDE - 1], 3, ink(0x2b2023));
            }
            panel.rack([x, at], goods.section(game, rack[0]), on, near);
            match mark {
                Mark::New if !on => panel.lamp(x + SIDE - 6, at + 1, [0xfff3b0, GOLD]),
                Mark::Sells => panel.sprite(goods.coin, x + SIDE - 9, at + SIDE - 10),
                _ => {}
            }
            if near {
                let name = match **rack {
                    [section] => section.label(),
                    _ => "Materials",
                };
                touch.hint = Some((name.to_owned(), false));
                if touch.hand.clicked && !on {
                    clicked = Some(i);
                }
            }
        }
        clicked
    }

    /// A button for `order` at the bottom. Returns whether the mouse is over it.
    pub fn button(
        panel: &mut Panel<'_>,
        touch: &mut Touch,
        [x, y, w, h]: [i32; 4],
        half: Half,
        (text, key, extras): (&str, Option<String>, Vec<Extra>),
        order: Option<Order>,
    ) -> bool {
        let wide = match half {
            Half::Both | Half::Whole => w - 18,
            Half::Left | Half::Right => (w - 28) / 2,
        };
        let right = matches!(half, Half::Right | Half::Whole);
        let at = [
            if right { x + w - 9 - wide } else { x + 9 },
            y + h - 32,
            wide,
        ];
        let near = order.is_some_and(|order| touch.press([at[0], at[1], wide, 23], order));
        let press = match (order, right) {
            (None, _) => Press::Off,
            (Some(_), false) => Press::Main,
            (Some(_), true) => Press::Other,
        };
        panel.press(at, text, key.as_deref(), &extras, press, near);
        near
    }

    /// The button that fills a machine up. It shows what goes in, or says
    /// `otherwise` if there is nothing.
    pub fn fill(
        panel: &mut Panel<'_>,
        sight: Sight<'_>,
        touch: &mut Touch,
        rect: [i32; 4],
        half: Half,
        otherwise: &str,
    ) {
        let Sight {
            goods, game, desk, ..
        } = sight;
        let loads = game.filling(desk.station);
        let extras = loads.iter().map(|load| Extra {
            icon: goods.icon(load.item),
            side: 16,
            text: short(load.count()),
        });
        let (text, order) = if loads.is_empty() {
            (otherwise, None)
        } else {
            ("Put in", Some(Order::PutAll))
        };
        let text = (text, goods.key(Act::Use), extras.collect());
        Self::button(panel, touch, rect, half, text, order);
    }

    /// Rows that can be clicked.
    fn rows(
        panel: &mut Panel<'_>,
        touch: &mut Touch,
        [x, y, w, tall]: [i32; 4],
        rows: Vec<(Row, Option<Offer>)>,
    ) {
        let (mut rows, offers): (Vec<Row>, Vec<_>) = rows.into_iter().unzip();
        let at = places(&rows, x, y, tall);
        for ((row, offer), [_, top]) in rows.iter_mut().zip(offers).zip(at) {
            if let Some(offer) = offer
                && row.open > 0.95
            {
                row.picked = touch.take_up([x, top - 1, w, tall], offer);
            }
        }
        panel.rows(x, y, w, &rows, tall);
    }

    /// Everything that sells, how much of it stays and what the rest is worth.
    fn sell(
        &mut self,
        panel: &mut Panel<'_>,
        sight: Sight<'_>,
        carried: &[Line],
        touch: &mut Touch,
        rect: [i32; 4],
    ) {
        let [x, y, w, h] = rect;
        let Sight { goods, game, .. } = sight;
        let marks = |section| {
            let some = |&item: &ItemId| game.surplus(item) > 0;
            if game.kept(section).iter().any(some) {
                Mark::Sells
            } else {
                Mark::Nothing
            }
        };
        let to = self.rail(panel, sight, touch, [x + 9, y + TOP], SELLS, marks);
        let sections = SELLS[self.racks[0]].iter();
        self.racks[0] = to.unwrap_or(self.racks[0]);
        let items: Vec<(ItemId, Line)> = sections
            .flat_map(|&section| game.kept(section))
            .filter(|&item| game.worth(item) > 0)
            .filter_map(|item| {
                let at = item.0 as usize;
                let line = carried.get(at)?.with(*self.store.get(at)?);
                Some((item, line.stays()))
            })
            .collect();
        // Beside the sections.
        let [x, w] = [x + RAIL, w - RAIL];
        let (left, top, tall) = (x + 9, y + TOP + 13, h - TOP - FOOT - 13);
        let (high, most) = spacing(tall, items.len());
        let shown = part(items.len(), most, self.first);
        let hidden = items.len().saturating_sub(most);
        let wide = w - 18 - if hidden > 0 { 7 } else { 0 };
        self.list = Some(([left, top, w - 18, tall], hidden));
        let end = left + wide;
        // How far the columns are from the right.
        let (have, keep, each) = if wide > 306 {
            (164, 88, Some(56))
        } else {
            (124, 50, None)
        };
        let columns = [("Have", Some(have)), ("Each", each), ("Total", Some(6))];
        for (text, inset) in columns {
            let Some(inset) = inset else { continue };
            panel.text_to(end - inset, y + TOP - 1, text, DIM);
        }
        panel.text_mid(end - keep - STEPPER / 2, y + TOP - 1, "Keep", DIM);
        panel.well(left, top, w - 18, tall, 0x100d16);
        if hidden > 0 {
            let bar = [left + wide + 3, top, tall];
            panel.scrollbar(bar, shown.start, most, items.len());
        }
        let mut ids = Vec::new();
        let mut rows = Vec::new();
        for &(id, line) in &items[shown] {
            let Some(mut row) = goods.row(game, id, &line, true) else {
                continue;
            };
            let (worth, sells) = (game.worth(id), game.surplus(id));
            let total = match worth.saturating_mul(sells) {
                0 => "-".to_owned(),
                total => format!("${}", short(total)),
            };
            row.inset = have;
            row.count = short(line.shown);
            let room = wide - 25 - 8 - have - panel.canvas().width(&row.count);
            row.name = row.name.map(|name| fitting(panel.canvas(), name, room));
            row.dim = sells == 0;
            let one = each.map(|inset| (format!("${worth}"), inset));
            row.prices = one.into_iter().chain([(total, 6)]).collect();
            ids.push(id);
            rows.push(row);
        }
        let from = end - keep - STEPPER;
        let mut keeps = Vec::new();
        let at = places(&rows, left, top, high);
        for ((&id, row), [_, line]) in ids.iter().zip(&mut rows).zip(at) {
            if row.open <= 0.95 {
                continue;
            }
            keeps.push((id, line + (high - 16) / 2));
            if !touch.hand.over([from, line, STEPPER, high]) {
                row.picked = touch.take_up([left, line - 1, wide, high], sale(game, goods, id));
            }
        }
        if rows.is_empty() {
            let middle = (x + w / 2, top + tall / 2);
            panel.text_mid(middle.0, middle.1 - 12, "Nothing here to sell yet", CREAM);
            let text = "Dig something up and bring it here";
            panel.text_mid(middle.0, middle.1 + 4, text, DIM);
        } else {
            panel.rows(left, top, wide, &rows, high);
        }
        for (id, line) in keeps {
            Self::stepper(panel, sight, touch, id, [from, line]);
        }
        for (half, text, act, price, order) in [
            (
                Half::Left,
                "Sell hold",
                Act::Use,
                game.hold_price(),
                Order::SellHold(None),
            ),
            (
                Half::Right,
                "Sell both",
                Act::Other,
                game.price(),
                Order::SellAll,
            ),
        ] {
            let money = (price > 0).then(|| Extra {
                icon: goods.coin,
                side: 9,
                text: goods.number(price),
            });
            let text = (text, goods.key(act), money.into_iter().collect());
            Self::button(panel, touch, rect, half, text, (price > 0).then_some(order));
        }
    }

    /// How many of an item stay when the rest is sold, to raise and to lower.
    fn stepper(
        panel: &mut Panel<'_>,
        sight: Sight<'_>,
        touch: &mut Touch,
        item: ItemId,
        [x, y]: [i32; 2],
    ) {
        let Sight { goods, game, .. } = sight;
        let keep = game.base.keeps.get(&item).copied();
        let text = keep.map_or("All".to_owned(), short);
        let color = if keep.is_some() { CREAM } else { DIM };
        let (less, more) = nearest(keep, game.supply(item));
        let name = many(label(game, item));
        let offers = [less, more].map(|to| {
            let to = to?;
            let text = match to {
                Some(0) => format!("Sell all the {name}"),
                Some(to) => format!("Keep {} {name} and sell the rest", goods.number(to)),
                None => format!("Storage keeps all its {name}"),
            };
            Some((Order::Keep(item, limited(to)), text))
        });
        Self::dial(panel, touch, [x, y, STEPPER], (&text, color), offers);
    }

    /// A number with a button on each side of it.
    fn dial(
        panel: &mut Panel<'_>,
        touch: &mut Touch,
        [x, y, w]: [i32; 3],
        (text, color): (&str, u32),
        offers: [Option<(Order, String)>; 2],
    ) {
        panel.text_mid(x + w / 2, y + 2, text, color);
        let places = [(x, "-"), (x + w - 13, "+")];
        for ((at, sign), offer) in places.into_iter().zip(offers) {
            let place = [at, y, 13, 13];
            let some = offer.is_some();
            if let Some(offer) = offer {
                touch.take_up(place, Ok(offer));
            }
            let near = touch.hand.over(place);
            panel.tick(at, y, sign, some, near);
        }
    }

    /// How much there should be of everything that machines use or make. Hatches go
    /// by it.
    fn limits(
        &mut self,
        panel: &mut Panel<'_>,
        sight: Sight<'_>,
        touch: &mut Touch,
        rect: [i32; 4],
    ) {
        let [x, y, w, h] = rect;
        let Sight { goods, game, .. } = sight;
        let marks = |_| Mark::Nothing;
        let to = self.rail(panel, sight, touch, [x + 9, y + TOP], SELLS, marks);
        let sections = SELLS[self.racks[0]];
        self.racks[0] = to.unwrap_or(self.racks[0]);
        let mut items: Vec<ItemId> = sections.iter().flat_map(|&s| game.kept(s)).collect();
        if sections.contains(&Section::Made) {
            // Most bricks are only made by hand, at the pod.
            let bricks = game.kept(Section::Blocks).into_iter();
            items.extend(bricks.filter(|&item| game.is_made(item)));
        }
        let [x, w] = [x + RAIL, w - RAIL];
        let (left, top) = (x + 9, y + TOP + 13);
        let tall = h - TOP - FOOT - 13;
        let (high, most) = spacing(tall, items.len());
        let shown = part(items.len(), most, self.first);
        let hidden = items.len().saturating_sub(most);
        let wide = w - 18 - if hidden > 0 { 7 } else { 0 };
        self.list = Some(([left, top, w - 18, tall], hidden));
        // How far the columns are from the right.
        let end = left + wide;
        let made = items.iter().any(|&item| game.is_made(item));
        let stop = 6;
        let keep = if made { stop + DIAL + 6 } else { stop };
        let have = keep + DIAL + 8;
        let head = y + TOP - 1;
        panel.text_to(end - have, head, "Have", DIM);
        for (from, text, hint) in [
            (keep, "Keep", "Hatches leave this many in storage"),
            (
                stop,
                "Stop at",
                "Hatches make no more once there are this many",
            ),
        ] {
            if made || text == "Keep" {
                let from = end - from - DIAL;
                panel.text_mid(from + DIAL / 2, head, text, DIM);
                if touch.hand.over([from, head - 2, DIAL, 14]) {
                    touch.hint = Some((hint.to_owned(), false));
                }
            }
        }
        panel.well(left, top, w - 18, tall, 0x100d16);
        if hidden > 0 {
            panel.scrollbar([end + 3, top, tall], shown.start, most, items.len());
        }
        let mut rows = Vec::new();
        for &item in &items[shown] {
            let line = self.store.get(item.0 as usize);
            let row = line.and_then(|line| goods.row(game, item, &line.stays(), true));
            let Some((mut row, line)) = row.zip(line) else {
                continue;
            };
            row.inset = have;
            row.count = short(line.shown);
            let room = wide - 25 - 8 - have - panel.canvas().width(&row.count);
            row.name = row.name.map(|name| fitting(panel.canvas(), name, room));
            row.dim = line.shown == 0;
            rows.push((item, row));
        }
        let (ids, rows): (Vec<ItemId>, Vec<Row>) = rows.into_iter().unzip();
        let at = places(&rows, left, top, high);
        if rows.is_empty() {
            let middle = (x + w / 2, top + tall / 2 - 4);
            panel.text_mid(middle.0, middle.1, "Nothing here yet", DIM);
        } else {
            panel.rows(left, top, wide, &rows, high);
        }
        for ((&item, row), [_, line]) in ids.iter().zip(&rows).zip(at) {
            if row.open <= 0.95 {
                continue;
            }
            let y = line + (high - 16) / 2;
            Self::least(panel, sight, touch, item, [end - keep - DIAL, y]);
            if game.is_made(item) {
                Self::enough(panel, sight, touch, item, [end - stop - DIAL, y]);
            }
        }
        let rect = [rect[0], y, rect[2], h];
        let done = ("Done", goods.key(Act::Use), Vec::new());
        Self::button(panel, touch, rect, Half::Both, done, Some(Order::Close));
    }

    /// How many of an item stay in storage, whatever there is to make of them.
    fn least(
        panel: &mut Panel<'_>,
        sight: Sight<'_>,
        touch: &mut Touch,
        item: ItemId,
        [x, y]: [i32; 2],
    ) {
        let Sight { goods, game, .. } = sight;
        let keep = game.base.keeps.get(&item).copied();
        let name = many(label(game, item));
        let sells = game.worth(item) > 0;
        let offers = climb(keep).map(|to| {
            let to = to?;
            let text = match to.map(|to| goods.number(to)) {
                Some(to) if sells => format!("Keep {to} {name} and sell the rest"),
                Some(to) => format!("Keep {to} {name}"),
                None if sells => format!("Use all the {name}, but sell none"),
                None => format!("Use all the {name}"),
            };
            Some((Order::Keep(item, limited(to)), text))
        });
        let text = keep.map_or("-".to_owned(), short);
        let color = if keep.is_some() { CREAM } else { DIM };
        Self::dial(panel, touch, [x, y, DIAL], (&text, color), offers);
    }

    /// How many of an item are enough. It shines once there are.
    fn enough(
        panel: &mut Panel<'_>,
        sight: Sight<'_>,
        touch: &mut Touch,
        item: ItemId,
        [x, y]: [i32; 2],
    ) {
        let Sight { goods, game, .. } = sight;
        let stop = game.base.stops.get(&item).copied();
        let name = many(label(game, item));
        let offers = climb(stop).map(|to| {
            let to = to?;
            let text = match to {
                Some(to) => format!("Make no more {name} once there are {}", goods.number(to)),
                None => format!("Always make more {name}"),
            };
            Some((Order::Stop(item, limited(to)), text))
        });
        let text = stop.map_or("-".to_owned(), short);
        let color = match stop {
            Some(stop) if game.stored(item) >= stop => GOLD,
            Some(_) => CREAM,
            None => DIM,
        };
        Self::dial(panel, touch, [x, y, DIAL], (&text, color), offers);
    }

    /// The goods that are on their way to the ship, before `x` in the title.
    fn rocket(panel: &mut Panel<'_>, goods: &Goods, game: &Mine, [x, y]: [i32; 2]) {
        let rocket = game.base.rocket;
        let (money, age) = rocket.map_or((0, 0), |rocket| (rocket.money, rocket.age));
        let sum = goods.number(money.saturating_add(game.base.waiting));
        let from = x - panel.canvas().width(&sum) - 12;
        panel.text(from + 12, y, &sum, GOLD);
        panel.sprite(goods.coin, from, y);
        let text = "On its way";
        let start = from - 6 - panel.canvas().width(text);
        panel.text(start, y, text, CREAM);
        let gone = age as f32 / FLIGHT as f32;
        panel.countdown(start, y + 13, x - start, gone.min(1.0));
    }

    /// What the pod keeps.
    fn keep(&mut self, panel: &mut Panel<'_>, sight: Sight<'_>, touch: &mut Touch, rect: [i32; 4]) {
        let [x, y, w, h] = rect;
        let Sight {
            goods,
            game,
            station,
            ..
        } = sight;
        let shown: u64 = (game.items.iter().zip(&self.store))
            .map(|((_, item), line)| item.weight * line.shown)
            .sum();
        let text = format!("{} kg", goods.number(shown));
        Self::status(panel, rect, &text, DIM);

        let marks = |_| Mark::Nothing;
        let to = self.rail(panel, sight, touch, [x + 9, y + TOP], STORES, marks);
        let sections = STORES[self.racks[1]].iter();
        self.racks[1] = to.unwrap_or(self.racks[1]);
        let mut lists: Vec<Vec<ItemId>> = sections.map(|&section| game.kept(section)).collect();
        let [left, inner] = [x + 9 + RAIL, w - 18 - RAIL];
        let (top, tall) = (y + TOP, h - TOP - FOOT);
        let (_, full) = spacing(tall, usize::MAX);
        let pair = inner >= PAIR;
        if !pair {
            lists = vec![lists.concat()];
        } else if let [list] = &mut *lists {
            // The second column goes on where the first one ends.
            let rows = list.len().div_ceil(2).max(full);
            let rest = list.split_off(rows.min(list.len()));
            lists.push(rest);
        }
        let longest = lists.iter().map(Vec::len).max().unwrap_or(0);
        let (each, most) = spacing(tall, longest);
        let hidden = longest.saturating_sub(most);
        self.list = Some(([left, top, inner, tall], hidden));
        let window = part(longest, most, self.first);
        let bar = if hidden > 0 { 7 } else { 0 };
        let wide = if pair {
            (inner - 8 - bar) / 2
        } else {
            inner - bar
        };
        if hidden > 0 {
            let at = [x + w - 13, top, tall];
            panel.scrollbar(at, window.start, most, longest);
        }
        let none = lists.iter().all(Vec::is_empty);
        for (at, list) in (0..).zip(lists) {
            let left = left + at * (wide + 8);
            panel.well(left, top, wide, tall, 0x100d16);
            let mut rows: Vec<(Row, Option<Offer>)> = Vec::new();
            for id in list.into_iter().skip(window.start).take(most) {
                let Some(line) = self.store.get(id.0 as usize) else {
                    continue;
                };
                let some = station.store.count(id) > 0;
                let offer = some.then(|| take(game, goods, station, id));
                let mut row = goods.row(game, id, &line.stays(), true);
                if let Some(row) = &mut row {
                    row.dim = line.shown == 0;
                }
                rows.extend(row.map(|row| (row, offer)));
            }
            if !rows.is_empty() {
                Self::rows(panel, touch, [left, top, wide, each], rows);
            }
        }
        if none {
            let middle = (left + inner / 2, top + tall / 2 - 4);
            panel.text_mid(middle.0, middle.1, "Nothing in here yet", DIM);
        }
        let order = (!game.hold.is_empty()).then_some(Order::PutAll);
        let all = |what: fn(&Item) -> bool| {
            let mut stacks = game.hold.stacks();
            stacks.all(|stack| (game.items.get(stack.item)).is_some_and(|item| what(&item.kind)))
        };
        let text = match game.hold.is_empty() {
            false if all(|item| item.group.is_none()) => "Store the parts",
            false if all(Item::is_for_building) => "Store the rest",
            _ => "Store resources",
        };
        let text = (text, goods.key(Act::Use), Vec::new());
        Self::button(panel, touch, rect, Half::Left, text, order);
        let goes = |item| station.store.count(item) > 0 && game.room(item) > 0;
        let order = parts(&game.items).any(goes).then_some(Order::TakeAll);
        let text = ("Take the parts", goods.key(Act::Other), Vec::new());
        Self::button(panel, touch, rect, Half::Right, text, order);
    }

    /// What the workshop builds.
    fn build(
        &mut self,
        panel: &mut Panel<'_>,
        sight: Sight<'_>,
        touch: &mut Touch,
        rect: [i32; 4],
    ) {
        let [x, y, w, h] = rect;
        let Sight {
            goods, game, desk, ..
        } = sight;
        let wanted = match self.lead {
            Some((Page::Build, plan)) => plan,
            _ => None,
        };
        let marks = |section| {
            let is = |plan: usize| game.plans[plan].section == section;
            if wanted.is_some_and(is) {
                Mark::Lead
            } else if (0..game.plans.len()).any(|plan| self.shelf.new[plan] && is(plan)) {
                Mark::New
            } else {
                Mark::Nothing
            }
        };
        if let Some(to) = self.rail(panel, sight, touch, [x + 9, y + TOP], BUILDS, marks) {
            let plans = self.shelf.of(game, BUILDS[to][0]);
            let last = self.picks.iter().find(|&plan| plans.contains(plan));
            // One that can be picked already, if there is any.
            let known = plans.iter().find(|&&plan| secret(game, plan).is_none());
            if let Some(&plan) = last.or(known).or(plans.first()) {
                touch.order = Some(Order::Pick(plan));
            }
        }
        let plans = self.shelf.of(game, BUILDS[self.rack(game)][0]);
        let [left, inner] = [x + 9 + RAIL, w - 18 - RAIL];
        let (top, tall) = (y + TOP, h - TOP - FOOT - ABOUT);
        let most = (tall / ROW).max(1) as usize;
        let hidden = plans.len().saturating_sub(most);
        self.list = Some(([left, top, inner, tall], hidden));
        let shown = part(plans.len(), most, self.first);
        let wide = inner - if hidden > 0 { 7 } else { 0 };
        if hidden > 0 {
            let at = [x + w - 13, top, ROW * most as i32 - 2];
            panel.scrollbar(at, shown.start, most, plans.len());
        }
        let mut about = desk.plan;
        for (i, &plan) in (0..).zip(&plans[shown]) {
            let rect = [left, top + i * ROW, wide, ROW - 2];
            if touch.hand.over(rect) {
                about = plan;
            }
            self.plan(panel, sight, touch, rect, plan, wanted == Some(plan));
        }
        // What that one is for, and how many there are in storage.
        let line = y + h - FOOT - 13;
        let stored = match game.plans.get(about).map(|plan| plan.makes) {
            Some(Product::Item(item)) => sight.station.store.count(item),
            _ => 0,
        };
        let mut end = x + w - 10;
        if stored > 0 {
            let text = format!("{} in storage", goods.number(stored));
            panel.text_to(end, line, &text, DIM);
            end -= panel.canvas().width(&text) + 6;
        }
        let text = use_of(game, about);
        // It may take the room beside the sections, too.
        let from = left.min(end - panel.canvas().width(&text)).max(x + 9);
        panel.text(from, line, &text, 0xc9bba8);
        let Some(plan) = game.plans.get(desk.plan) else {
            return;
        };
        let order = (game.can_build(desk.plan)).then_some(Order::Build(desk.plan));
        let text = ("Build it", goods.key(Act::Use), Vec::new());
        let near = Self::button(panel, touch, rect, Half::Left, text, order);
        let more = game.goes_on(desk.plan);
        if near && more && touch.hand.again {
            touch.order = Some(Order::More(desk.plan));
        }
        let (text, color) = if game.built(desk.plan) {
            ("You have it already".to_owned(), DIM)
        } else if let Some(topic) = secret(game, desk.plan) {
            (format!("Study {topic} first"), GOLD)
        } else if let Some(short) = lacks(game, goods, desk.plan).first() {
            (format!("Needs {short}"), RED)
        } else if order.is_none() {
            ("The hold is full".to_owned(), RED)
        } else {
            match plan.makes {
                Product::Item(item) if game.hold.count(item) > 0 => {
                    let have = goods.number(game.hold.count(item));
                    (format!("You carry {have}"), DIM)
                }
                Product::Item(_) if more => ("Hold it down for more".to_owned(), DIM),
                Product::Item(_) => ("It goes in the hold".to_owned(), DIM),
                Product::Tool(_) => ("It goes on the hotbar".to_owned(), DIM),
                Product::Head(tool, _) => {
                    let name = KIT[tool].0.to_lowercase();
                    (format!("Your {name} gets it"), DIM)
                }
            }
        };
        let half = (w - 28) / 2;
        panel.text_mid(x + w - 9 - half / 2, y + h - 26, &text, color);
    }

    /// One plan and its costs. It shines if the first steps lead to it.
    fn plan(
        &self,
        panel: &mut Panel<'_>,
        sight: Sight<'_>,
        touch: &mut Touch,
        [x, y, w, h]: [i32; 4],
        index: usize,
        wanted: bool,
    ) {
        let Sight { goods, game, .. } = sight;
        let picked = sight.desk.plan == index;
        let plan = &game.plans[index];
        let built = game.built(index);
        let locked = secret(game, index).is_some();
        let ready = game.can_build(index);
        // What can be built right now is lit, and the rest is in the dark.
        let back = match (ready, locked) {
            (true, _) => 0x3a2a22,
            (false, true) => 0x121017,
            (false, false) => 0x191520,
        };
        panel.well(x, y, w, h, back);
        let near = touch.hand.over([x, y, w, h]);
        if !picked {
            touch.press([x, y, w, h], Order::Pick(index));
        }
        if picked {
            panel.picked(x, y, w, h);
        } else if near {
            panel.veil(x, y, w, h, WHITE, 0.05);
        }
        let beat = libm::sinf(self.age as f32 * 0.1) * 0.5 + 0.5;
        if wanted && !picked {
            panel.veil(x, y, w, h, GOLD, 0.1 + 0.2 * beat);
        }
        panel.inset(x, y, w, h);
        let (icon, name) = goods.product(game, plan.makes);
        let light = match (built, locked) {
            (_, true) => 0.0,
            (true, _) => 0.4,
            _ => 1.0,
        };
        panel.lit_sprite(icon, x + 5, y, light);
        let first = match (built || locked, ready) {
            (true, _) => DIM,
            (false, true) => CREAM,
            (false, false) => 0xd8cfd4,
        };
        let line = y + 4;
        panel.text(x + 25, line, &name, first);
        let mut after = x + 25 + panel.canvas().width(&name) + 5;
        if plan.count > 1 {
            let text = format!("×{}", plan.count);
            panel.text(after, line, &text, if locked { 0x7d7486 } else { GOLD });
            after += panel.canvas().width(&text) + 5;
        }
        if self.shelf.new[index] {
            panel.badge(after, line, "New", 0.4 * beat);
        }
        let mut at = x + w - 8;
        if built {
            panel.text_to(at, line, "Built", DIM);
            return;
        }
        if locked {
            panel.lock(at - 10, y + 3, [0x8d8496, 0x5f5a6c, 0x3d3948]);
            return;
        }
        let color = |fine| if fine { GOLD } else { RED };
        // Without `how`, what there is doesn't show.
        let parts = |how: Option<fn(u64) -> String>| {
            let takes = plan.takes.iter().rev();
            let part = |&(item, count): &(ItemId, u64)| {
                let have = game.supply(item);
                let need = goods.number(count);
                let text = match how {
                    Some(how) => format!("{}/{need}", how(have)),
                    None => need,
                };
                (item, count, have, text)
            };
            takes.map(part).collect::<Vec<_>>()
        };
        let mut takes = parts(Some(short));
        let coins = match plan.coins {
            0 => 0,
            coins => panel.canvas().width(&goods.number(coins)) + 12,
        };
        for how in [Some(tight as fn(u64) -> String), None] {
            let wide = |(.., text): &(ItemId, u64, u64, String)| panel.canvas().width(text) + 25;
            if at - coins - takes.iter().map(wide).sum::<i32>() < after {
                takes = parts(how);
            }
        }
        for (item, count, have, text) in takes {
            let wide = panel.canvas().width(&text) + 18;
            panel.text_to(at, line, &text, color(have >= count));
            panel.sprite(goods.icon(item), at - wide, y);
            if touch.hand.over([at - wide, y, wide, h]) {
                let text = format!("{}: you have {}", label(game, item), goods.number(have));
                touch.hint = Some((text, have < count));
            }
            at -= wide + 7;
        }
        if plan.coins > 0 {
            let text = goods.number(plan.coins);
            let wide = panel.canvas().width(&text) + 12;
            panel.text_to(at, line, &text, color(game.money >= plan.coins));
            panel.sprite(goods.coin, at - wide, line);
        }
    }

    /// The furnace.
    fn furnace(
        &mut self,
        panel: &mut Panel<'_>,
        sight: Sight<'_>,
        touch: &mut Touch,
        rect: [i32; 4],
    ) {
        let [x, y, w, _] = rect;
        let Sight {
            goods,
            game,
            station,
            desk,
        } = sight;
        let slots = station.store.slots();
        let state = State::of(station, game);
        let (text, color) = state.text();
        let blast = station.machine == Machine::BlastFurnace;
        let only = slots[IN].filter.as_ref().and(slots[IN].only(&game.items));
        let text = match (state, only) {
            (State::NeedsOre, _) if blast => "Needs iron bars".to_owned(),
            (State::NeedsOre, Some(ore)) => format!("Needs {}", label(game, ore).to_lowercase()),
            _ => text.to_owned(),
        };
        Self::status(panel, rect, &text, color);
        let recipe = station.recipe(&game.recipes);
        let coal = game.items.find("coal");
        let loads = game.filling(desk.station);
        let inside = |slot: usize| slots[slot].stack.map(|stack| (stack.item, stack.count));
        // What filling it up would add.
        let adds = |slot: usize| {
            let mut loads = loads.iter();
            loads.find(|load| slots[slot].takes(&game.items, load.item))
        };
        let next = slots[IN].only(&game.items);
        let next = next.or(adds(IN).map(|load| load.item));
        let made = inside(OUT).map(|(item, _)| item);
        let mut own = own(game, station.machine);
        let coming = next.and_then(|ore| own.find(|recipe| recipe.takes.0 == ore));
        let makes = made.or(recipe.or(coming).map(|recipe| recipe.makes.0));
        // A blast furnace has its fire further down.
        let second = if blast { CARBON } else { FUEL };
        for (slot, left, ghost, plain) in [
            (IN, 12, next, "Ore"),
            (second, 116, coal, "Coal"),
            (OUT, w - 90, makes, "Bars"),
        ] {
            let (left, top) = (x + left, y + 38);
            let place = [left, top, 34, 34];
            let what = inside(slot);
            let item = what.map(|(item, _)| item).or(ghost);
            let count = what.map_or(0, |(_, count)| count);
            panel.well(left, top, 34, 34, 0x15111c);
            if let Some((item, _)) = what
                && let Some(item) = game.items.get(item)
            {
                panel.ground(place, goods.ground(&item.kind), left, 0.62);
            }
            let offer = match (slot, what) {
                (_, Some((item, _))) => Some(take(game, goods, station, item)),
                (OUT, None) => None,
                _ => ghost.map(|item| put(game, goods, desk.station, item)),
            };
            if offer.is_some_and(|offer| touch.take_up(place, offer)) {
                panel.veil(left, top, 34, 34, WHITE, 0.2);
            }
            panel.inset(left, top, 34, 34);
            if let Some(item) = item {
                let light = if count > 0 { 1.0 } else { 0.3 };
                panel.lit_sprite(goods.icon(item), left + 9, top + 9, light);
            }
            if slots[slot].filter.is_some() {
                panel.lock(left + 23, top + 21, LOCK);
            }
            let name = match item {
                _ if slot == CARBON => "Carbon".to_owned(),
                Some(_) if blast && slot == IN => "Bars".to_owned(),
                Some(item) => stock::short(label(game, item)),
                None => plain.to_owned(),
            };
            let color = if count > 0 { CREAM } else { DIM };
            panel.text(left + 40, top + 5, &name, color);
            let color = if count > 0 { GOLD } else { 0x7d7486 };
            let number = goods.number(count);
            panel.text(left + 40, top + 20, &number, color);
            if let Some(load) = adds(slot).filter(|_| slot != OUT && slot != CARBON) {
                let after = left + 44 + panel.canvas().width(&number);
                panel.text(after, top + 20, &format!("+{}", load.count()), MORE);
            }
        }
        // What is left of the coal that burns now.
        let share = station.heat as f32 / station.machine.burn() as f32;
        if !blast {
            let fire = (26.0 * share).ceil() as i32;
            panel.rect(x + 116 + 28, y + 41, 4, 28, 0x0d0a12);
            panel.rect(x + 116 + 29, y + 42 + 26 - fire, 2, fire, FIRE);
        }
        // The batch that it is on.
        let left = if blast { 212 } else { 204 };
        let (left, top, wide) = (x + left, y + 50, w - 90 - left - 12);
        panel.well(left, top, wide, 9, 0x0d0a12);
        if let Some(recipe) = recipe {
            let done = recipe.until(station.melted(recipe)) + u64::from(station.done);
            let done = done as f32 / recipe.ticks.max(1) as f32;
            let full = (wide as f32 * done.min(1.0)).round() as i32;
            panel.rect(left, top, full, 9, FIRE);
            panel.veil(left, top, full, 2, WHITE, 0.43);
            panel.rect(left, top + 7, full, 2, 0xc4501f);
        }
        if blast {
            let more = adds(FUEL).map_or(0, |load| load.count());
            Self::fire(panel, sight, touch, [x + 12, y + 80], (share, more));
        } else {
            Self::locks(panel, sight, touch, [x + 12, y + 80]);
        }
        panel.groove(x + 8, y + 108, w - 16);

        let [first, second] = words(game, station, state, next);
        panel.text(x + 12, y + 119, &first, DIM);
        panel.text(x + 12, y + 135, &second, DIM);
        if let Some(item) = makes {
            let sum = goods.number(game.worth(item));
            let number = panel.canvas().width(&sum);
            panel.text_to(x + w - 12, y + 135, &sum, GOLD);
            panel.sprite(goods.coin, x + w - 24 - number, y + 135);
            panel.text_to(x + w - 29 - number, y + 135, "Sells for", DIM);
        }
        self.pack(panel, touch, [x + w - 10, y + 112], false);
        Self::melt(panel, sight, touch, [x + 12, y + 148]);

        Self::fill(panel, sight, touch, rect, Half::Left, "Nothing to put in");
        let text = makes.map_or("bars".to_owned(), |item| {
            many(&stock::short(label(game, item)))
        });
        let text = format!("Take the {}", text.rsplit(' ').next().unwrap_or(&text));
        let room = |item| game.room(item) > 0;
        let order = made.is_some_and(room).then_some(Order::TakeAll);
        let text = (&*text, goods.key(Act::Other), Vec::new());
        Self::button(panel, touch, rect, Half::Right, text, order);
    }

    /// The coal for the fire of a blast furnace: how much of a piece is left of what
    /// burns, and how many more pieces would go in.
    fn fire(
        panel: &mut Panel<'_>,
        sight: Sight<'_>,
        touch: &mut Touch,
        [x, y]: [i32; 2],
        (share, more): (f32, u64),
    ) {
        const SIDE: i32 = 22;
        let Sight {
            goods,
            game,
            station,
            desk,
        } = sight;
        let Some(coal) = game.items.find("coal") else {
            return;
        };
        let count = station.store.get(FUEL).map_or(0, |stack| stack.count);
        panel.text(x, y + 7, "Fire", DIM);
        let left = x + panel.canvas().width("Fire") + 8;
        let place = [left, y, SIDE, SIDE];
        panel.well(left, y, SIDE, SIDE, 0x15111c);
        let offer = if count > 0 {
            take(game, goods, station, coal)
        } else {
            put(game, goods, desk.station, coal)
        };
        if touch.take_up(place, offer) {
            panel.veil(left, y, SIDE, SIDE, WHITE, 0.2);
        }
        panel.inset(left, y, SIDE, SIDE);
        let light = if count > 0 { 1.0 } else { 0.3 };
        panel.lit_sprite(goods.icon(coal), left + 3, y + 3, light);
        let fire = (18.0 * share).ceil() as i32;
        panel.rect(left + SIDE + 3, y + 1, 4, 20, 0x0d0a12);
        panel.rect(left + SIDE + 4, y + 2 + 18 - fire, 2, fire, FIRE);
        let (at, number) = (left + SIDE + 13, goods.number(count));
        panel.text(at, y + 7, &number, if count > 0 { GOLD } else { 0x7d7486 });
        let mut at = at + panel.canvas().width(&number) + 4;
        if more > 0 {
            let more = format!("+{more}");
            panel.text(at, y + 7, &more, MORE);
            at += panel.canvas().width(&more) + 4;
        }
        panel.text(at + 8, y + 7, "It shares coal with the steel", DIM);
    }

    /// What a furnace has melted of each ore that doesn't make a batch yet.
    fn melt(panel: &mut Panel<'_>, sight: Sight<'_>, touch: &mut Touch, [x, y]: [i32; 2]) {
        let Sight {
            goods,
            game,
            station,
            ..
        } = sight;
        let some = |recipe: &&Recipe| station.melted(recipe) > 0;
        let mut left = x;
        for recipe in own(game, station.machine).filter(some) {
            if left == x {
                panel.text(x, y + 4, "Melted", DIM);
                left += panel.canvas().width("Melted") + 6;
            }
            let (ore, need) = recipe.takes;
            let melted = station.melted(recipe);
            let text = format!("{melted} of {need}");
            let wide = 18 + panel.canvas().width(&text);
            panel.lit_sprite(goods.icon(ore), left, y, 1.0);
            panel.text(left + 18, y + 4, &text, GOLD);
            if touch.hand.over([left, y, wide, 16]) {
                let more = need - melted;
                let ore = stock::short(label(game, ore)).to_lowercase();
                let made = many(&stock::short(label(game, recipe.makes.0)).to_lowercase());
                let made = made.rsplit(' ').next().unwrap_or(&made);
                let hint = format!("{more} more {ore} for the next {made}");
                touch.hint = Some((hint, false));
            }
            left += wide + 8;
        }
    }

    /// Everything a furnace takes, to lock it to one of them and free it again.
    fn locks(panel: &mut Panel<'_>, sight: Sight<'_>, touch: &mut Touch, [x, y]: [i32; 2]) {
        const SIDE: i32 = 22;
        let Sight {
            goods,
            game,
            station,
            ..
        } = sight;
        let slot = &station.store.slots()[IN];
        let filter = slot.filter.as_ref();
        let locked = filter.and(slot.only(&game.items));
        panel.text(x, y + 7, "Lock to", DIM);
        let mut left = x + panel.canvas().width("Lock to") + 8;
        // The groups that it takes more than one of.
        for group in Group::ALL {
            let ores = own(game, station.machine).map(|recipe| recipe.takes.0);
            let kind = |ore: ItemId| game.items.get(ore).and_then(|item| item.kind.group);
            if ores.filter(|&ore| kind(ore) == Some(group)).count() < 2 {
                continue;
            }
            let on = station.filter().has_tag(group.tag());
            let wide = panel.canvas().width(group.label()) + 16;
            let offer = if on {
                (Order::Lock(None), "Take anything again".to_owned())
            } else {
                let name = group.label().to_lowercase();
                (
                    Order::Group(group),
                    format!("Take any {name}, but nothing else"),
                )
            };
            let near = touch.take_up([left, y + 1, wide, 19], Ok(offer));
            panel.page([left, y + 1, wide], group.label(), on, near);
            left += wide + 6;
        }
        for recipe in own(game, station.machine) {
            let ore = recipe.takes.0;
            let on = locked == Some(ore);
            let goes = filter.is_none_or(|rule| game.items.takes(rule, ore));
            let place = [left, y, SIDE, SIDE];
            let name = label(game, ore).to_lowercase();
            let offer = if on {
                (Order::Lock(None), "Take anything again".to_owned())
            } else {
                (Order::Lock(Some(ore)), format!("Only take {name}"))
            };
            panel.well(left, y, SIDE, SIDE, if on { 0x4a3524 } else { 0x15111c });
            if touch.take_up(place, Ok(offer)) {
                panel.veil(left, y, SIDE, SIDE, WHITE, 0.2);
            }
            panel.inset(left, y, SIDE, SIDE);
            let light = if goes { 1.0 } else { 0.4 };
            panel.lit_sprite(goods.icon(ore), left + 3, y + 3, light);
            if on {
                panel.picked(left, y, SIDE, SIDE);
                panel.lock(left + 14, y + 12, LOCK);
            }
            left += SIDE + 4;
        }
    }

    /// What the chip that packs up a machine says.
    fn pack_text(&self) -> &'static str {
        if self.sure > 0 {
            "Click again"
        } else {
            "Pack up"
        }
    }

    /// Packs up a machine on the second click, unless the robot is `aboard`.
    fn pack(&mut self, panel: &mut Panel<'_>, touch: &mut Touch, [x, y]: [i32; 2], aboard: bool) {
        let sure = self.sure > 0;
        let text = self.pack_text();
        let wide = panel.canvas().width(text) + 14;
        let near = touch.hand.over([x - wide, y, wide, 19]);
        panel.chip(x, y, text, sure, near);
        if near && !sure {
            let text = if aboard {
                "Get out of the car first"
            } else {
                "Take it down with all that is in it"
            };
            touch.hint = Some((text.to_owned(), aboard));
        }
        if !touch.hand.clicked {
            return;
        }
        // A click anywhere else takes it back.
        self.sure = 0;
        if near && sure {
            touch.order = Some(Order::PackUp);
        } else if near && !aboard {
            self.sure = SURE;
        }
    }
}

/// What a plan is for, or what has to be found out before it can be built.
fn use_of(game: &Mine, plan: usize) -> String {
    let Some(topic) = secret(game, plan) else {
        return game
            .plans
            .get(plan)
            .map_or_else(String::new, |plan| plan.about.clone());
    };
    // Most are called what they give, which is what the plan is called.
    let what = if plan_name(game, &game.plans[plan]) == topic {
        "it"
    } else {
        topic
    };
    format!("Study {what} at the research station")
}

/// A name without the word that its section says anyway, if it is too wide.
fn fitting(canvas: &Canvas<'_>, name: String, room: i32) -> String {
    if canvas.width(&name) <= room {
        return name;
    }
    let mut ends = [" brick", " bar", " ore"].iter();
    let short = ends.find_map(|end| name.strip_suffix(end));
    short.map_or_else(|| name.clone(), str::to_owned)
}

/// The name of what a plan makes.
fn plan_name(game: &Mine, plan: &Plan) -> String {
    match plan.makes {
        Product::Item(item) => label(game, item).to_owned(),
        Product::Tool(tool) => KIT[tool].0.to_owned(),
        Product::Head(tool, head) => heads::label(tool, head),
    }
}

/// What has to be studied before a plan can be built, by its name.
fn secret(game: &Mine, plan: usize) -> Option<&str> {
    game.secret(plan).map(|topic| &*game.topics[topic].label)
}

/// What a plan still lacks, items first and then coins.
pub fn lacks(game: &Mine, goods: &Goods, plan: usize) -> Vec<String> {
    let Some(plan) = game.plans.get(plan) else {
        return Vec::new();
    };
    let mut lacks = Vec::new();
    for &(item, count) in &plan.takes {
        let more = count.saturating_sub(game.supply(item));
        if more > 0 {
            let more = format!("{} more", goods.number(more));
            lacks.push(count_of(&more, label(game, item)));
        }
    }
    if game.money < plan.coins {
        let more = goods.number(plan.coins - game.money);
        lacks.push(format!("{more} more coins"));
    }
    lacks
}

/// Everything that a kind of furnace makes.
fn own(game: &Mine, machine: Machine) -> impl Iterator<Item = &Recipe> {
    game.recipes
        .iter()
        .filter(move |recipe| recipe.at == machine)
}

/// What a furnace does and for how long, in two lines.
fn words(game: &Mine, station: &Station, state: State, next: Option<ItemId>) -> [String; 2] {
    let slot = &station.store.slots()[IN];
    let of = |item| own(game, station.machine).find(|recipe| Some(recipe.takes.0) == item);
    let Some(recipe) = station.recipe(&game.recipes).or_else(|| of(next)) else {
        let first = "Put in ore, or dirt for bricks".to_owned();
        return [first, "It burns coal".to_owned()];
    };
    let made = stock::short(label(game, recipe.makes.0)).to_lowercase();
    let from = label(game, recipe.takes.0);
    let from = from.strip_suffix(" ore").unwrap_or(from);
    let seconds = span(u64::from(recipe.ticks));
    let mut takes = count_of(&recipe.takes.1.to_string(), from);
    if let Some((item, count)) = recipe.with {
        let with = count_of(&count.to_string(), &label(game, item).to_lowercase());
        takes = format!("{takes} and {with}");
    }
    let makes = match (recipe.makes.1, plural(&made)) {
        (1, Some(_)) => format!("a {made}"),
        (1, None) => made.clone(),
        (count, _) => count_of(&count.to_string(), &made),
    };
    let first = format!("{takes} make {makes} in {seconds}");
    let second = match state {
        State::Working => match ahead(station, recipe) {
            (_, ticks, true) => format!("All done in {}", span(ticks)),
            (batches, _, false) => {
                let batches = batches * recipe.makes.1;
                format!("Coal for {}", count_of(&batches.to_string(), &made))
            }
        },
        State::NeedsOre if slot.filter.is_some() => {
            format!("It takes nothing but {}", many(from))
        }
        State::NeedsOre => "It burns coal".to_owned(),
        State::NeedsCoal => "Put in coal to go on".to_owned(),
        State::Full => format!("Take the {} to go on", many(&made)),
    };
    [first, second]
}

#[cfg(test)]
mod tests {
    use super::*;
    use overburden::base::{BURN, LANDING};
    use overburden::world;
    use oxel_core::SimRunner;

    fn game() -> Mine {
        let mut game = SimRunner::<Mine>::new(7).unwrap().game;
        assert_eq!(game.base.landing, LANDING);
        game.base.landing = 0;
        game.hold = oxel_inventory::container::Container::loose(Some(500));
        game.base.stations.truncate(1);
        game
    }

    fn goods(game: &Mine) -> Goods {
        let sheet = include_str!("../assets/sheet.ron");
        let art = Art::from_ron(sheet, &world::tiles().unwrap()).unwrap();
        Goods::new(&art, game).unwrap()
    }

    fn open(game: &mut Mine, station: usize, page: Page) {
        game.base.desk = Some(Desk {
            station,
            page,
            plan: 0,
        });
    }

    #[test]
    fn windows_stay_clear_of_the_hold_and_the_hotbar() {
        for canvas in [[560, 320], [560, 400], [640, 360], [700, 320], [860, 360]] {
            for hold in [172, 192, 126, 136].map(|wide| canvas[0] - wide - 8) {
                for (size, least) in [
                    (POD, LEAST),
                    (FURNACE, FURNACE[1]),
                    (WINCH, LOW),
                    (feeders::RIG, feeders::RIG[1]),
                    (feeders::POST, feeders::POST[1]),
                    (picker::SIZE, picker::SIZE[1]),
                    (sides::SIZE, sides::SIZE[1]),
                ] {
                    let spot = place(canvas, size, least, hold);
                    let at = format!("{canvas:?} {hold} {size:?} {spot:?}");
                    assert!(spot.x >= LEFT && spot.y >= 8, "{at}");
                    assert!(spot.x + spot.w <= hold - GAP, "{at}");
                    assert!(spot.y + spot.h <= canvas[1] - BOTTOM, "{at}");
                    assert!(spot.w >= size[0].min(300) && spot.h >= least, "{at}");
                    let over = spot.x < STATUS[0] && spot.y < STATUS[1];
                    assert_eq!(over, spot.covers, "{at}");
                }
            }
        }
        let common = place([640, 360], POD, LEAST, 440);
        assert!(!common.covers, "money shows at 1080p: {common:?}");
    }

    #[test]
    fn limits_go_in_steps() {
        for (limit, less, more) in [
            (None, None, Some(Some(10))),
            (Some(0), Some(None), Some(Some(10))),
            (Some(10), Some(None), Some(Some(25))),
            (Some(300), Some(Some(250)), Some(Some(500))),
            (Some(10_000), Some(Some(5000)), None),
        ] {
            assert_eq!(climb(limit), [less, more], "{limit:?}");
        }
    }

    #[test]
    fn lists_scroll_no_farther_than_their_end() {
        for (all, most, first, want) in [
            (3, 5, 0, 0..3),
            (3, 5, 2, 0..3),
            (9, 5, 2, 2..7),
            (9, 5, 40, 4..9),
            (0, 5, 0, 0..0),
        ] {
            assert_eq!(part(all, most, first), want);
        }
    }

    #[test]
    fn words_read_well() {
        for (ticks, text) in [
            (1, "1 s"),
            (59 * 60, "59 s"),
            (80 * 60, "1 min 20 s"),
            (120 * 60, "2 min"),
        ] {
            assert_eq!(span(ticks), text);
        }
        for (count, label, text) in [
            ("1", "Copper bar", "1 copper bar"),
            ("1,200", "Copper bar", "1,200 copper bars"),
            ("12", "Stone", "12 stone"),
            ("2 more", "Brick", "2 more bricks"),
            ("5", "Crystal", "5 crystals"),
            ("2", "Winch", "2 winches"),
            ("3", "Crystal lens", "3 crystal lenses"),
            ("6", "Blasting charge", "6 blasting charges"),
            ("4", "Steel", "4 steel"),
        ] {
            assert_eq!(count_of(count, label), text);
        }
    }

    #[test]
    fn a_furnace_says_what_it_needs_and_for_how_long() {
        let game = game();
        let item = |name: &str| game.items.find(name).unwrap();
        let at = game.base.stations[0].at;
        let mut station = Station::new(Machine::Furnace, at, &game.items, &game.recipes);
        assert_eq!(State::of(&station, &game), State::NeedsOre);
        let give = |station: &mut Station, name: &str, count| {
            let stack = Stack::new(item(name), count);
            station.store.make(&game.items, stack).unwrap();
        };
        give(&mut station, "copper", 41);
        assert_eq!(State::of(&station, &game), State::NeedsCoal);
        give(&mut station, "coal", 2);
        assert_eq!(State::of(&station, &game), State::Working);
        let recipe = *station.recipe(&game.recipes).unwrap();
        let each = u64::from(recipe.ticks);
        // Two pieces of coal don't last for 20 bars.
        let lasts = 2 * u64::from(BURN);
        assert_eq!(ahead(&station, &recipe), (lasts / each, lasts, false));
        give(&mut station, "coal", 20);
        station.done = 30;
        // One piece is left over, which melts too.
        let half = each / 2;
        assert_eq!(ahead(&station, &recipe), (20, 20 * each + half - 30, true));
        give(&mut station, "copper_bar", 95);
        assert_eq!(ahead(&station, &recipe), (5, 5 * each + half - 30, true));
        give(&mut station, "copper_bar", 5);
        assert_eq!(State::of(&station, &game), State::Working);
        let copper = Stack::new(item("copper"), 1);
        station.melt.put(&game.items, copper).unwrap();
        assert_eq!(ahead(&station, &recipe).0, 0);
        assert_eq!(State::of(&station, &game), State::Full);
    }

    #[test]
    fn a_blast_furnace_says_how_far_its_coal_goes() {
        let mut runner = SimRunner::<Mine>::new(7).unwrap();
        runner.game.studied.fill(true);
        let runner = SimRunner::<Mine>::load(&runner.save().unwrap()).unwrap();
        let game = &runner.game;
        let item = |name: &str| game.items.find(name).unwrap();
        let at = game.base.stations[0].at;
        let mut station = Station::new(Machine::BlastFurnace, at, &game.items, &game.recipes);
        let text = |station: &Station, state| words(game, station, state, None);
        let give = |station: &mut Station, slot, name: &str, count| {
            let stack = Stack::new(item(name), count);
            assert_eq!(station.store.put_in(&game.items, slot, stack), count);
        };
        give(&mut station, IN, "iron_bar", 10);
        assert_eq!(State::of(&station, game), State::NeedsCoal);
        give(&mut station, FUEL, "coal", 3);
        assert_eq!(
            State::of(&station, game),
            State::NeedsCoal,
            "the steel needs some"
        );
        give(&mut station, CARBON, "coal", 3);
        assert_eq!(State::of(&station, game), State::Working);
        let [first, second] = text(&station, State::Working);
        assert_eq!(first, "2 iron bars and 1 coal make steel in 20 s");
        assert_eq!(second, "Coal for 3 steel");
        let recipe = *station.recipe(&game.recipes).unwrap();
        assert_eq!(ahead(&station, &recipe), (3, 3600, false));
        give(&mut station, FUEL, "coal", 4);
        assert_eq!(ahead(&station, &recipe), (5, 6000, true), "it shares them");
    }

    #[test]
    fn a_furnace_says_what_better_recipes_make() {
        let mut game = game();
        let item = |game: &Mine, name: &str| game.items.find(name).unwrap();
        let at = game.base.stations[0].at;
        for (from, to, count, text) in [
            ("copper", "copper_bar", 3, "2 copper make 3 bars in 3 s"),
            ("copper", "copper_bar", 1, "2 copper make a bar in 3 s"),
            ("iron_bar", "steel", 1, "2 iron bars make steel in 3 s"),
            (
                "crystal",
                "lens",
                1,
                "2 crystals make a crystal lens in 3 s",
            ),
        ] {
            let (from, to) = (item(&game, from), item(&game, to));
            game.recipes.truncate(1);
            game.recipes[0].takes = (from, 2);
            game.recipes[0].makes = (to, count);
            game.recipes[0].ticks = 180;
            let mut station = Station::new(Machine::Furnace, at, &game.items, &game.recipes);
            station
                .store
                .make(&game.items, Stack::new(from, 1))
                .unwrap();
            assert_eq!(words(&game, &station, State::NeedsOre, None)[0], text);
        }
    }

    #[test]
    fn plans_keep_their_place_on_the_build_page() {
        let mut game = game();
        let find = |game: &Mine, name: &str| {
            let item = game.items.find(name).map(Product::Item);
            let mut plans = game.plans.iter();
            plans.position(|plan| Some(plan.makes) == item).unwrap()
        };
        let mut shelf = Shelf::new(&game);
        let charge = find(&game, "charge");
        let tools = shelf.of(&game, Section::Tools);
        assert_eq!(tools.last(), Some(&charge), "{tools:?}");
        assert!(!shelf.new.contains(&true), "nothing is new at first");

        // One that was found out is new until it was picked, and stays where it is.
        let topic = game.secret(charge).unwrap();
        game.studied[topic] = true;
        shelf.follow(&game, None);
        shelf.sort(&game);
        assert!(shelf.new[charge]);
        assert_eq!(shelf.of(&game, Section::Tools), tools);
        shelf.follow(&game, Some(charge));
        assert!(!shelf.new[charge]);

        // The next head comes below the one that was just built, and later instead of it.
        let iron = tools[0] + 1;
        game.heads[0] = 1;
        shelf.follow(&game, None);
        assert_eq!(shelf.of(&game, Section::Tools)[..2], [tools[0], iron]);
        shelf.sort(&game);
        let after = shelf.of(&game, Section::Tools);
        assert_eq!((after[0], after.len()), (iron, tools.len()));
    }

    #[test]
    fn every_plan_and_item_is_on_some_page() {
        let game = game();
        for plan in &game.plans {
            assert!(BUILDS.contains(&&[plan.section][..]), "{plan:?}");
        }
        for (id, item) in game.items.iter() {
            let section = game.section(id);
            let has = |racks: &[&[Section]]| racks.iter().any(|rack| rack.contains(&section));
            assert!(has(STORES), "{}", item.name);
            assert!(has(SELLS) || game.worth(id) == 0, "{}", item.name);
        }
    }

    #[test]
    fn a_long_list_closes_up_only_if_it_fits_then() {
        for (tall, rows, want) in [
            (144, 7, (18, 7)),
            (144, 8, (16, 8)),
            (144, 9, (18, 7)),
            (131, 7, (17, 7)),
            (5, 3, (18, 1)),
        ] {
            assert_eq!(spacing(tall, rows), want, "{tall} {rows}");
        }
    }

    #[test]
    fn a_click_in_the_hold_does_what_the_window_is_for() {
        let mut game = game();
        let goods = goods(&game);
        let [dirt, coal] = ["dirt", "coal"].map(|name| game.items.find(name).unwrap());
        assert_eq!(give(&game, &goods, dirt), None, "no window is open");
        for item in [dirt, coal] {
            let stack = Stack::new(item, 60);
            game.hold.put(&game.items, stack).unwrap();
        }
        let order = |game: &Mine, item| {
            let offer = give(game, &goods, item)?;
            Some(offer.map(|(order, _)| order).ok())
        };
        open(&mut game, 0, Page::Sell);
        assert_eq!(order(&game, dirt), Some(None), "it is worth nothing");
        let sells = Order::SellHold(Some(coal));
        assert_eq!(order(&game, coal), Some(Some(sells)));
        open(&mut game, 0, Page::Store);
        assert_eq!(order(&game, dirt), Some(Some(Order::Put(dirt))));
        open(&mut game, 0, Page::Build);
        assert_eq!(order(&game, dirt), None);

        let at = game.base.stations[0].at;
        let furnace = Station::new(Machine::Furnace, at, &game.items, &game.recipes);
        game.base.stations.push(furnace);
        open(&mut game, 1, Page::Sell);
        let text = give(&game, &goods, coal).unwrap().unwrap().1;
        assert_eq!(text, "Put in 50 coal", "no more than fit");
        let full = Stack::new(coal, 50);
        let store = &mut game.base.stations[1].store;
        store.put(&game.items, full).unwrap();
        assert_eq!(order(&game, coal), Some(None));
        assert_eq!(order(&game, dirt), Some(Some(Order::Put(dirt))));
    }

    #[test]
    fn a_plan_names_what_it_lacks() {
        let mut game = game();
        let goods = goods(&game);
        let plan = game.plans.iter().position(|plan| plan.coins > 0).unwrap();
        let takes = game.plans[plan].takes.clone();
        assert_eq!(lacks(&game, &goods, plan).len(), takes.len() + 1);
        for (item, count) in takes {
            let stack = Stack::new(item, count);
            let store = &mut game.base.stations[0].store;
            store.put(&game.items, stack).unwrap();
        }
        game.money = game.plans[plan].coins - 1;
        assert_eq!(lacks(&game, &goods, plan), ["1 more coins"]);
        game.money += 1;
        assert!(lacks(&game, &goods, plan).is_empty());
    }
}
