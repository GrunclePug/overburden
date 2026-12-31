//! What is always on the screen: the robot's state, its depth, its hold and
//! what it has at hand. It moves, but only follows the game.

use oxel_2d::glam::{DVec2, Vec2};
use oxel_2d::{Art, ArtError, Canvas, Hud, Keys, SpriteId, View};
use oxel_core::libm;
use oxel_tiles::{Kind, TilePos};

use overburden::base::{Machine, Order, Page, Station};
use overburden::blocks::Form;
use overburden::game::{Act, EMPTY, Held, KIT, Mine, Noise, TOOLS};
use overburden::heads;
use overburden::items::Item;
use overburden::lift::{TALL, Trip};
use overburden::node::{self, Node};
use overburden::setup::{Fixture, Passed};
use overburden::world::HEIGHT;

use crate::alerts::{Room, alarm};
use crate::feeders::{rate, soft, title};
use crate::options::Options;
use crate::panel::{CREAM, GOLD, LOOKS, Panel, RED, ROW, Slot, Stuff, WHITE, places, rows_height};
use crate::scene::MineScene;
use crate::spout;
use crate::steps::{self, Known, Step};
pub use crate::stock::color;
use crate::stock::{Goods, Line, Purse, label};
use crate::widgets::{Cells, DIM, Hand, wrap};
use crate::windows::{Touch, Windows, give, wield};

/// The least room the interface needs. It is a little under a ninth of a
/// 1080p screen, so that title bars and gaps between windows don't shrink it.
pub const LEAST: [u32; 2] = [560, 320];
/// Ticks a found piece takes to fly to its row.
const FLIGHT: u32 = 26;
/// Where they start, in tiles above the robot's middle.
const OVERHEAD: f64 = 2.6;
/// The most pieces in flight. The rest are counted at once.
const FLYING: usize = 12;
/// Ticks that what was found shows above the robot.
const FOUND: u32 = 60;
/// Ticks a warning stays after its reason went away.
const LINGER: u32 = 50;
/// Ticks the name of what was taken in hand shows.
const NAMED: u32 = 110;
/// Ticks that news shows.
const NEWS: u32 = 240;
/// Ticks the interface takes to slide in once the robot is out of its pod.
const ARRIVAL: f32 = 34.0;
/// And to make room for a window that takes all of it.
const ASIDE: u32 = 12;
/// Ticks a prompt takes to unfold.
const PROMPT: f32 = 9.0;
/// Ticks a car stands still before the keys that drive it show.
const SETTLED: u32 = 14;
/// How long a step's tip shows, and after how long it comes back, in ticks.
const TIP: [u32; 2] = [40 * 60, 100 * 60];
/// How long each of two tips shows that take turns, in ticks.
const TURN: u32 = 9 * 60;
/// How long the one about nodes shows, and how much of it is enough.
const NODES: [u32; 2] = [12 * 60, 4 * 60];
/// How long the ones about crossings and precise digging show.
const CROSSED: u32 = 20 * 60;
/// Ticks that a drag has to stop on another conveyor, or off its line, to say what
/// it can do there.
const STOPS: u32 = 12;
/// How many blocks the player has placed once they know how to.
const WALL: u32 = 6;
/// Ticks of climbing or flying after which the player knows how.
const LEARNT: u32 = 120;
/// Ticks that the sun stays by the battery after it was last of use.
const SUNSET: u32 = 20;
/// How far apart the places at hand are, and the gap after the tools.
const STEP: i32 = 30;
const APART: i32 = 7;
/// Where the depth strip ends, which the places at hand stay clear of.
const STRIP_END: i32 = 38;
/// The colour of a depth the robot hasn't reached.
const FAINT: u32 = 0xcdc4d2;
/// How many conveyors the player has laid once they know how to.
const LINE: usize = 12;
/// How tall each layer is on the depth strip.
const STRIP: [i32; 4] = [30, 54, 58, 60];

/// A piece on its way to its row.
struct Flight {
    item: usize,
    from: DVec2,
    age: u32,
}

/// What is in reach of the robot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Near {
    /// A station whose window Use opens.
    Station(usize),
    /// A winch whose car Use calls.
    Shaft(usize),
    /// A winch whose car is on its way to the robot.
    Coming(usize),
}

impl Near {
    fn of(game: &Mine) -> Option<Self> {
        if game.base.has_window() || carried(game) {
            return None;
        }
        if let Some(station) = game.nearby() {
            return Some(Self::Station(station));
        }
        let winch = game.callable()?;
        if let Some(Trip::Here(_)) = game.trip(winch) {
            return Some(Self::Shaft(winch));
        }
        let lift = game.base.stations.get(winch)?.lift?;
        lift.to.map(|_| Self::Coming(winch))
    }
}

/// The winch whose car the robot is in.
fn ride(game: &Mine) -> Option<&Station> {
    game.base.stations.get(game.base.riding?)
}

/// Whether the robot is in a car that is going somewhere.
fn carried(game: &Mine) -> bool {
    let lift = ride(game).and_then(|station| station.lift);
    lift.is_some_and(|lift| lift.vel != 0.0 || lift.to.is_some())
}

/// The node that the player points at or that the robot's tool is at, by its
/// number.
fn pointed(game: &Mine) -> Option<usize> {
    if game.base.has_window() || game.landing() || carried(game) {
        return None;
    }
    let pos = TilePos::at(game.body.pos + game.aim.offset());
    let at = |node: &Node| node.covers(pos) || game.target.is_some_and(|pos| node.covers(pos));
    let mut nodes = game.nodes.iter();
    nodes.position(at)
}

/// Why the auto drill in hand can't go where the player points.
fn trouble(game: &Mine) -> Option<&'static str> {
    if KIT[game.held].1 != Held::Machine(Machine::Rig) {
        return None;
    }
    let (at, fits) = game.site(Machine::Rig);
    if fits {
        return None;
    }
    let mut nodes = game.nodes.iter();
    let node = nodes.find(|node| node.seat() == at);
    let Some(node) = node else {
        return Some("An auto drill goes on a node");
    };
    let [w, h] = Machine::Rig.size();
    let tiles = || (0..h).flat_map(|y| (0..w).map(move |x| at.offset(x, y)));
    let mut stations = game.base.stations.iter();
    let open = |pos| {
        let cell = game.grid.get(pos);
        cell.is_some_and(|cell| cell.front == Kind::AIR)
    };
    Some(if game.drilled(node) {
        "There is one on it already"
    } else if stations.any(|station| tiles().any(|pos| station.covers(pos))) {
        "Something stands in the way"
    } else if !tiles().all(open) {
        "Dig it free first"
    } else {
        "Go closer to it"
    })
}

/// Where a station's prompt stands: over it, or over the car of a winch if the
/// robot is at that and not at the winch itself.
fn sign(station: &Station, robot: DVec2) -> DVec2 {
    let over = DVec2::new(station.middle().x, f64::from(station.at.y) - 0.5);
    let Some(car) = station.car(1.0) else {
        return over;
    };
    let tall = f64::from(TALL);
    let near = |place: DVec2| place.distance_squared(robot);
    let middle = car - DVec2::new(0.0, tall / 2.0);
    // At the top the car is in the winch's frame.
    let below = car.y - tall >= station.foot().y - 1.0;
    if below && near(middle) < near(station.middle()) {
        car - DVec2::new(0.0, tall + 0.5)
    } else {
        over
    }
}

