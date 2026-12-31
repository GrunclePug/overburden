//! The rules: a robot, what it holds, and what falls out of the ground.

use std::collections::BTreeMap;

use anyhow::Context as _;
use oxel_core::glam::{DVec2, DVec3};
use oxel_core::{
    Action, Dump, DumpError, Game, GameState, InputFrame, SaveError, SaveFile, SaveKind, Sim,
    Snapshot, SoundEvent, SoundId, TICK_DT,
};
use oxel_inventory::ItemId;
use oxel_inventory::container::Container;
use oxel_tiles::{
    Aim, Body, Cut, Dig, Digs, Edits, Grid, Kind, Legs, Steer, Stride, TilePos, TileSet, Tool,
    first_solid, in_the_way,
};
use ron::value::RawValue;
use serde::{Deserialize, Serialize};

use crate::base::{Base, IMPACT, LANDING, Machine};
use crate::belts::{SPEEDS, Stroke};
use crate::blast::Charge;
use crate::blocks::Form;
use crate::grass::Grass;
use crate::heads::HEADS;
use crate::items::{self, Items, Length, Plan, Recipe};
use crate::map::Seen;
use crate::node::Node;
use crate::research::{self, Perks, Topic};
use crate::setup::Passed;
use crate::stores::{has_room, stow};
use crate::world::{self, SURFACE, Stratum, WIDTH};
use crate::wrench::Part;

/// How far the robot reaches, in tiles.
pub(crate) const REACH: f64 = 5.5;
/// How near a drop has to be to fly to the robot, in tiles.
const PULL: f64 = 4.0;
/// The robot's size in tiles.
const SIZE: DVec2 = DVec2::new(1.25, 2.4);
/// Ticks until a tile that was cut and left alone is whole again.
const HEAL: u64 = 300;
/// The most pieces that lie around. The oldest go first.
const LITTER: usize = 400;
/// How many kilograms the hold took in the first saves.
const CAPACITY: u64 = 500;
/// How many tiles down a shaft daylight still reaches the solar panels.
const DAYLIGHT: usize = 8;

/// How the robot moves at full power with the jets it comes with. Its treads
/// climb bare walls.
const LEGS: Legs = Legs {
    speed: 11.0,
    accel: 90.0,
    air_accel: 55.0,
    jump: 21.0,
    gravity: 62.0,
    fall: 40.0,
    climb: 9.0,
    wall: 6.5,
    thrust: 55.0,
    rise: 13.0,
};
/// The share of the battery that the jets use in a second with an empty hold.
const JETS: f64 = 0.11;
/// How many times as fast the robot goes in a sprint, and the share of the battery
/// that takes in a second.
const SPRINT: f64 = 1.6;
const DASH: f64 = 0.06;
/// The charge that ends low power: one of the battery's ten cells.
const CELL: f64 = 0.1;

/// The sound of the jets, which goes on for as long as they burn. It and the
/// next follow those of [`Noise`] in the sound bank.
pub const BURN: SoundId = SoundId(22);
/// The sound of the treads on a wall.
pub const TREADS: SoundId = SoundId(23);
/// The sound of a furnace at work.
pub const FIRE: SoundId = SoundId(24);
/// The sound of the pod or a post charging the battery.
pub const CHARGE: SoundId = SoundId(25);
/// The sound of the pod falling from the sky.
pub const FALL: SoundId = SoundId(26);
/// The sound of a winch at work.
pub const WINCH: SoundId = SoundId(27);
/// The sound of an auto drill at work.
pub const BORE: SoundId = SoundId(28);
/// The sound of a burning fuse.
pub const HISS: SoundId = SoundId(29);

/// What the player can do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Act {
    /// Roll left.
    Left,
    /// Roll right.
    Right,
    /// Climb up the wall beside the robot. Driving into one does so too.
    Up,
    /// Climb down, or drop through a platform.
    Down,
    /// Jump, higher while held, and then fly. On a wall, kick off it.
    Jump,
    /// Dig with the tool in hand, or place what is in hand instead.
    Dig,
    /// Place a torch under the pointer. With a conveyor, a splitter or a loader in
    /// hand, take those up instead.
    Torch,
    /// Take the pickaxe.
    Pick,
    /// Take the best mining tool: see [`Mine::digger`].
    Drill,
    /// Take the third thing of [`Mine::bar`], the wrench.
    #[serde(alias = "Laser")]
    Third,
    /// Take the next thing in [`KIT`].
    Next,
    /// Take the one before.
    Back,
    /// Take the fourth. What there is to put down comes after the torches.
    #[serde(alias = "Torches")]
    Fourth,
    /// Throw out all the dirt in the hold.
    Dump,
    /// Open the window of the station nearby, or do the main thing in it.
    Use,
    /// Do the other thing in a station's window. Without one, turn the conveyor or
    /// the loader under the pointer or in hand, or make a wall or a pillar of the
    /// bricks in hand.
    Other,
    /// Turn to the next page of a station's window.
    Page,
    /// Take the fifth.
    Fifth,
    /// Take the sixth.
    Sixth,
    /// Take the seventh.
    Seventh,
    /// Take the eighth.
    Eighth,
    /// Take the ninth.
    Ninth,
    /// Take the tenth.
    Tenth,
    /// Dig only what is under the pointer, or whatever is in the way there again:
    /// see [`Base::precise`]. In a window, take all there is: see [`Mine::handful`].
    Precise,
    /// Copy the settings of the loader or the splitter under the pointer, and take
    /// one like it in hand.
    Copy,
    /// Give those settings to what is under the pointer, for as long as it is held.
    Paste,
    /// Take the whole line with the wrench: see [`crate::wrench`]. In a window, take
    /// more at once: see [`Mine::handful`].
    Whole,
    /// Go faster, for some of the battery.
    Sprint,
    /// Open the overview of the mine, or close it.
    Overview,
    /// Hide the interface, or show it again: see [`Mine::is_plain`].
    Hide,
}