/// Something the robot has at hand, and how its place moves.
#[derive(Clone, Copy, Debug)]
struct Place {
    /// How far it has opened, from 0 to 1.
    open: f32,
    /// How many there are.
    stock: u64,
    /// Ticks since there were more.
    since: u32,
}

impl Place {
    /// Ticks that it shines after there are more.
    const GLOW: u32 = 34;

    /// The places of a game as it is, at rest.
    fn all(game: &Mine) -> Vec<Self> {
        let bar = game.bar();
        let place = |index: usize| Self {
            open: if bar.contains(&index) { 1.0 } else { 0.0 },
            stock: game.stock(index).unwrap_or(0),
            since: Self::GLOW,
        };
        (0..KIT.len()).map(place).collect()
    }

    /// Follows the game for a tick. `shows` is whether it is at hand.
    fn follow(&mut self, shows: bool, stock: u64) {
        let by = if shows { 0.125 } else { -0.125 };
        self.open = (self.open + by).clamp(0.0, 1.0);
        self.since = self.since.saturating_add(1);
        if stock > self.stock {
            self.since = 0;
        }
        self.stock = stock;
    }

    fn glow(&self) -> f32 {
        (1.0 - self.since as f32 / Self::GLOW as f32).max(0.0)
    }
}

/// The interface.
pub struct Board {
    stuff: Stuff,
    goods: Goods,
    windows: Windows,
    face: SpriteId,
    bolt: SpriteId,
    mini: SpriteId,
    lines: Vec<Line>,
    purse: Purse,
    flights: Vec<Flight>,
    /// The item found last, how many of it in a row, and ticks since then.
    found: Option<(usize, u32, u32)>,
    tick: u32,
    /// For how many ticks the mouse has held down the button that builds.
    pressing: Option<u32>,
    /// Whether that builds once more.
    again: bool,
    /// Ticks since the thing in hand changed.
    held: (usize, u32),
    /// The places of what is at hand, in the order of [`KIT`].
    places: Vec<Place>,
    /// Ticks left that the sun shows by the battery.
    sun: u32,
    /// Ticks that the full hold is still worth a warning.
    full: u32,
    /// Ticks that the robot is still pleased with a find.
    glad: u32,
    /// Ticks that the robot climbed or flew, up to [`LEARNT`].
    moved: u32,
    /// The layers reached, and ticks since the last one.
    reached: (usize, u32),
    /// What the player has shown to know already.
    known: Known,
    /// Ticks since the robot stands still in a winch's car.
    aboard: u32,
    /// Ticks since the robot got out of its pod.
    out: u32,
    /// Ticks that the rest has made room for a window that takes all of it.
    aside: u32,
    /// How far the hold has widened for prices, from 0 to 1.
    prices: f32,
    /// What is in reach while no window is open, and ticks since then.
    near: Option<(Near, u32)>,
    /// The node that the player points at, and ticks since then.
    node: Option<(usize, u32)>,
    /// The same for a loader or a splitter that a click would open.
    fixture: Option<(Fixture, u32)>,
    /// What the player did last with how one is set up, and ticks since then.
    passed: (Passed, u32),
    /// Ticks that the tip about nodes has shown, those about crossings and precise
    /// digging.
    noded: u32,
    crossed: u32,
    aimed: u32,
    /// Ticks that a drag has stopped on another conveyor, and that the pointer has
    /// been off its line.
    joins: u32,
    strays: u32,
    /// How the robot digs, and whether that changed after what is in hand did.
    precise: (bool, bool),
    /// Whether labels are hidden, and for how many ticks that has been so.
    unlabelled: (bool, u32),
    /// Blocks placed, and platforms.
    stacked: u32,
    floored: u32,
    /// What bricks were put down as.
    form: Form,
    /// What to do next, and ticks since that came up.
    step: (Option<Step>, u32),
    /// Whether the menu is over it, which has the mouse.
    paused: bool,
}

/// From 0 to 1 along a line that starts and ends flat.
pub fn ease(part: f32) -> f32 {
    let part = part.clamp(0.0, 1.0);
    part * part * (3.0 - 2.0 * part)
}

/// The room of a line around `x`, with what is around it: from where to where, and its
/// top.
fn around(panel: &Panel<'_>, x: i32, text: &str, y: i32) -> [i32; 3] {
    let half = panel.canvas().width(text) / 2 + 18;
    [x - half, x + half, y]
}

/// How many of the layers a depth reaches.
fn reached(game: &Mine) -> usize {
    let above = |from: i32| game.deepest >= from;
    game.strata.iter().filter(|layer| above(layer.from)).count()
}

impl Board {
    pub fn new(art: &Art, game: &Mine) -> Result<Self, ArtError> {
        // What a saved game already holds is nothing new.
        let counts = game.items.iter().map(|(id, _)| game.hold.count(id));
        Ok(Self {
            stuff: Stuff::new(art)?,
            goods: Goods::new(art, game)?,
            windows: Windows::new(art, game)?,
            face: art.sprite("face")?,
            bolt: art.sprite("bolt")?,
            mini: art.sprite("mini")?,
            lines: counts.map(Line::new).collect(),
            purse: Purse::new(game.money),
            flights: Vec::new(),
            found: None,
            tick: 0,
            pressing: None,
            again: false,
            held: (game.held, NAMED),
            places: Place::all(game),
            sun: 0,
            full: 0,
            glad: 0,
            moved: 0,
            reached: (reached(game), NEWS),
            known: Known::default(),
            node: None,
            fixture: None,
            passed: (Passed::Copied, NAMED),
            noded: 0,
            crossed: 0,
            aimed: 0,
            joins: 0,
            strays: 0,
            precise: (game.base.precise, false),
            unlabelled: (game.base.unlabelled, NAMED),
            stacked: 0,
            floored: 0,
            form: game.base.form,
            aboard: 0,
            out: if game.landing() { 0 } else { u32::MAX },
            aside: 0,
            prices: 0.0,
            near: None,
            step: (None, 0),
            paused: false,
        })
    }

    pub fn set_options(&mut self, options: &Options, keys: &Keys<MineScene>) {
        self.goods.set_options(options, keys);
    }

    /// Leaves the mouse to the menu in the next picture.
    pub fn pause(&mut self) {
        self.paused = true;
    }

    /// Follows the game, once after every tick.
    pub fn tick(&mut self, game: &Mine) {
        self.tick = self.tick.wrapping_add(1);
        self.pressing = self.pressing.map(|ticks| ticks + 1);
        self.again |= self.pressing.is_some_and(overburden::base::again);
        if !game.landing() {
            self.out = self.out.saturating_add(1);
            self.aside = if self.windows.is_alone() {
                (self.aside + 1).min(ASIDE)
            } else {
                self.aside.saturating_sub(1)
            };
        }
        self.windows.tick(game, &self.goods);
        self.purse.follow(game.money);
        let by = if self.windows.sells() { 0.125 } else { -0.125 };
        self.prices = (self.prices + by).clamp(0.0, 1.0);
        self.near = Near::of(game).map(|near| match self.near {
            Some((before, ticks)) if before == near => (near, ticks.saturating_add(1)),
            _ => (near, 0),
        });
        self.aboard = if game.base.riding.is_none() || carried(game) {
            0
        } else {
            self.aboard.saturating_add(1)
        };
        self.known.dug |= !game.hold.is_empty() || game.deepest > 4;
        self.known.rode |= carried(game);
        self.known.blasted |= !game.charges.is_empty();
        let belts = &game.base.belts;
        self.known.laid |= belts.len() >= LINE;
        let crosses = belts.iter().zip(belts.iter().skip(1));
        self.known.crossed |= crosses.into_iter().any(|(a, b)| a.0 == b.0);
        self.crossed += u32::from(self.step.0 == Some(Step::Cross));
        self.known.crossed |= self.crossed >= CROSSED;
        self.joins = if game.joins() { self.joins + 1 } else { 0 };
        self.strays = if game.strays() { self.strays + 1 } else { 0 };
        self.aimed += u32::from(self.step.0 == Some(Step::Precise));
        self.known.precise |= game.base.precise || self.aimed >= CROSSED;
        self.known.stacked |= self.stacked >= WALL;
        self.known.floored |= self.floored >= LINE as u32;
        let wrench = KIT[game.held].1 == Held::Wrench;
        self.known.wrenched |= wrench && game.marks.len() > 1;
        self.known.bettered |= !wrench && game.marks.len() > 1;
        self.known.split |= belts.iter().any(|(_, lane)| lane.splits);
        let loader = |station: &Station| station.machine.is_loader();
        self.known.loaded |= game.base.stations.iter().any(loader);
        let hatched = |station: &Station| station.host.is_some();
        self.known.hatched |= game.base.stations.iter().any(hatched);
        self.known.ducted |= game.base.ducts.len() >= LINE;
        self.node = pointed(game).map(|node| match self.node {
            Some((before, ticks)) if before == node => (node, ticks.saturating_add(1)),
            _ => (node, 0),
        });
        let fixture = game.fixture().filter(|_| !game.base.has_window());
        let fixture = fixture.filter(|_| game.held == EMPTY && !carried(game));
        self.fixture = fixture.map(|fixture| match self.fixture {
            Some((before, ticks)) if before == fixture => (fixture, ticks.saturating_add(1)),
            _ => (fixture, 0),
        });
        self.passed.1 = self.passed.1.saturating_add(1);
        if let Some(passed) = game.passed {
            self.passed = (passed, 0);
        }
        let opened = game.base.opened();
        let small = |station: &Station| station.machine.is_small();
        self.known.set_up |= game.base.sorter.is_some() || opened.is_some_and(small);
        self.known.passed |= game.base.clip.is_some();
        let rig = |station: &Station| station.machine == Machine::Rig;
        let [all, enough] = NODES;
        let tells = matches!(self.step.0, Some(Step::Node(_)));
        if tells && !self.windows.is_open() {
            self.noded += 1;
        }
        self.known.nodes |= self.noded >= if tells { all } else { enough };
        self.known.nodes |= game.base.stations.iter().any(rig);
        let step = steps::next(game, self.known);
        self.windows.lead = match step {
            _ if !self.goods.options.tips => None,
            Some(Step::Turn(page)) => Some((page, None)),
            Some(Step::Pick(plan)) => Some((Page::Build, Some(plan))),
            _ => None,
        };
        self.step = match self.step {
            (before, ticks) if before == step => (step, ticks.saturating_add(1)),
            _ => (step, 0),
        };
        self.held = match self.held {
            (held, ticks) if held == game.held => (held, ticks.saturating_add(1)),
            _ => {
                self.precise.1 = false;
                (game.held, 0)
            }
        };
        self.unlabelled = match self.unlabelled {
            (before, ticks) if before == game.base.unlabelled => (before, ticks.saturating_add(1)),
            (before, _) => (!before, 0),
        };
        if self.form != game.base.form {
            self.form = game.base.form;
            self.held.1 = 0;
            self.known.shaped = true;
        }
        if self.precise.0 != game.base.precise {
            self.precise = (game.base.precise, true);
            self.held.1 = 0;
        }
        let bar = game.bar();
        for (index, place) in self.places.iter_mut().enumerate() {
            place.follow(bar.contains(&index), game.stock(index).unwrap_or(0));
        }
        self.sun = if game.power < 1.0 && game.sunned() {
            SUNSET
        } else {
            self.sun.saturating_sub(1)
        };
        self.reached = match (self.reached, reached(game)) {
            ((before, ticks), now) if now == before => (now, ticks.saturating_add(1)),
            (_, now) => (now, 0),
        };
        self.full = if game.full {
            LINGER
        } else {
            self.full.saturating_sub(1)
        };
        self.glad = self.glad.saturating_sub(1);
        if game.stride.flying || game.stride.wall != 0 {
            self.moved = (self.moved + 1).min(LEARNT);
        }
        self.found = self
            .found
            .map(|(item, count, ticks)| (item, count, ticks + 1))
            .filter(|&(_, _, ticks)| ticks < FOUND);
        for event in &game.events {
            if event.noise == Noise::Dump {
                self.full = 0;
            }
            let block = KIT[game.held].1 == Held::Block;
            self.stacked += u32::from(block && event.noise == Noise::Place);
            let floor = KIT[game.held].1 == Held::Platform;
            self.floored += u32::from(floor && event.noise == Noise::Place);
            let Some((id, item)) = event.item.and_then(|id| Some((id, game.items.get(id)?))) else {
                continue;
            };
            // Rock comes in all the time, so only finds make a show of it.
            if event.noise != Noise::Collect || item.kind.rock {
                continue;
            }
            if item.kind.worth >= 50 {
                self.glad = 70;
            }
            let item = id.0 as usize;
            let before = match self.found {
                Some((last, count, _)) if last == item => count,
                _ => 0,
            };
            self.found = Some((item, before + 1, 0));
            if self.flights.len() < FLYING {
                self.flights.push(Flight {
                    item,
                    from: game.body.pos - DVec2::new(0.0, OVERHEAD),
                    age: 0,
                });
            }
        }
        for flight in &mut self.flights {
            flight.age += 1;
        }
        self.flights.retain(|flight| flight.age < FLIGHT);
        for (i, ((id, _), line)) in game.items.iter().zip(&mut self.lines).enumerate() {
            let flying = self.flights.iter().filter(|f| f.item == i).count();
            line.follow(game.hold.count(id), flying as u64);
        }
    }