/// What takes the things in [`Mine::bar`], from the left.
pub const KEYS: [Act; 10] = [
    Act::Pick,
    Act::Drill,
    Act::Third,
    Act::Fourth,
    Act::Fifth,
    Act::Sixth,
    Act::Seventh,
    Act::Eighth,
    Act::Ninth,
    Act::Tenth,
];

impl Action for Act {
    const ALL: &'static [Self] = &[
        Self::Left,
        Self::Right,
        Self::Up,
        Self::Down,
        Self::Jump,
        Self::Dig,
        Self::Torch,
        Self::Pick,
        Self::Drill,
        Self::Third,
        Self::Next,
        Self::Back,
        Self::Fourth,
        Self::Dump,
        Self::Use,
        Self::Other,
        Self::Page,
        Self::Fifth,
        Self::Sixth,
        Self::Seventh,
        Self::Eighth,
        Self::Ninth,
        Self::Tenth,
        Self::Precise,
        Self::Copy,
        Self::Paste,
        Self::Whole,
        Self::Sprint,
        Self::Overview,
        Self::Hide,
    ];

    fn index(self) -> u32 {
        self as u32
    }
}

/// Something the robot can hold.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Held {
    /// It digs: see [`crate::heads`].
    Tool,
    /// It takes up what was built: see [`crate::wrench`].
    Wrench,
    /// It can be placed and shines.
    Torch,
    /// It can be placed, and blows up.
    Charge,
    /// It is built from an item in the hold.
    Machine(Machine),
    /// It is laid where the pointer goes. This is its grade, as in
    /// [`crate::belts::SPEEDS`].
    Belt(u8),
    /// It goes on a tile of its own or in place of a belt.
    Splitter,
    /// It is drawn from the pod to hatches. See [`crate::hatch`].
    Duct,
    /// It becomes ground again: see [`Mine::block`].
    Block,
    /// It is a wall or a pillar that was made of blocks. Those are what is in hand then.
    Behind(Form),
    /// It is laid in a row to walk on. See [`crate::platform`].
    Platform,
    /// The hand is empty.
    Nothing,
}

impl Held {
    /// Whether two are the same kind of thing, no matter how good.
    pub fn is_like(self, other: Self) -> bool {
        match (self, other) {
            (Self::Belt(_), Self::Belt(_)) => true,
            (Self::Machine(one), Self::Machine(other)) => {
                one == other || one.is_loader() && other.is_loader()
            }
            _ => self == other,
        }
    }
}

/// What the robot has at hand: the tools, weakest first, the wrench, what it can
/// place, and nothing.
pub const KIT: [(&str, Held); 23] = [
    ("Pickaxe", Held::Tool),
    ("Drill", Held::Tool),
    ("Laser", Held::Tool),
    ("Wrench", Held::Wrench),
    ("Torch", Held::Torch),
    ("Block", Held::Block),
    ("Platform", Held::Platform),
    ("Door", Held::Machine(Machine::Door)),
    ("Blasting charge", Held::Charge),
    ("Conveyor", Held::Belt(0)),
    ("Steel conveyor", Held::Belt(1)),
    ("Loader", Held::Machine(Machine::Loader)),
    ("Steel loader", Held::Machine(Machine::SteelLoader)),
    ("Splitter", Held::Splitter),
    ("Hatch", Held::Machine(Machine::Hatch)),
    ("Duct", Held::Duct),
    ("Furnace", Held::Machine(Machine::Furnace)),
    ("Blast furnace", Held::Machine(Machine::BlastFurnace)),
    ("Winch", Held::Machine(Machine::Winch)),
    ("Research station", Held::Machine(Machine::Lab)),
    ("Auto drill", Held::Machine(Machine::Rig)),
    ("Charging post", Held::Machine(Machine::Post)),
    ("Nothing", Held::Nothing),
];

/// An empty hand, in [`KIT`]. It has no place in [`Mine::bar`].
pub const EMPTY: usize = KIT.len() - 1;

/// How many of [`KIT`] are tools.
pub const TOOLS: usize = 3;

/// Something that happened this tick, for sounds and particles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Event {
    /// What happened.
    pub noise: Noise,
    /// Where, in tiles.
    pub at: DVec2,
    /// The tile it happened to.
    pub kind: Kind,
    /// The item it happened to, if any.
    pub item: Option<ItemId>,
}

/// A kind of [`Event`]. Its number is that of the sound it makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Noise {
    /// A tool cut into a tile.
    Hit,
    /// A tile broke.
    Break,
    /// The tool is too weak for the tile.
    TooHard,
    /// The robot picked up a piece.
    Collect,
    /// The robot jumped.
    Jump,
    /// A torch was placed.
    Place,
    /// The robot threw out its dirt.
    Dump,
    /// The battery ran out.
    Empty,
    /// A window opened or turned a page.
    Open,
    /// A window closed.
    Close,
    /// Items moved between the hold and a station.
    Move,
    /// Something was built in the workshop, placed or packed up.
    Build,
    /// A rocket left with goods.
    Launch,
    /// The goods were paid.
    Paid,
    /// The pod hit the ground.
    Land,
    /// A furnace finished a batch.
    Made,
    /// What was asked for can't be done.
    Refuse,
    /// A winch's car stopped where it was going.
    Stop,
    /// A winch got longer.
    Extend,
    /// The research station found something out.
    Study,
    /// A blasting charge went off.
    Blast,
    /// Something needs the player.
    Alarm,
}

/// An item on the ground or on its way to the robot.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Drop {
    /// What it is.
    pub item: ItemId,
    /// Where it is and how it moves.
    pub body: Body,
}