    pub fn draw(&mut self, game: &Mine, hud: &mut Hud<'_>) {
        let paused = std::mem::take(&mut self.paused);
        let again = std::mem::take(&mut self.again);
        if self.out == 0 || game.is_plain() {
            return;
        }
        let view = hud.view;
        let fit = Canvas::fit(view.size, LEAST);
        let scale = self.goods.options.scale(fit);
        if !paused {
            self.windows.wheel(game, hud, scale);
        }
        let clicked = hud.ui.mouse_clicked();
        let cursor = hud.ui.cursor_pos();
        let canvas = hud.canvas(scale);
        let hand = Hand {
            at: cursor.map_or([-1, -1], |at| canvas.at(Vec2::from(at))),
            moved: false,
            clicked,
            let_go: false,
            again,
        };
        let mut touch = Touch::new(if paused { hand.away() } else { hand });
        let look = &LOOKS[self.goods.options.frame as usize];
        let mut panel = Panel::new(canvas, look, self.stuff);
        let [width, _] = panel.canvas().size();
        // It slides in from the edges.
        let away = 1.0 - ease(self.out as f32 / ARRIVAL);
        let away = away.max(ease(self.aside as f32 / ASIDE as f32));
        let slide = |far: i32| (far as f32 * away).round() as i32;
        self.windows.shade(&mut panel);
        // A window makes room for the hold as it is with prices, whichever
        // page it is at.
        let widest = if self.windows.is_pod() { 1.0 } else { 0.0 };
        let hold = width - self.hold_width(widest) - 8;
        let spot = self.windows.spot(panel.canvas().size(), hold);
        let alone = self.windows.is_alone();
        if alone || !spot.is_some_and(|spot| spot.covers) {
            self.status(&mut panel, game, -slide(170));
        }
        if self.goods.options.strip {
            let room = spot.filter(|_| !alone).map_or(width, |spot| spot.x);
            self.strip(&mut panel, game, -slide(230), room);
        }
        let warns = self.goods.options.warnings && !self.windows.is_open();
        if !self.windows.is_open() {
            let sign = if game.base.unlabelled {
                None
            } else {
                self.node_tag(&mut panel, game, view);
                self.prompt(&mut panel, game, view)
            };
            if warns {
                let alerts = &self.windows.alerts;
                alerts.over(&mut panel, &self.goods, game, view, sign);
            }
        }
        let (places, low) = self.hold(&mut panel, game, &mut touch, slide(200));
        let (bar, said) = self.hotbar(&mut panel, game, &mut touch, slide(70), low);
        if warns {
            let room = Room {
                bar,
                said,
                hold: [width - self.hold_width(0.0) - 12, low],
                away,
            };
            let alerts = &self.windows.alerts;
            let picked = alerts.draw(&mut panel, &self.goods, game, &mut touch, view, room);
            if let Some(at) = picked {
                self.windows.overview.lead(at);
            }
        }
        let numbers = (&*self.lines, &self.purse);
        self.windows
            .draw(&mut panel, &self.goods, numbers, game, &mut touch, hold);
        self.news(&mut panel, game);
        self.finds(&mut panel, game, view, &places);
        if let Some((text, bad)) = &touch.hint {
            let [x, y] = touch.hand.at;
            let color = if *bad { RED } else { CREAM };
            panel.tag_in(x, (y - 21).max(2), text, color);
        }
        for claim in touch.claims {
            hud.ui.claim(claim.map(|side| (side * scale as i32) as f32));
        }
        if clicked || hud.ui.mouse_released() || (hand.again && touch.order.is_none()) {
            let builds = clicked && matches!(touch.order, Some(Order::Build(_) | Order::Take(..)));
            self.pressing = builds.then_some(0);
        }
        if let Some(order) = touch.order {
            hud.ui.send(order.into());
        }
    }

    /// How wide the hold is, with `prices` from 0 to 1 of them showing.
    fn hold_width(&self, prices: f32) -> i32 {
        let (wide, more) = if self.goods.options.names {
            (172, 20.0)
        } else {
            (126, 10.0)
        };
        wide + (more * ease(prices)).round() as i32
    }

    /// The name of the node that the player points at, below it.
    fn node_tag(&self, panel: &mut Panel<'_>, game: &Mine, view: View) {
        let Some((node, ticks)) = self.node else {
            return;
        };
        let Some(node) = game.nodes.get(node) else {
            return;
        };
        let name = title(game, node);
        let more = match KIT[game.held].1 {
            _ if game.drilled(node) => None,
            Held::Machine(Machine::Rig) => None,
            Held::Tool => Some(game.by_hand(node).map_or_else(
                || "Needs a better tool".to_owned(),
                |ticks| format!("{} by hand", rate(ticks)),
            )),
            _ if soft(game, node.ore) => Some("Put an auto drill on it".to_owned()),
            _ => Some("Needs a better auto drill".to_owned()),
        };
        let width = |text| panel.canvas().width(text);
        let full = width(&name).max(more.as_deref().map_or(0, width)) + 16;
        let part = ease((ticks + 1) as f32 / PROMPT);
        let w = 16 + ((full - 16) as f32 * part).round() as i32;
        // How far the tool in hand is with the next piece.
        let done = more.as_ref().and(game.by_hand(node));
        let done = done.map(|_| game.bitten(node) as f32);
        let h = match (&more, done) {
            (None, _) => 20,
            (_, None) => 34,
            _ => 44,
        };
        let below = node.middle() + DVec2::new(0.0, f64::from(node::SIZE[1]) / 2.0 + 0.5);
        let [x, y] = panel.canvas().at(view.to_screen(below));
        // Beside the hold and not under it.
        let hold = panel.canvas().size()[0] - self.hold_width(0.0) - 12;
        let x = if x < hold { x.min(hold - full / 2) } else { x };
        panel.plate([x - w / 2, y, w, h]);
        if part > 0.9 {
            panel.text_mid(x, y + 5, &name, CREAM);
            if let Some(more) = &more {
                panel.text_mid(x, y + 19, more, DIM);
            }
            if let Some(done) = done {
                panel.countdown(x - w / 2 + 8, y + 33, w - 16, done);
            }
        }
    }

    /// What Use does here. Returns the room that this takes over a machine.
    fn prompt(&self, panel: &mut Panel<'_>, game: &Mine, view: View) -> Option<[i32; 4]> {
        self.drive_keys(panel, game, view);
        let sign = self.near_tag(panel, game, view);
        self.fixture_tag(panel, game, view, sign);
        sign
    }

    /// What Use does with what is near, and the room that this takes.
    fn near_tag(&self, panel: &mut Panel<'_>, game: &Mine, view: View) -> Option<[i32; 4]> {
        let (near, ticks) = self.near?;
        let key = self.goods.key(Act::Use);
        let head = game.body.pos - DVec2::new(0.0, OVERHEAD - 0.4);
        let (at, key, name) = match near {
            Near::Station(station) => {
                let station = game.base.stations.get(station)?;
                // The roof is open for a rocket that is leaving.
                if station.machine == Machine::Pod && game.base.rocket.is_some() {
                    return None;
                }
                let at = sign(station, game.body.pos);
                (at, key, station.machine.label())
            }
            Near::Shaft(_) => (head, key, "Call the car"),
            Near::Coming(_) => (head, None, "The car is coming"),
        };
        let [x, y] = panel.canvas().at(view.to_screen(at));
        let part = ease((ticks + 1) as f32 / PROMPT);
        Some(panel.prompt(x, y.max(24), key.as_deref(), name, part))
    }

    /// What a click does with the loader or the splitter that the player points at.
    /// It goes above the `sign` of a machine that would be in its way.
    fn fixture_tag(&self, panel: &mut Panel<'_>, game: &Mine, view: View, sign: Option<[i32; 4]>) {
        let Some((fixture, ticks)) = self.fixture else {
            return;
        };
        let name = match fixture {
            Fixture::Loader(index) => game.base.stations[index].machine.label(),
            Fixture::Hatch(index) => spout::title(game, &game.base.stations[index]),
            Fixture::Splitter(_) => "Splitter",
        };
        let key = self.goods.click();
        let top = game.place_of(fixture).center() - DVec2::new(0.0, 1.0);
        let [x, mut y] = panel.canvas().at(view.to_screen(top));
        y = y.max(24);
        // Both hang over their place, up to 60 to either side and 20 high.
        if let Some([left, over, wide, tall]) = sign
            && (left - 60..left + wide + 60).contains(&x)
            && (over - 1..over + tall + 21).contains(&y)
        {
            y = over - 1;
        }
        let part = ease((ticks + 1) as f32 / PROMPT);
        panel.prompt(x, y, key.as_deref(), name, part);
    }