/// The whole game: the ground, the robot in it and what it carries.
pub struct Mine {
    /// The kinds of tile.
    pub tiles: TileSet,
    /// The layers of the ground, from the top down.
    pub strata: Vec<Stratum>,
    /// What there is to carry, lowest tier first.
    pub items: Items,
    /// What a furnace makes, with what is known now.
    pub recipes: Vec<Recipe>,
    pub(crate) all_recipes: Vec<Recipe>,
    /// What the pod's workshop builds.
    pub plans: Vec<Plan>,
    /// How far a winch goes, from the length it comes with.
    pub lengths: Vec<Length>,
    /// What the research station can find out, row by row from the top.
    pub topics: Vec<Topic>,
    /// Which of [`Mine::topics`] are known.
    pub studied: Vec<bool>,
    /// What that gives the robot and its machines.
    pub perks: Perks,
    /// The ground.
    pub grid: Grid,
    /// Where ore never runs out. Only the seed says where, so saves don't.
    pub nodes: Vec<Node>,
    /// Tiles that are cut but not broken yet.
    pub digs: Digs,
    /// The robot.
    pub body: Body,
    /// How the robot is moving.
    pub stride: Stride,
    /// Where the pointer is from the robot.
    pub aim: Aim,
    /// Whether the robot faces left.
    pub left: bool,
    /// What is in hand, as an index into [`KIT`].
    pub held: usize,
    /// Which tools the robot has. They come first in [`KIT`].
    pub tools: [bool; TOOLS],
    /// The head of each, as an index into [`HEADS`].
    pub heads: [usize; TOOLS],
    /// The tile that digging would hit, if any.
    pub target: Option<TilePos>,
    /// Whether the robot is digging at `target`.
    pub digging: bool,
    /// Pieces that lie around or fly to the robot.
    pub drops: Vec<Drop>,
    /// Blasting charges with burning fuses.
    pub charges: Vec<Charge>,
    /// What the robot carries.
    pub hold: Container,
    /// The pod and the machines.
    pub base: Base,
    /// Whether a piece near the robot didn't fit in the hold this tick.
    pub full: bool,
    /// What the wrench in hand would take now, first what the player points at.
    pub marks: Vec<Part>,
    /// Whether [`Act::Whole`] is held.
    pub whole: bool,
    /// Whether [`Act::Precise`] is held.
    pub all: bool,
    /// Whether the robot sprints.
    pub sprints: bool,
    /// Whether the player hid the interface. Saves don't have it, so that nobody comes
    /// back to a game without one.
    pub hidden: bool,
    /// What the player did this tick with the settings of a loader or a splitter.
    pub passed: Option<Passed>,
    /// The deepest it has been, in tiles below the grass.
    pub deepest: i32,
    /// The parts of the world it has seen.
    pub seen: Seen,
    /// How full the battery is, from 0 to 1.
    pub power: f64,
    /// Whether it runs on its RTG alone, until that has charged a cell.
    pub low: bool,
    /// How much money it has.
    pub money: u64,
    /// What happened in the last tick.
    pub events: Vec<Event>,
    pub(crate) torch: Kind,
    pub(crate) dirt: ItemId,
    pub(crate) charge: ItemId,
    /// The conveyors of each grade.
    pub(crate) belts: [ItemId; SPEEDS.len()],
    pub(crate) splitter: ItemId,
    /// And ducts.
    pub(crate) duct: ItemId,
    /// Platforms, in the hold and as a tile.
    pub(crate) platform: (ItemId, Kind),
    /// What the mouse is doing with belts. Saves don't have it.
    pub(crate) stroke: Stroke,
    /// The top left tile of the node that a tool works on, and how far it is with
    /// the next piece. Saves don't have it.
    pub(crate) bite: Option<(TilePos, Cut)>,
    /// For how many ticks the use key has been held down since it built something.
    /// Saves don't have this either.
    pub(crate) pressing: Option<u32>,
    pub(crate) grass: Grass,
    pub(crate) noise: oxel_tiles::Noise,
}

impl Mine {
    /// Whether there is to be nothing but the world in the picture. Windows still show
    /// when they are opened.
    pub fn is_plain(&self) -> bool {
        self.hidden && !self.base.has_window()
    }

    /// The robot's shoulder, where its tool is held.
    pub fn shoulder(&self) -> DVec2 {
        self.body.pos + DVec2::new(0.0, 0.3)
    }

    /// How deep the robot stands, in tiles below the grass.
    pub fn depth(&self) -> i32 {
        let feet = self.body.feet();
        let column = (feet.x.floor() as i32).clamp(0, i32::from(WIDTH) - 1);
        let top = f64::from(world::surface(self.noise, column));
        // Counted from the hill above at first, so that its grass is at 0.
        // Farther down hills stop mattering, and a level tunnel stays level.
        let below = feet.y - top;
        let far = (below / 40.0).clamp(0.0, 1.0);
        let depth = below + (top - f64::from(SURFACE)) * far;
        (depth.round() as i32).max(0)
    }

    /// How many kilograms are in the hold.
    pub fn kg(&self) -> u64 {
        self.hold.weight(&self.items)
    }

    /// How many kilograms the hold takes.
    pub fn capacity(&self) -> u64 {
        self.hold.limit().unwrap_or(u64::MAX)
    }

    /// The share of the battery that the jets use in a second.
    fn burn(&self) -> f64 {
        let load = self.kg() as f64 / self.capacity() as f64;
        JETS * (1.0 + self.perks.load * load) / self.perks.battery
    }