    /// What the key for labels just did.
    fn labels(&self) -> Option<String> {
        let (hidden, ticks) = self.unlabelled;
        let key = self.goods.key(Act::Page).filter(|_| ticks < NAMED)?;
        Some(if hidden {
            format!("Labels hidden. {key} shows them again.")
        } else {
            "Labels shown".to_owned()
        })
    }

    /// What the player just did with how one is set up.
    fn passed(&self, game: &Mine) -> Option<String> {
        let (passed, ticks) = self.passed;
        if ticks >= NAMED {
            return None;
        }
        Some(match (passed, self.goods.key(Act::Paste)) {
            (Passed::Pasted, _) => "Pasted".to_owned(),
            (Passed::Copied, Some(key)) if game.base.stamps => {
                format!("Copied. Place one like it, or press {key} on another.")
            }
            (Passed::Copied, Some(key)) => format!("Copied. Press {key} on another."),
            (Passed::Copied, None) => "Copied".to_owned(),
        })
    }

    /// What a click with the wrench would take, or how many better ones it takes to
    /// replace what they would, and whether there are enough.
    fn marked(&self, game: &Mine) -> Option<(String, bool)> {
        if let Some(&part) = game.marks.first()
            && let Held::Behind(form) = game.kit_of(part)
        {
            let name = if form == Form::Wall { "wall" } else { "pillar" };
            return Some(match game.marks.len() {
                1 => (format!("Remove {name}"), true),
                many => (
                    format!("Remove {name} ×{}", self.goods.number(many as u64)),
                    true,
                ),
            });
        }
        let kits = game.marks.iter().map(|&part| game.kit_of(part));
        // If there are better ones among them, the plain name does for all.
        let kit = kits.filter_map(|kit| KIT.iter().position(|(_, held)| *held == kit));
        let name = KIT[kit.min()?].0.to_lowercase();
        let need = game.marks.len() as u64;
        let number = |count| self.goods.number(count);
        if KIT[game.held].1 != Held::Wrench {
            let have = game.stock(game.held)?;
            let text = match need {
                1 => format!("Upgrade {name}"),
                many => format!("Upgrade {name} {}/{}", number(have), number(many)),
            };
            return Some(match need.checked_sub(have) {
                None | Some(0) => (text, true),
                Some(more) => (format!("{text}. Build {} more.", number(more)), false),
            });
        }
        let text = match need {
            1 => format!("Remove {name}"),
            many => format!("Remove {name} ×{}", number(many)),
        };
        Some((text, true))
    }

    /// The keys that drive the car, beside it. The one for a way that it can't
    /// go is dark.
    fn drive_keys(&self, panel: &mut Panel<'_>, game: &Mine, view: View) {
        let (Some(station), true) = (ride(game), self.goods.options.tips) else {
            return;
        };
        let (Some(car), Some(lift)) = (station.car(1.0), station.lift) else {
            return;
        };
        if self.aboard < SETTLED {
            return;
        }
        let part = ease((self.aboard - SETTLED) as f32 / PROMPT);
        let beside = car + DVec2::new(2.0, -f64::from(TALL) / 2.0);
        let [x, y] = panel.canvas().at(view.to_screen(beside));
        let x = x - ((1.0 - part) * 5.0).round() as i32;
        let down = lift.y < f64::from(game.bottom(station));
        for (act, top, up, goes) in [
            (Act::Up, y - 12, true, lift.y > 0.0),
            (Act::Down, y + 6, false, down),
        ] {
            if let Some(key) = self.goods.key(act) {
                panel.drive_key([x, top], &key, up, goes);
            }
        }
    }

    /// The robot, its battery and its money.
    fn status(&self, panel: &mut Panel<'_>, game: &Mine, slide: i32) {
        let (x, y) = (8 + slide, 8);
        panel.frame(x, y, 148, 48);
        panel.well(x + 8, y + 8, 34, 32, 0);
        let depth = game.depth();
        let layer = game.strata.iter().rposition(|layer| depth >= layer.from);
        let here = self.goods.grounds[layer.unwrap_or(0)];
        panel.ground([x + 8, y + 8, 34, 32], here, 30, 0.42);
        self.face(panel, game, x + 11, y + 12);
        panel.inset(x + 8, y + 8, 34, 32);

        // The sun takes the place of the bolt while it charges the battery.
        if self.sun > 0 {
            panel.sun(x + 52, y + 14, self.tick);
        } else {
            panel.sprite(self.bolt, x + 49, y + 10);
        }
        let charges = self.sun > 0 || game.base.charging;
        let cells = Cells::of(game, charges.then_some(self.tick));
        panel.battery([x + 61, y + 9], [6, 11], cells);
        self.money(panel, x + 48, y + 28);
    }

    /// The money. It shines when there is more of it.
    fn money(&self, panel: &mut Panel<'_>, x: i32, y: i32) {
        let news = self.purse.news();
        let gain = news.is_some_and(|(gain, _, _)| gain);
        let text = self.goods.number(self.purse.shown());
        let left = news.map_or(0.0, |(_, _, left)| left);
        // The coin hops twice.
        let beat = (1.0 - left) * 4.0;
        let hop = if gain && beat < 2.0 {
            (libm::sinf(std::f32::consts::PI * beat.fract()) * 4.0).round() as i32
        } else {
            0
        };
        panel.sprite(self.goods.coin, x, y - hop);
        panel.text(x + 13, y, &text, GOLD);
        let Some((_, gap, _)) = news else {
            return;
        };
        let wide = panel.canvas().width(&text);
        if gain {
            // A glint runs over the number.
            let shine = (left * 2.0 - 1.0).clamp(0.0, 1.0);
            panel.faint_text(x + 13, y, &text, WHITE, shine);
            for (across, down, late) in [(10, -3, 0.0), (0, 8, 0.12), (wide + 12, -2, 0.24)] {
                let part = ((1.0 - left) - late) * 5.0;
                if (0.0..1.0).contains(&part) {
                    let long = (libm::sinf(std::f32::consts::PI * part) * 3.0).round() as i32;
                    let (x, y) = (x + across, y + down);
                    panel.rect(x - long, y, 2 * long + 1, 1, 0xfff3b0);
                    panel.rect(x, y - long, 1, 2 * long + 1, 0xfff3b0);
                    panel.rect(x, y, 1, 1, WHITE);
                }
            }
        }
        let sign = if gain { '+' } else { '-' };
        let text = format!("{sign}{}", self.goods.number(gap));
        let at = x + 21 + wide;
        if at + panel.canvas().width(&text) < x + 95 {
            let color = if gain { 0xfff3b0 } else { RED };
            panel.faint_text(at, y, &text, color, (left * 3.0).min(1.0));
        }
    }

    fn face(&self, panel: &mut Panel<'_>, game: &Mine, x: i32, y: i32) {
        panel.sprite(self.face, x, y);
        let look = game.aim.offset().normalize_or_zero();
        let side = (look.x * 1.4).round() as i32;
        let up = (look.y * 1.4).round() as i32;
        for eye in [x + 9 + side, x + 16 + side] {
            if game.low || game.power <= 0.25 {
                panel.rect(eye, y + 15, 4, 2, 0xff8a6a);
            } else if self.glad > 0 {
                panel.rect(eye + 1, y + 13, 2, 1, 0x6cecff);
                panel.rect(eye, y + 14, 1, 2, 0x6cecff);
                panel.rect(eye + 3, y + 14, 1, 2, 0x6cecff);
            } else if self.tick % 210 < 7 {
                panel.rect(eye, y + 15, 4, 1, 0x6cecff);
            } else {
                panel.rect(eye, y + 12 + up, 4, 6, 0x6cecff);
                panel.rect(eye, y + 12 + up, 2, 2, 0xf4fbff);
            }
        }
    }

    /// The robot's depth, as a cut through the ground. Its labels show if they
    /// end before `room`.
    fn strip(&self, panel: &mut Panel<'_>, game: &Mine, slide: i32, room: i32) {
        let depth = game.depth();
        let tall = |i: usize| STRIP.get(i).copied().unwrap_or(STRIP[3]);
        // The last layer ends where the world does.
        let last = i32::from(HEIGHT) - 60;
        let end = |i: usize| game.strata.get(i + 1).map_or(last, |next| next.from);
        let sum: i32 = (0..game.strata.len()).map(tall).sum();
        let (x, y, w) = (8 + slide, 64, 28);
        panel.frame(x, y, w, sum + 16);
        let (x, y) = (x + 8, y + 8);
        panel.well(x, y, 12, sum, 0);
        // The place on the strip of a depth.
        let place = |depth: i32| {
            let mut top = y;
            for (i, layer) in game.strata.iter().enumerate() {
                if depth < end(i) || i + 1 == game.strata.len() {
                    let into = (depth.min(end(i)) - layer.from) * tall(i);
                    return top + into / (end(i) - layer.from).max(1);
                }
                top += tall(i);
            }
            top
        };
        for (i, layer) in game.strata.iter().enumerate() {
            let top = place(layer.from);
            let seen = game.deepest >= layer.from;
            let bright = if seen { 0.85 } else { 0.34 };
            panel.ground([x, top, 12, tall(i)], self.goods.grounds[i], top, bright);
            panel.veil(x, top + tall(i) - 1, 12, 1, 0, 0.5);
        }
        panel.turf(x, y, 12);
        let (here, bottom) = (place(depth), place(game.deepest));
        panel.veil(x + 4, y + 1, 4, bottom - y - 1, 0x0d0a12, 0.95);
        panel.inset(x, y, 12, sum);
        let mut next = true;
        for layer in &game.strata[1..] {
            let top = place(layer.from);
            let seen = game.deepest >= layer.from;
            let [light, dark] = if seen {
                [0x9dff8a, 0x3fae4a]
            } else {
                [0x6a6472, 0x3c3844]
            };
            let outline = panel.outline();
            panel.rect(x + 14, top - 2, 5, 5, outline);
            panel.rect(x + 15, top - 1, 3, 3, dark);
            panel.rect(x + 15, top - 1, 2, 2, light);
            // The next stop, unless the robot's own depth is in its way.
            if !seen && next {
                next = false;
                let text = format!("{} m", layer.from);
                let end = x + 28 + panel.canvas().width(&text);
                if top - here > 18 && end < room {
                    panel.text(x + 26, top - 4, &text, FAINT);
                }
            }
        }
        if self.goods.options.warnings {
            for depth in self.windows.alerts.depths(game) {
                alarm(panel, x + 6, place(depth) - 4, RED);
            }
        }
        panel.sprite(self.mini, x + 1, here - 3);
        let text = format!("{depth} m");
        if x + 41 + panel.canvas().width(&text) < room {
            panel.pointer_tag(x + 25, here, &text);
        }
    }

    /// Everything the robot carries. A click on a row takes it in hand, or does
    /// something with it in the window that is open. Returns where each item's icon is, and how far
    /// down it reaches.
    fn hold(
        &self,
        panel: &mut Panel<'_>,
        game: &Mine,
        touch: &mut Touch,
        slide: i32,
    ) -> (Vec<Option<[i32; 2]>>, i32) {
        let [width, height] = panel.canvas().size();
        let names = self.goods.options.names;
        let wide = self.hold_width(self.prices);
        let (x, y) = (width - wide - 8 + slide, 8);
        let mut kg = 0;
        let mut parts = Vec::new();
        let mut rows = Vec::new();
        let mut shown = Vec::new();
        let priced = self.prices > 0.5;
        let dump = self.goods.key(Act::Dump).filter(|_| !priced);
        for (i, ((id, item), line)) in game.items.iter().zip(&self.lines).enumerate() {
            kg += item.weight * line.shown;
            parts.push((self.goods.color(id), item.weight * line.shown));
            if line.open <= 0.0 {
                continue;
            }
            let Some(mut row) = self.goods.row(game, id, line, names) else {
                continue;
            };
            let dirt = i == 0;
            row.key = dump.clone().filter(|_| dirt).map(|key| (key, "dump"));
            row.picked = dirt && (line.falls() && !self.windows.is_open() || self.full > 0);
            if priced {
                let worth = game.worth(id).saturating_mul(line.shown);
                let inset = if names { 53 } else { 47 };
                // A long name takes the room of a price, unless there is one.
                let name = panel.canvas().width(&item.kind.label);
                let long = 25 + name + 4 + panel.canvas().width(&row.count);
                if worth > 0 || !names || long <= wide - 14 - inset {
                    row.inset = inset;
                    row.prices = vec![(format!("${}", self.goods.number(worth)), 6)];
                }
            }
            shown.push((i, id));
            rows.push(row);
        }
        let most = rows.iter().map(|row| row.open).fold(0.0, f32::max);
        // A long list closes up where there is little room.
        let mut tall = ROW;
        while tall > ROW - 2 && y + 50 + rows_height(&rows, tall) > height - 2 {
            tall -= 1;
        }
        let h = 43 + rows_height(&rows, tall) + (most * 7.0).round() as i32;
        panel.frame(x, y, wide, h);
        if names {
            panel.text(x + 12, y + 11, "Hold", CREAM);
        }
        let capacity = game.capacity();
        let full = self.full > 0 || kg >= capacity;
        let color = if full { RED } else { CREAM };
        let number = |kg| self.goods.number(kg);
        // The last piece may be a bit too heavy for what room there was.
        let weight = format!("{} / {} kg", number(kg.min(capacity)), number(capacity));
        panel.text_to(x + wide - 12, y + 11, &weight, color);
        panel.bar(x + 10, y + 26, wide - 20, &parts, capacity, full);
        let mut found = vec![None; game.items.len()];
        if !rows.is_empty() {
            let (left, top) = (x + 7, y + 41);
            let at = places(&rows, left, top, tall);
            for ((&(item, id), &at), row) in shown.iter().zip(&at).zip(&mut rows) {
                found[item] = Some(at);
                let open = self.windows.is_open();
                let offer = if open {
                    give(game, &self.goods, id)
                } else {
                    wield(game, id)
                };
                if let Some(offer) = offer {
                    // What goes in the furnace has an edge of gold, and so does
                    // what is in hand.
                    row.mark = if open {
                        !self.windows.sells() && !self.windows.stores() && offer.is_ok()
                    } else {
                        game.item_of(game.held) == Some(id)
                    };
                    row.picked |= touch.take_up([left, at[1] - 1, wide - 14, tall], offer);
                }
            }
            panel.rows(left, top, wide - 14, &rows, tall);
        }
        touch.claims.push([x, y, wide, h]);
        (found, y + h)
    }