    /// Whether the solar panels charge the battery now.
    pub fn sunned(&self) -> bool {
        if self.perks.solar <= 0.0 {
            return false;
        }
        let head = TilePos::at(self.body.pos - DVec2::new(0.0, self.body.half.y));
        let above = (0..head.y).map(|y| TilePos { x: head.x, y });
        let mut under = 0;
        for pos in above {
            if self.grid.solid(&self.tiles, pos) {
                return false;
            }
            under += usize::from(self.is_walled(pos));
        }
        under <= DAYLIGHT
    }

    pub(crate) fn say(&mut self, noise: Noise, at: DVec2, kind: Kind) {
        self.events.push(Event {
            noise,
            at,
            kind,
            item: None,
        });
    }

    /// Like [`Mine::say`], about an item.
    pub(crate) fn say_item(&mut self, noise: Noise, at: DVec2, item: ItemId) {
        let kind = self.items.get(item).and_then(|item| item.kind.tile);
        self.events.push(Event {
            noise,
            at,
            kind: kind.unwrap_or(Kind::AIR),
            item: Some(item),
        });
    }

    /// The item that a broken tile leaves, if any.
    pub(crate) fn piece(&self, kind: Kind) -> Option<ItemId> {
        let kind = self.grass.piece(kind);
        let mut items = self.items.iter();
        items.find_map(|(id, item)| (item.kind.block == Some(kind)).then_some(id))
    }

    /// Moves the robot and runs its battery.
    fn drive(&mut self, input: &InputFrame<Act>) {
        let held = |act| f64::from(u8::from(input.held(act)));
        let tool = matches!(KIT[self.held].1, Held::Tool);
        // Up and down drive the car it stands in.
        let rides = self.base.riding.is_some();
        self.run_lifts(held(Act::Down) - held(Act::Up));
        let carried = self.carried();
        if rides {
            self.stride.wall = 0;
        }
        let steer = Steer {
            x: held(Act::Right) - held(Act::Left),
            up: input.held(Act::Up) && !rides,
            // Whoever rides goes down through platforms with the car.
            down: if rides {
                carried
            } else {
                input.held(Act::Down)
            },
            jump: input.pressed(Act::Jump) && !carried,
            hold: input.held(Act::Jump),
            // Who digs into a wall wants to go through it.
            grip: !rides && !(tool && input.held(Act::Dig)),
            thrust: input.held(Act::Jump) && !self.low,
        };
        let perks = self.perks;
        let mut legs = Legs {
            thrust: perks.thrust,
            rise: perks.rise,
            ..LEGS
        };
        if self.low {
            legs.speed *= perks.limp;
            legs.wall *= perks.limp;
        }
        let dash = input.held(Act::Sprint) && !self.low && !rides && !self.base.has_window();
        if dash {
            legs.speed *= SPRINT;
            legs.wall *= SPRINT;
        }
        let jumped = self.stride.walk(
            &mut self.body,
            &legs,
            steer,
            &self.grid,
            &self.tiles,
            TICK_DT,
        );
        self.board();
        if jumped {
            self.say(Noise::Jump, self.body.feet(), Kind::AIR);
        }
        // Only the treads take more for it. A jump just keeps its speed.
        let rolls = match self.stride.wall {
            0 => self.body.grounded && steer.x != 0.0 && self.body.vel.x != 0.0,
            _ => self.body.vel.y != 0.0,
        };
        self.sprints = dash && rolls;
        let mut used = if self.stride.flying { self.burn() } else { 0.0 };
        if self.sprints {
            used += DASH / perks.battery;
        }
        let sun = if self.sunned() { perks.solar } else { 0.0 };
        self.power = (self.power + (perks.rtg + sun - used) * TICK_DT).clamp(0.0, 1.0);
        if self.power <= 0.0 && !self.low {
            self.low = true;
            self.say(Noise::Empty, self.body.pos, Kind::AIR);
        }
        self.low &= self.power < CELL;
    }

    /// The tile the pointer is on, if the robot reaches it.
    fn pointed(&self) -> Option<TilePos> {
        let to = self.body.pos + self.aim.offset();
        (to.distance(self.shoulder()) <= REACH).then(|| TilePos::at(to))
    }

    /// Whether nothing is before one of the sides of a tile.
    pub(crate) fn sees(&self, from: DVec2, pos: TilePos) -> bool {
        [(0, -1), (-1, 0), (1, 0), (0, 1)].iter().any(|&(dx, dy)| {
            let side = pos.center() + DVec2::new(f64::from(dx), f64::from(dy)) * 0.51;
            !self.grid.solid(&self.tiles, pos.offset(dx, dy))
                && first_solid(&self.grid, &self.tiles, from, side).is_none_or(|hit| hit == pos)
        })
    }

    /// What digging would hit: the tile under the pointer if the robot sees any
    /// of it, or else whatever keeps the robot from going that way.
    fn reach(&self) -> Option<TilePos> {
        let from = self.shoulder();
        let way = (self.body.pos + self.aim.offset() - from).clamp_length_max(REACH);
        let first = first_solid(&self.grid, &self.tiles, from, from + way);
        let next = in_the_way(&self.grid, &self.tiles, &self.body, way);
        let Some(pos) = self.face().or_else(|| self.pointed()) else {
            return next.or(first);
        };
        let seen = first.is_none_or(|hit| hit == pos) || self.sees(from, pos);
        let front = self.grid.get(pos).map_or(Kind::AIR, |cell| cell.front);
        let part = front != Kind::AIR && !self.has_platform(pos);
        if part && (seen || !self.grid.solid(&self.tiles, pos)) {
            return Some(pos);
        }
        if seen && way.x.abs() > self.body.half.x {
            // The ground it stands on is not in the way of an open spot beside it.
            let feet = TilePos::at(self.body.feet() - DVec2::new(0.0, 0.01));
            return next.filter(|pos| pos.y <= feet.y);
        }
        next.or(first)
    }