    /// What the robot has at hand, along the bottom. `low` is how far down the
    /// hold reaches. Returns where it is when it isn't out of the way, and where it
    /// says something above it: from where to where, and the top of that.
    fn hotbar(
        &self,
        panel: &mut Panel<'_>,
        game: &Mine,
        touch: &mut Touch,
        slide: i32,
        low: i32,
    ) -> ([i32; 4], Vec<[i32; 3]>) {
        let mut said = Vec::new();
        let [width, height] = panel.canvas().size();
        let bar = game.bar();
        let steps: f32 = self.places.iter().map(|place| ease(place.open)).sum();
        let wide = (steps * STEP as f32).round() as i32 - 4 + APART + 18;
        // Clear of a hold that reaches all the way down.
        let hold = width - self.hold_width(self.prices) - 12;
        let x = ((width - wide) / 2).min(hold - wide).max(STRIP_END);
        let y = height - 49 + slide;
        panel.frame(x, y, wide, 44);
        if !self.windows.is_open() {
            touch.claims.push([x, y, wide, 44]);
        }
        let passed = self.labels().or_else(|| self.passed(game));
        let passed = passed.map(|text| (text, true));
        let passed = passed.or_else(|| self.marked(game));
        let calm = passed.is_none() && self.full == 0 && !game.low && !self.windows.is_open();
        let mut at = (x + 9) as f32;
        for (i, place) in self.places.iter().enumerate() {
            if i == TOOLS + 1 {
                let line = at.round() as i32;
                let outline = panel.outline();
                panel.rect(line - 1, y + 9, 1, 26, outline);
                panel.veil(line, y + 9, 1, 26, WHITE, 0.1);
                at += APART as f32;
            }
            if place.open <= 0.0 {
                continue;
            }
            let left = at.round() as i32;
            let (held, ticks) = self.held;
            let hops = held == i && (1..6).contains(&ticks) || (1..5).contains(&place.since);
            let stock = game.stock(i);
            let block = KIT[i].1 == Held::Block;
            let icon = if block {
                self.goods.icon(game.block())
            } else {
                self.goods.in_hand(game, i)
            };
            let at_hand = bar.iter().position(|&index| index == i);
            if let Some(at) = at_hand.filter(|_| game.owns(i) && !self.windows.is_open()) {
                touch.press([left, y + 9, 26, 26], Order::Hand(at));
            }
            let slot = Slot {
                icon: (block || game.owns(i)).then_some(icon),
                number: at_hand.map(|at| (at + 1) % 10),
                picked: game.held == i,
                open: ease(place.open),
                glow: place.glow(),
                hop: i32::from(hops),
                count: stock.map(|stock| self.goods.number(stock)),
                none: stock == Some(0),
            };
            panel.slot(left, y + 9, &slot);
            if game.held == i && ticks < NAMED && calm {
                let name = match KIT[i] {
                    _ if self.precise == (true, true) => "Precise digging".to_owned(),
                    _ if self.precise == (false, true) => "Smart digging".to_owned(),
                    (name, Held::Charge | Held::Belt(_) | Held::Platform) => {
                        format!("{name} ×{}", self.goods.number(place.stock))
                    }
                    (_, Held::Block) => {
                        let (name, pieces) = (label(game, game.block()), game.pieces(game.block()));
                        match game.form() {
                            Form::Block => format!("{name} ×{}", self.goods.number(place.stock)),
                            Form::Wall => format!("{name} wall ×{}", self.goods.number(pieces)),
                            Form::Beam => format!("{name} pillar ×{}", self.goods.number(pieces)),
                        }
                    }
                    (_, Held::Tool) => heads::label(i, game.heads[i]),
                    (name, _) => name.to_owned(),
                };
                // Beside a long hold, too.
                let half = panel.canvas().width(&name) / 2 + 9;
                let most = if low > y - 21 { hold - half } else { width };
                let middle = (left + 13).min(most);
                panel.tag(middle, y - 19, &name);
                said.push([middle - half, middle + half, y - 19]);
            }
            at += STEP as f32 * ease(place.open);
        }
        let open = self.windows.is_open();
        if self.full > 0 && !open {
            let dirt = self.lines.first().is_some_and(|line| line.shown > 0);
            let text = match self.goods.key(Act::Dump).filter(|_| dirt) {
                Some(key) => format!("Hold is full. Press {key} to dump the dirt."),
                None => "Hold is full.".to_owned(),
            };
            panel.warning(width / 2, y - 30, &text);
            said.push(around(panel, width / 2, &text, y - 30));
        } else if game.low && !open {
            let text = "Battery is empty. Slow until it has charged a cell.";
            panel.warning(width / 2, y - 30, text);
            said.push(around(panel, width / 2, text, y - 30));
        } else if !open {
            // The name of what it just took is in the way of a tip.
            let empty = game.held == EMPTY;
            let named = self.held.1 < NAMED && !empty || passed.is_some();
            let wrench = matches!(self.step.0, Some(Step::Wrench | Step::Better));
            let tips = self.goods.options.tips && (!named || wrench);
            if let Some((text, enough)) = &passed {
                let color = if *enough { CREAM } else { GOLD };
                panel.tag_in(x + wide / 2, y - 19, text, color);
                said.push(around(panel, x + wide / 2, text, y - 19));
            }
            let (text, color) = match trouble(game) {
                Some(text) => (Some(text.to_owned()), GOLD),
                None if self.joins > STOPS => {
                    let text = "Let go to join it, or go straight on to cross it";
                    (Some(text.to_owned()), GOLD)
                }
                None if self.strays > STOPS
                    && let Some(key) = self.goods.key(Act::Other) =>
                {
                    (Some(format!("{key} turns a corner here")), GOLD)
                }
                None => (self.tip(game).filter(|_| tips), CREAM),
            };
            // Beside a long hold it takes more lines.
            let room = if low > y - 36 {
                2 * (hold - width / 2)
            } else {
                width - 24
            };
            let lines = text.map_or_else(Vec::new, |text| wrap(panel.canvas(), &text, room));
            let end = if named { y - 22 } else { y - 2 };
            let first = end - 14 * lines.len() as i32;
            for (i, line) in (0..).zip(&lines) {
                panel.text_mid(width / 2, first + 14 * i, line, color);
                said.push(around(panel, width / 2, line, first + 14 * i));
            }
        }
        ([x, y - slide, wide, 44], said)
    }

    /// What the player could do now, if they haven't yet.
    fn tip(&self, game: &Mine) -> Option<String> {
        let (step, ticks) = self.step;
        let [shows, again] = TIP;
        let step = step.filter(|_| ticks % again < shows);
        let step = step.and_then(|step| step.text(game, &self.goods));
        // Down in a hole it takes turns with the way up.
        let rides = game.base.riding.is_some();
        // What only shows once goes first.
        let once = matches!(
            self.step.0,
            Some(
                Step::Node(_)
                    | Step::Blast
                    | Step::Wrench
                    | Step::Better
                    | Step::Lay
                    | Step::Floor
                    | Step::Dry
                    | Step::Load
                    | Step::Split
                    | Step::Hatch
                    | Step::Duct
                    | Step::Precise
                    | Step::SetUp
                    | Step::Pass
            )
        );
        let deep = self.moved < LEARNT && game.depth() > 5 && !rides && !once;
        if deep && (step.is_none() || (self.tick / TURN).is_multiple_of(2)) {
            self.way_up()
        } else {
            step
        }
    }