    /// The tile under the pointer that a tool digs alone, if that is what the
    /// player wants and the robot reaches it. What is before it doesn't matter.
    pub fn precise_spot(&self) -> Option<TilePos> {
        let tool = matches!(KIT[self.held].1, Held::Tool);
        self.pointed().filter(|_| tool && self.base.precise)
    }

    /// The tile that the tool in hand works on.
    fn aim_tool(&self) -> Option<TilePos> {
        if !self.base.precise {
            return self.reach();
        }
        let there = |pos: &TilePos| {
            let cell = self.grid.get(*pos);
            cell.is_some_and(|cell| cell.front != Kind::AIR) && !self.has_platform(*pos)
        };
        self.precise_spot().filter(there)
    }

    fn dig(&mut self, tool: Tool, tick: u64) {
        let Some(pos) = self.target else {
            return;
        };
        if let Some(node) = self.node_at(pos).copied() {
            self.gnaw(node, pos, tick);
            return;
        }
        let kind = self.grid.get(pos).map_or(Kind::AIR, |cell| cell.front);
        if self.holds_up(pos) {
            if tick.is_multiple_of(9) {
                self.say(Noise::TooHard, pos.center(), kind);
            }
            return;
        }
        let done = self
            .digs
            .dig(&mut self.grid, &self.tiles, pos, tool, TICK_DT, tick);
        let beat = tick.is_multiple_of(9);
        match done {
            Dig::Broke(kind) => {
                self.say(Noise::Break, pos.center(), kind);
                if let Some(item) = self.piece(kind) {
                    self.throw(item, pos, tick);
                }
            }
            Dig::Cut(_) if beat => self.say(Noise::Hit, pos.center(), kind),
            Dig::TooHard if beat => self.say(Noise::TooHard, pos.center(), kind),
            _ => {}
        }
    }

    /// Throws a piece out of the middle of a tile.
    pub(crate) fn throw(&mut self, item: ItemId, pos: TilePos, tick: u64) {
        let mut body = Body::standing(pos.center(), DVec2::splat(0.5));
        // Each tile throws its piece its own way.
        let throw = oxel_tiles::Noise::new(tick).unit(pos.x, pos.y) - 0.5;
        body.vel = DVec2::new(throw * 8.0, -6.0);
        self.drops.push(Drop { item, body });
    }

    /// Where a torch would go: the tile under the pointer, if it is
    /// free and there is something to hang it on.
    pub fn spot(&self) -> Option<TilePos> {
        self.pointed().filter(|&pos| self.hangs(pos))
    }

    fn place(&mut self, kind: Kind) {
        if let Some(pos) = self.spot() {
            self.grid.set_front(pos, kind);
            self.say(Noise::Place, pos.center(), kind);
        }
    }

    /// Throws out the dirt, for good.
    fn dump_dirt(&mut self) {
        let count = self.hold.count(self.dirt);
        if count > 0 && self.hold.take(self.dirt, count).is_ok() {
            self.say_item(Noise::Dump, self.body.pos, self.dirt);
        }
    }

    fn collect(&mut self) {
        let to = self.body.pos;
        self.full = false;
        let mut drops = std::mem::take(&mut self.drops);
        drops.retain_mut(|drop| {
            let way = to - drop.body.pos;
            let far = way.length();
            let near = far < PULL;
            // What doesn't fit stays on the ground until it does.
            let fits = has_room(&self.hold, &self.items, drop.item);
            self.full |= near && !fits;
            if fits && far < 0.9 && stow(&mut self.hold, &self.items, drop.item) {
                self.say_item(Noise::Collect, drop.body.pos, drop.item);
                return false;
            }
            if fits && near {
                // Pulled pieces fly straight through the ground.
                drop.body.vel = drop.body.vel.lerp(way / far * 22.0, 0.25);
                drop.body.prev = drop.body.pos;
                drop.body.pos += drop.body.vel * TICK_DT;
            } else {
                drop.body.vel.y = (drop.body.vel.y + 40.0 * TICK_DT).min(30.0);
                drop.body.vel.x *= if drop.body.grounded { 0.8 } else { 0.99 };
                drop.body.step(&self.grid, &self.tiles, TICK_DT, false);
            }
            true
        });
        let old = drops.len().saturating_sub(LITTER);
        drops.drain(..old);
        self.drops = drops;
    }
}

/// A saved value from its text.
fn raw(text: &str) -> Box<RawValue> {
    RawValue::from_boxed_ron(text.into()).expect("the text is a list, a word or a string")
}

impl Game for Mine {
    type Action = Act;
    type Chunk = ();

    fn chunk_source() -> Box<dyn oxel_chunks::CubeSource<()>> {
        Box::new(oxel_chunks::Empty)
    }

    fn new(sim: &mut Sim, _: &oxel_chunks::View<'_, ()>) -> anyhow::Result<Self> {
        let tiles = world::tiles()?;
        let (grid, nodes) = world::generate(&tiles, sim.seed())?;
        let strata = world::strata(&tiles)?;
        let noise = oxel_tiles::Noise::new(sim.seed());
        let x = i32::from(WIDTH) / 2;
        let top = world::surface(noise, x);
        let feet = DVec2::new(f64::from(x), f64::from(top) - 3.0);
        let items = items::items(&tiles, &strata)?;
        let recipes = items::recipes(&items)?;
        let plans = items::plans(&items)?;
        let topics = research::topics(&items, &recipes, &plans)?;
        let mut game = Self {
            torch: world::kind(&tiles, "torch")?,
            grass: Grass::new(&tiles)?,
            dirt: items::item(&items, "dirt")?,
            charge: items::item(&items, "charge")?,
            belts: [
                items::item(&items, "belt")?,
                items::item(&items, "steel_belt")?,
            ],
            splitter: items::item(&items, "splitter")?,
            duct: items::item(&items, "duct")?,
            platform: (
                items::item(&items, "stone_platform")?,
                world::kind(&tiles, "stone_platform")?,
            ),
            stroke: Stroke::None,
            bite: None,
            pressing: None,
            plans,
            lengths: items::lengths(&items)?,
            base: Base::default(),
            recipes: Vec::new(),
            all_recipes: recipes,
            studied: vec![false; topics.len()],
            topics,
            perks: Perks::default(),
            items,
            strata,
            noise,
            grid,
            nodes,
            tiles,
            digs: Digs::default(),
            body: Body::standing(feet, SIZE),
            stride: Stride::default(),
            aim: Aim { x: 32, y: 0 },
            left: false,
            held: 0,
            tools: [true, false, false],
            heads: [0; TOOLS],
            target: None,
            digging: false,
            drops: Vec::new(),
            charges: Vec::new(),
            hold: Container::loose(Some(CAPACITY)),
            full: false,
            marks: Vec::new(),
            whole: false,
            all: false,
            sprints: false,
            hidden: false,
            passed: None,
            deepest: 0,
            seen: Seen::default(),
            power: 1.0,
            low: false,
            money: 0,
            events: Vec::new(),
        };
        game.apply();
        game.put_pod(LANDING);
        Ok(game)
    }

    fn tick(
        &mut self,
        sim: &mut Sim,
        _: &oxel_chunks::View<'_, ()>,
        input: &InputFrame<Act>,
    ) -> anyhow::Result<()> {
        self.events.clear();
        self.passed = None;
        self.aim.turn(input.look);
        if self.land() {
            self.seen.look(TilePos::at(self.body.pos));
            return Ok(());
        }
        if let Some(at) = KEYS.into_iter().position(|act| input.pressed(act)) {
            self.take_in_hand(at);
        }
        for (act, back) in [(Act::Next, false), (Act::Back, true)] {
            if input.pressed(act) {
                let mut bar = self.bar();
                bar.retain(|&index| self.owns(index));
                let at = bar.iter().position(|&index| index == self.held);
                let last = bar.len() - 1;
                self.held = bar[match at {
                    Some(at) => (at + if back { last } else { 1 }) % bar.len(),
                    None if back => last,
                    None => 0,
                }];
            }
        }
        if (1..TOOLS).contains(&self.held) {
            // A better one takes its place.
            self.held = self.digger();
        }
        let stays = matches!(KIT[self.held].1, Held::Block | Held::Nothing);
        if !self.owns(self.held) && !stays {
            // The last one was put down. Blocks stay in hand, or else a tool would
            // dig up what they built.
            self.held = (0..TOOLS).rev().find(|&i| self.owns(i)).unwrap_or(0);
        }
        if input.pressed(Act::Precise) && !self.base.has_window() {
            self.base.precise = !self.base.precise;
            self.say(Noise::Move, self.body.pos, Kind::AIR);
        }
        if input.pressed(Act::Page) && !self.base.has_window() {
            self.base.unlabelled = !self.base.unlabelled;
            self.say(Noise::Move, self.body.pos, Kind::AIR);
        }
        if input.pressed(Act::Hide) && !self.base.has_window() {
            self.hidden = !self.hidden;
            self.say(Noise::Move, self.body.pos, Kind::AIR);
        }
        self.drive(input);
        self.left = self.aim.x < 0;
        self.deepest = self.deepest.max(self.depth());
        self.seen.look(TilePos::at(self.body.pos));
        self.target = None;
        self.digging = false;
        let busy = self.work_belts(input);
        match KIT[self.held].1 {
            Held::Tool if busy => {}
            Held::Tool => {
                self.target = self.aim_tool();
                self.digging = input.held(Act::Dig) && self.target.is_some();
                if let Some(tool) = self.tool(self.held).filter(|_| self.digging) {
                    self.dig(tool, sim.tick.0);
                }
            }
            Held::Wrench => self.work_wrench(input),
            Held::Torch if input.pressed(Act::Dig) => self.place(self.torch),
            Held::Charge if input.pressed(Act::Dig) => self.light(),
            Held::Block => self.place_blocks(input),
            Held::Torch
            | Held::Charge
            | Held::Belt(_)
            | Held::Splitter
            | Held::Duct
            | Held::Platform
            | Held::Behind(_)
            | Held::Nothing => {}
            Held::Machine(machine) if input.pressed(Act::Dig) && self.stroke == Stroke::None => {
                self.erect(machine);
            }
            Held::Machine(_) => {}
        }
        self.digs.heal(sim.tick.0, HEAL);
        let fresh = |(_, cut): &(TilePos, Cut)| sim.tick.0.saturating_sub(cut.tick) < HEAL;
        self.bite = self.bite.filter(fresh);
        // With a wall in hand that button takes walls off.
        let clears = KIT[self.held].1 == Held::Block && self.form().is_behind();
        if input.pressed(Act::Torch) && !busy && !clears && self.held != EMPTY {
            self.place(self.torch);
        }
        if input.pressed(Act::Dump) {
            self.dump_dirt();
        }
        self.set_up(input);
        self.desk(input);
        self.run_base();
        self.run_charges(sim.tick.0);
        self.collect();
        self.whole = input.held(Act::Whole);
        self.all = input.held(Act::Precise);
        self.mark(input);
        self.grass.grow(&mut self.grid, &self.tiles, &mut sim.rng);
        Ok(())
    }