    /// How to get out of a hole.
    fn way_up(&self) -> Option<String> {
        let jump = self.goods.key(Act::Jump)?;
        Some(format!(
            "Drive into a wall to climb it, or keep {jump} held to fly"
        ))
    }

    /// A new layer, the first time the robot gets there.
    fn news(&self, panel: &mut Panel<'_>, game: &Mine) {
        let (layers, ticks) = self.reached;
        if ticks >= NEWS || layers < 2 {
            return;
        }
        let layer = layers - 1;
        let first = |item: &Item| item.layer == Some(layer);
        let Some((_, item)) = game.items.iter().find(|(_, item)| first(&item.kind)) else {
            return;
        };
        // Down from the top edge, and up again.
        let near = ticks.min(NEWS - ticks) as f32 / 18.0;
        let y = -40 + (54.0 * ease(near)).round() as i32;
        let middle = panel.canvas().size()[0] / 2;
        let depth = format!("{} m", game.strata[layer].from);
        panel.news(
            middle,
            y,
            self.goods.grounds[layer],
            &item.kind.label,
            &depth,
        );
    }

    /// Pieces on their way to the hold.
    fn finds(&self, panel: &mut Panel<'_>, game: &Mine, view: View, places: &[Option<[i32; 2]>]) {
        for flight in &self.flights {
            let Some(to) = places[flight.item] else {
                continue;
            };
            let from = panel.canvas().at(view.to_screen(flight.from));
            let from = [from[0] - 8, from[1] - 8];
            let part = flight.age as f32 / FLIGHT as f32;
            let way = part * ease(part);
            let along = |i: usize| from[i] as f32 + (to[i] - from[i]) as f32 * way;
            let arc = libm::sinf(std::f32::consts::PI * way) * 34.0;
            let (x, y) = (along(0).round() as i32, (along(1) - arc).round() as i32);
            if let Some((id, _)) = game.items.iter().nth(flight.item) {
                panel.sprite(self.goods.icon(id), x, y);
            }
        }
        if let Some((item, count, ticks)) = self.found
            && self.goods.options.pickups
            && let Some((id, _)) = game.items.iter().nth(item)
        {
            let head = game.body.pos - DVec2::new(0.0, OVERHEAD);
            let [x, y] = panel.canvas().at(view.to_screen(head));
            // Over a prompt that is there already.
            let y = match self.near {
                Some((Near::Station(_), _)) if game.base.riding.is_none() => y,
                Some(_) if !self.windows.is_open() => y - 24,
                _ => y,
            };
            let text = format!("+{count} {}", label(game, id));
            let x = x - panel.canvas().width(&text) / 2;
            // It pops up, and drifts off when nothing follows.
            let rise = 4.0 * ease(ticks as f32 / 8.0) + 8.0 * ease((ticks as f32 - 30.0) / 30.0);
            panel.text(x, y - rise as i32, &text, 0xffffff);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxel_core::SimRunner;

    #[test]
    fn a_place_opens_shines_and_closes() {
        let mut game = SimRunner::<Mine>::new(7).unwrap().game;
        let index = KIT.iter().position(|kit| kit.1 == Held::Charge).unwrap();
        let mut place = Place::all(&game)[index];
        assert_eq!((place.open, place.glow()), (0.0, 0.0));
        let charge = game.items.find("charge").unwrap();
        let stack = oxel_inventory::container::Stack::new(charge, 3);
        game.hold.put(&game.items, stack).unwrap();
        let shows = game.bar().contains(&index);
        place.follow(shows, game.stock(index).unwrap());
        assert!(place.open > 0.0 && place.glow() > 0.9);
        for _ in 0..Place::GLOW {
            place.follow(true, 3);
        }
        assert_eq!((place.open, place.glow()), (1.0, 0.0));
        for _ in 0..8 {
            place.follow(false, 0);
        }
        assert_eq!(place.open, 0.0);
    }

    #[test]
    fn a_winch_is_named_where_the_robot_is_at_it() {
        let mut game = SimRunner::<Mine>::new(7).unwrap().game;
        game.base.landing = 0;
        game.base.stations.truncate(1);
        let at = game.base.stations[0].at.offset(30, 2);
        for x in 1..3 {
            for y in 0..35 {
                game.grid.set_front(at.offset(x, y), Kind::AIR);
            }
        }
        game.base.stations.push(Station::winch(at, &game.lengths));
        let foot = game.base.stations[1].foot();
        let high = game.body.half.y;
        // The robot's feet and the car, in tiles below the winch.
        for (feet, car, near, over) in [
            (0.0, 0.0, Some(Near::Station(1)), true),
            (0.0, 20.0, Some(Near::Station(1)), true),
            (20.0, 20.0, Some(Near::Station(1)), false),
            (20.0, 0.0, Some(Near::Shaft(1)), true),
        ] {
            game.body.pos = foot + DVec2::new(0.0, feet - high);
            let lift = game.base.stations[1].lift.as_mut().unwrap();
            (lift.y, lift.prev) = (car, car);
            assert_eq!(Near::of(&game), near, "{feet} {car}");
            let place = sign(&game.base.stations[1], game.body.pos);
            assert_eq!(place.y < foot.y - 5.0, over, "{feet} {car}");
        }
        let lift = game.base.stations[1].lift.as_mut().unwrap();
        lift.to = Some(20.0);
        assert_eq!(Near::of(&game), Some(Near::Coming(1)));
        game.base.riding = Some(1);
        assert_eq!(Near::of(&game), None, "it is on its way");
    }

    #[test]
    fn an_auto_drill_in_hand_says_what_is_wrong() {
        let mut runner = SimRunner::<Mine>::new(7).unwrap();
        let game = &mut runner.game;
        game.base.landing = 0;
        let rig = Held::Machine(Machine::Rig);
        let hand = KIT.iter().position(|kit| kit.1 == rig).unwrap();
        assert_eq!(trouble(game), None, "it holds something else");
        game.held = hand;
        let goes = Some("An auto drill goes on a node");
        assert_eq!(trouble(game), goes);
        let node = game.nodes[0];
        let foot = DVec2::new(node.middle().x - 4.0, f64::from(node.at.y));
        game.body.pos = foot - DVec2::new(0.0, game.body.half.y);
        game.aim = oxel_tiles::Aim::from_offset(node.middle() - game.body.pos);
        assert_eq!(trouble(game), Some("Dig it free first"));
        for x in -6..3 {
            for y in -5..0 {
                game.grid.set_front(node.at.offset(x, y), Kind::AIR);
            }
        }
        assert_eq!(trouble(game), None);
        game.body.pos.x -= 40.0;
        game.aim = oxel_tiles::Aim::from_offset(node.middle() - game.body.pos);
        assert_eq!(trouble(game), Some("Go closer to it"));
        game.body.pos.x += 40.0;
        game.aim = oxel_tiles::Aim::from_offset(node.middle() - game.body.pos);
        let station = Station::new(Machine::Rig, node.seat(), &game.items, &game.recipes);
        game.base.stations.push(station);
        assert_eq!(trouble(game), Some("There is one on it already"));
        assert!(game.drilled(&node));
        game.held = 0;
        // It has a name once the robot has been there.
        runner.step(&oxel_core::InputFrame::default()).unwrap();
        let game = &mut runner.game;
        game.aim = oxel_tiles::Aim::from_offset(node.middle() - game.body.pos);
        assert_eq!(pointed(game), Some(0));
    }
}