    fn extract(&self, _: &Sim, out: &mut Snapshot) {
        // Sounds are heard from a little in front of the robot, with up as +Y.
        let place = |at: DVec2| DVec3::new(at.x, -at.y, 0.0);
        out.camera.pos = place(self.body.pos) + DVec3::Z * 4.0;
        for event in &self.events {
            let sound = SoundId(event.noise as u32);
            out.sounds.push(SoundEvent::at(sound, place(event.at)));
        }
        let rolls = self.stride.wall != 0 && self.body.vel.y != 0.0;
        let falls = self.base.landing > IMPACT;
        for (sound, on) in [
            (BURN, self.stride.flying),
            (TREADS, rolls || self.sprints),
            (CHARGE, self.base.charging),
            (FALL, falls),
        ] {
            if on {
                let here = place(self.body.feet());
                out.ambience.push(SoundEvent::at(sound, here));
            }
        }
        for station in &self.base.stations {
            let runs = station.lift.is_some_and(|lift| lift.vel != 0.0);
            if let Some(car) = station.car(1.0).filter(|_| runs) {
                out.ambience.push(SoundEvent::at(WINCH, place(car)));
            }
        }
        for station in self.base.stations.iter().filter(|station| station.works()) {
            let sound = match station.machine {
                Machine::Rig => BORE,
                // The robot hears itself charge.
                Machine::Post => continue,
                _ => FIRE,
            };
            let here = place(station.middle());
            out.ambience.push(SoundEvent::at(sound, here));
        }
        for charge in &self.charges {
            let here = place(charge.at.center());
            out.ambience.push(SoundEvent::at(HISS, here));
        }
    }

    const SAVES: Option<SaveKind> = Some(SaveKind {
        game: "overburden",
        version: 7,
    });

    fn save(&self, _: &Sim, out: &mut GameState) -> Result<(), SaveError> {
        // Kinds are numbers that change when a tile is added to `tiles.ron`,
        // so their names come along.
        let names: Vec<&str> = self.tiles.iter().map(|(_, def)| &*def.name).collect();
        out.put("tiles", &names)?;
        // So do those of the items.
        let names: Vec<&str> = self.items.iter().map(|(_, item)| &*item.name).collect();
        out.put("items", &names)?;
        out.put("edits", &self.grid.edits())?;
        out.put("digs", &self.digs)?;
        out.put("body", &self.body)?;
        out.put("stride", &self.stride)?;
        out.put("aim", &self.aim)?;
        out.put("left", &self.left)?;
        out.put("held", KIT[self.held].0)?;
        let owned = |&index: &usize| self.owns(index);
        let tools = (0..TOOLS).filter(owned).map(|index| KIT[index].0);
        out.put("tools", &tools.collect::<Vec<_>>())?;
        let heads = HEADS.iter().zip(self.heads);
        let heads = heads.map(|(heads, head)| heads[head].name);
        out.put("heads", &heads.collect::<Vec<_>>())?;
        out.put("drops", &self.drops)?;
        out.put("charges", &self.charges)?;
        let known = self.topics.iter().zip(&self.studied);
        let known = known.filter(|(_, known)| **known);
        let names: Vec<&str> = known.map(|(topic, _)| &*topic.name).collect();
        out.put("studied", &names)?;
        out.put("hold", &self.hold)?;
        out.put("base", &self.base)?;
        out.put("deepest", &self.deepest)?;
        out.put("seen", &self.seen.rows())?;
        out.put("power", &self.power)?;
        out.put("low", &self.low)?;
        out.put("money", &self.money)
    }

    fn load(
        sim: &mut Sim,
        chunks: &oxel_chunks::View<'_, ()>,
        state: &GameState,
    ) -> anyhow::Result<Self> {
        let mut game = Self::new(sim, chunks)?;
        let names: Vec<String> = state.get("tiles")?;
        let now = |kind: Kind| {
            let name = names.get(usize::from(kind.0));
            let name = name.with_context(|| format!("the save has no tile {}", kind.0))?;
            world::kind(&game.tiles, name)
        };
        let mut edits: Edits = state.get("edits")?;
        for run in &mut edits.0 {
            run.cell.front = now(run.cell.front)?;
            run.cell.back = now(run.cell.back)?;
        }
        game.grid.apply(&game.tiles, &edits)?;
        game.digs = state.get("digs")?;
        game.body = state.get("body")?;
        game.stride = state.get("stride")?;
        game.aim = state.get("aim")?;
        game.left = state.get("left")?;
        let held: String = state.get("held")?;
        let tools: Vec<String> = state.get("tools")?;
        game.tools = std::array::from_fn(|index| tools.iter().any(|name| name == KIT[index].0));
        let heads: Vec<String> = state.get("heads")?;
        for (index, name) in heads.iter().enumerate().take(TOOLS) {
            let mut all = HEADS[index].iter();
            game.heads[index] = all.position(|head| head.name == name).unwrap_or(0);
        }
        game.held = KIT.iter().position(|(name, _)| *name == held).unwrap_or(0);
        game.drops = state.get("drops")?;
        game.charges = state.get("charges")?;
        let names: Vec<String> = state.get("items")?;
        let item = |id: ItemId| game.items.find(names.get(id.0 as usize)?);
        game.drops.retain_mut(|drop| {
            let now = item(drop.item);
            drop.item = now.unwrap_or(drop.item);
            now.is_some()
        });
        game.hold = state.get("hold")?;
        game.hold.renumber(item);
        game.base = state.get("base")?;
        for station in &mut game.base.stations {
            station.store.renumber(item);
            station.melt.renumber(item);
            station.outlet.renumber(item);
            station.last = station.last.and_then(item);
            if station.machine.is_loader() {
                station.set_filter(station.filter());
            }
        }
        game.base.belts.renumber(item);
        game.base.flow.renumber(item);
        for sides in game.base.sorts.values_mut() {
            for side in sides {
                side.only.renumber(item);
            }
        }
        if let Some(copied) = &mut game.base.clip {
            copied.renumber(item);
        }
        game.base.block = game.base.block.and_then(item);
        let spare = std::mem::take(&mut game.base.spare).into_iter();
        game.base.spare = spare.filter_map(|(id, n)| Some((item(id)?, n))).collect();
        let had = std::mem::take(&mut game.base.had).into_iter();
        game.base.had = had.filter_map(item).collect();
        if game.base.had.is_empty() {
            // Older saves only know what the machines made and used.
            let flow = &game.base.flow;
            let ids = game.items.iter().map(|(id, _)| id);
            let had = ids.filter(|&id| flow.total(id) != [0, 0]);
            game.base.had = had.collect();
        }
        let keeps = std::mem::take(&mut game.base.keeps);
        let keeps = keeps.into_iter();
        game.base.keeps = keeps.filter_map(|(id, n)| Some((item(id)?, n))).collect();
        let stops = std::mem::take(&mut game.base.stops).into_iter();
        game.base.stops = stops.filter_map(|(id, n)| Some((item(id)?, n))).collect();
        if let Some(pod) = game.base.stations.first_mut() {
            // It had a limit once.
            pod.store.set_limit(None);
        }
        game.settle_nodes(&edits)?;
        let mut stations = std::mem::take(&mut game.base.stations);
        for station in &mut stations {
            game.refit(station);
        }
        game.base.stations = stations;
        game.gather_rigs();
        game.join();
        game.spell_out();
        let names: Vec<String> = state.get("studied")?;
        let known = |topic: &Topic| names.contains(&topic.name);
        game.studied = game.topics.iter().map(known).collect();
        game.apply();
        game.deepest = state.get("deepest")?;
        game.seen = Seen::from_rows(&state.get::<Vec<String>>("seen")?)?;
        game.power = state.get("power")?;
        game.low = state.get("low")?;
        game.money = state.get("money")?;
        if game.base.stations.is_empty() {
            game.put_pod(0);
            game.step_out();
        }
        Ok(game)
    }

    fn migrate(save: &mut SaveFile) -> Result<(), SaveError> {
        if save.version == 1 {
            // It had ladders, which leave open space, and no low power. What
            // was in hand was a number.
            for (name, value) in &mut save.state {
                let text = value.get_ron();
                let new = match name.as_str() {
                    "tiles" => text.replace("\"ladder\"", "\"air\""),
                    "held" => {
                        let names = ["Pickaxe", "Drill", "Laser", "Pickaxe", "Torch"];
                        let at = text.trim().parse::<usize>().unwrap_or(0);
                        format!("{:?}", names.get(at).unwrap_or(&names[0]))
                    }
                    _ => continue,
                };
                *value = raw(&new);
            }
            save.state.push(("low".to_owned(), raw("false")));
            save.version = 2;
        }
        if save.version == 2 {
            // It had no pod, and counted pieces by their kind of tile. Those
            // had the names that the items have now.
            let mut items = raw("[]");
            for (name, value) in &mut save.state {
                match name.as_str() {
                    "tiles" => items.clone_from(value),
                    "drops" => *value = raw(&value.get_ron().replace("kind:", "item:")),
                    "hold" => {
                        let old: BTreeMap<ItemId, u64> =
                            ron::from_str(value.get_ron()).map_err(|source| {
                                SaveError::Deserialize {
                                    name: name.clone(),
                                    source: Box::new(source),
                                }
                            })?;
                        let slot = |(ItemId(item), count)| {
                            format!("(stack: Some((item: ({item}), count: {count}))),")
                        };
                        let slots: String = old.into_iter().map(slot).collect();
                        *value = raw(&format!(
                            "(slots: [{slots}], loose: true, limit: Some({CAPACITY}))"
                        ));
                    }
                    _ => {}
                }
            }
            save.state.push(("items".to_owned(), items));
            save.state.push(("base".to_owned(), raw("()")));
            // Every tool came for free.
            let tools = "[\"Pickaxe\", \"Drill\", \"Laser\"]";
            save.state.push(("tools".to_owned(), raw(tools)));
            save.version = 3;
        }
        if save.version == 3 {
            // It had no winches, which is as good as having built none.
            save.version = 4;
        }
        if save.version == 4 {
            // It had neither research nor blasting charges.
            for name in ["studied", "charges"] {
                save.state.push((name.to_owned(), raw("[]")));
            }
            save.version = 5;
        }
        if save.version == 5 {
            // Its auto drills filled conveyors without a loader.
            let base = save.state.iter_mut().find(|(name, _)| name == "base");
            if let Some((name, value)) = base {
                let mut base: Base =
                    ron::from_str(value.get_ron()).map_err(|source| SaveError::Deserialize {
                        name: name.clone(),
                        source: Box::new(source),
                    })?;
                base.add_loaders();
                let text = ron::to_string(&base).map_err(|source| SaveError::Serialize {
                    name: name.clone(),
                    source,
                })?;
                *value = raw(&text);
            }
            save.version = 6;
        }
        if save.version == 6 {
            // Its tools had no other heads than those they come with.
            save.state.push(("heads".to_owned(), raw("[]")));
            save.version = 7;
            return Ok(());
        }
        Err(SaveError::NoMigration {
            game: save.game.clone(),
            found: save.version,
            supported: 7,
        })
    }

    fn dump(&self, _: &Sim, out: &mut Dump) -> Result<(), DumpError> {
        out.resource("body", &self.body)?;
        out.resource("stride", &self.stride)?;
        out.resource("aim", &self.aim)?;
        out.resource("power", &self.power)?;
        out.resource("held", &self.held)?;
        out.resource("heads", &self.heads)?;
        out.resource("hold", &self.hold)?;
        out.resource("money", &self.money)?;
        out.resource("base", &self.base)?;
        out.resource("studied", &self.studied)?;
        out.resource("charges", &self.charges)?;
        out.resource("deepest", &self.deepest)?;
        out.resource("drops", &self.drops)?;
        out.resource("digs", &self.digs)?;
        out.resource("edits", &self.grid.edits())
    }
}
