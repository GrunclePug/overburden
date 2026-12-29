//! The rules: a robot, what it holds, and what falls out of the ground.

use std::collections::BTreeMap;

use anyhow::{Context as _, ensure};
use oxel_core::glam::{DVec2, DVec3};
use oxel_core::{
    Action, Dump, DumpError, Game, GameState, InputFrame, SaveError, SaveKind, Sim, Snapshot,
    SoundEvent, SoundId, TICK_DT,
};
use oxel_tiles::{
    Aim, Body, Dig, Digs, Edits, Grid, Kind, Legs, Shape, Steer, Stride, TilePos, TileSet, Tool,
    first_solid, in_the_way,
};
use serde::{Deserialize, Serialize};

use crate::grass::Grass;
use crate::items::{self, Item};
use crate::map::Seen;
use crate::world::{self, SURFACE, Stratum, WIDTH};

/// How far the robot reaches, in tiles.
const REACH: f64 = 5.5;
/// How near a drop has to be to fly to the robot, in tiles.
const PULL: f64 = 4.0;
/// The robot's size in tiles.
const SIZE: DVec2 = DVec2::new(1.25, 2.4);
/// Ticks until a tile that was cut and left alone is whole again.
const HEAL: u64 = 300;
/// The most pieces that lie around. The oldest go first.
const LITTER: usize = 400;
/// How many kilograms the hold takes.
const CAPACITY: u32 = 500;

/// What the player can do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Act {
    /// Roll left.
    Left,
    /// Roll right.
    Right,
    /// Climb up.
    Up,
    /// Climb down, or drop through a platform.
    Down,
    /// Jump; higher while held.
    Jump,
    /// Dig with the tool in hand, or place what is in hand instead.
    Dig,
    /// Place a ladder under the pointer.
    Ladder,
    /// Place a torch under the pointer.
    Torch,
    /// Take the pickaxe.
    Pick,
    /// Take the drill.
    Drill,
    /// Take the laser.
    Laser,
    /// Take the next thing in [`KIT`].
    Next,
    /// Take the one before.
    Back,
    /// Take the ladders.
    Ladders,
    /// Take the torches.
    Torches,
    /// Throw out all the dirt in the hold.
    Dump,
}

impl Action for Act {
    const ALL: &'static [Self] = &[
        Self::Left,
        Self::Right,
        Self::Up,
        Self::Down,
        Self::Jump,
        Self::Dig,
        Self::Ladder,
        Self::Torch,
        Self::Pick,
        Self::Drill,
        Self::Laser,
        Self::Next,
        Self::Back,
        Self::Ladders,
        Self::Torches,
        Self::Dump,
    ];

    fn index(self) -> u32 {
        self as u32
    }
}

/// Something the robot can hold.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Held {
    /// It digs.
    Tool(Tool),
    /// It can be placed.
    Ladder,
    /// It can be placed and shines.
    Torch,
}

const fn tool(power: f64, tier: u32) -> Held {
    Held::Tool(Tool {
        power,
        tier,
        weak: 0.2,
    })
}

/// What the robot has at hand: the tools, weakest first, and what it can place.
pub const KIT: [(&str, Held); 5] = [
    ("Pickaxe", tool(3.0, 0)),
    ("Drill", tool(16.0, 1)),
    ("Laser", tool(160.0, 2)),
    ("Ladder", Held::Ladder),
    ("Torch", Held::Torch),
];

/// Something that happened this tick, for sounds and particles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Event {
    /// What happened.
    pub noise: Noise,
    /// Where, in tiles.
    pub at: DVec2,
    /// The tile it happened to.
    pub kind: Kind,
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
    /// A ladder or torch was placed.
    Place,
    /// The robot threw out its dirt.
    Dump,
}

/// A piece of a tile on its way to the robot.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Drop {
    /// What it is a piece of.
    pub kind: Kind,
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
    pub items: Vec<Item>,
    /// The ground.
    pub grid: Grid,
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
    /// The tile that digging would hit, if any.
    pub target: Option<TilePos>,
    /// Whether the robot is digging at `target`.
    pub digging: bool,
    /// Pieces that lie around or fly to the robot.
    pub drops: Vec<Drop>,
    /// How many pieces of each kind are in the hold.
    pub hold: BTreeMap<Kind, u32>,
    /// Whether a piece near the robot didn't fit in the hold this tick.
    pub full: bool,
    /// The deepest it has been, in tiles below the grass.
    pub deepest: i32,
    /// The parts of the world it has seen.
    pub seen: Seen,
    /// How full the battery is, from 0 to 1.
    pub power: f64,
    /// How much money it has.
    pub money: u32,
    /// What happened in the last tick.
    pub events: Vec<Event>,
    ladder: Kind,
    torch: Kind,
    grass: Grass,
    noise: oxel_tiles::Noise,
}

impl Mine {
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
    pub fn kg(&self) -> u32 {
        let kg = |item: &Item| item.kg * self.hold.get(&item.kind).copied().unwrap_or(0);
        self.items.iter().map(kg).sum()
    }

    /// How many kilograms the hold takes.
    pub fn capacity(&self) -> u32 {
        CAPACITY
    }

    fn say(&mut self, noise: Noise, at: DVec2, kind: Kind) {
        self.events.push(Event { noise, at, kind });
    }

    /// The tile the pointer is on, if the robot reaches it.
    fn pointed(&self) -> Option<TilePos> {
        let to = self.body.pos + self.aim.offset();
        (to.distance(self.shoulder()) <= REACH).then(|| TilePos::at(to))
    }

    /// What digging would hit: the tile under the pointer if nothing is before
    /// it, or else whatever keeps the robot from going that way.
    fn reach(&self) -> Option<TilePos> {
        let from = self.shoulder();
        let way = (self.body.pos + self.aim.offset() - from).clamp_length_max(REACH);
        let first = first_solid(&self.grid, &self.tiles, from, from + way);
        if let Some(pos) = self.pointed()
            && let Some(cell) = self.grid.get(pos)
            && cell.front != Kind::AIR
            && (first == Some(pos) || !self.grid.solid(&self.tiles, pos))
        {
            return Some(pos);
        }
        in_the_way(&self.grid, &self.tiles, &self.body, way).or(first)
    }

    fn dig(&mut self, tool: Tool, tick: u64) {
        let Some(pos) = self.target else {
            return;
        };
        let kind = self.grid.get(pos).map_or(Kind::AIR, |cell| cell.front);
        let done = self
            .digs
            .dig(&mut self.grid, &self.tiles, pos, tool, TICK_DT, tick);
        let beat = tick.is_multiple_of(9);
        match done {
            Dig::Broke(kind) => {
                self.say(Noise::Break, pos.center(), kind);
                if kind != self.ladder && kind != self.torch {
                    let mut body = Body::standing(pos.center(), DVec2::splat(0.5));
                    // Each tile throws its piece its own way.
                    let throw = oxel_tiles::Noise::new(tick).unit(pos.x, pos.y) - 0.5;
                    body.vel = DVec2::new(throw * 8.0, -6.0);
                    let kind = self.grass.piece(kind);
                    self.drops.push(Drop { kind, body });
                }
            }
            Dig::Cut(_) if beat => self.say(Noise::Hit, pos.center(), kind),
            Dig::TooHard if beat => self.say(Noise::TooHard, pos.center(), kind),
            _ => {}
        }
    }

    /// Where a ladder or torch would go: the tile under the pointer, if it is
    /// free and there is something to hang it on.
    pub fn spot(&self) -> Option<TilePos> {
        let pos = self.pointed()?;
        let cell = self.grid.get(pos)?;
        // A wall holds it, or a tile beside it.
        let hangs = cell.back != Kind::AIR
            || [(0, 1), (1, 0), (-1, 0), (0, -1)]
                .iter()
                .any(|&(dx, dy)| self.grid.shape(&self.tiles, pos.offset(dx, dy)) != Shape::Open);
        (cell.front == Kind::AIR && hangs).then_some(pos)
    }

    fn place(&mut self, kind: Kind) {
        if let Some(pos) = self.spot() {
            self.grid.set_front(pos, kind);
            self.say(Noise::Place, pos.center(), kind);
        }
    }

    /// Throws out the dirt, for good.
    fn dump_dirt(&mut self) {
        if self.hold.remove(&self.grass.dirt).is_some() {
            self.say(Noise::Dump, self.body.pos, self.grass.dirt);
        }
    }

    fn collect(&mut self) {
        let to = self.body.pos;
        let mut room = self.capacity().saturating_sub(self.kg());
        self.full = false;
        let mut drops = std::mem::take(&mut self.drops);
        drops.retain_mut(|drop| {
            let way = to - drop.body.pos;
            let far = way.length();
            let near = far < PULL;
            let item = self.items.iter().find(|item| item.kind == drop.kind);
            let kg = item.map_or(0, |item| item.kg);
            // What doesn't fit stays on the ground until it does.
            self.full |= near && kg > room;
            let fits = kg <= room;
            if fits && far < 0.9 {
                room -= kg;
                *self.hold.entry(drop.kind).or_default() += 1;
                self.say(Noise::Collect, drop.body.pos, drop.kind);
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

impl Game for Mine {
    type Action = Act;
    type Chunk = ();

    fn chunk_source() -> Box<dyn oxel_chunks::CubeSource<()>> {
        Box::new(oxel_chunks::Empty)
    }

    fn new(sim: &mut Sim, _: &oxel_chunks::View<'_, ()>) -> anyhow::Result<Self> {
        let tiles = world::tiles()?;
        let grid = world::generate(&tiles, sim.seed())?;
        let strata = world::strata(&tiles)?;
        let noise = oxel_tiles::Noise::new(sim.seed());
        let x = i32::from(WIDTH) / 2;
        let top = world::surface(noise, x);
        let feet = DVec2::new(f64::from(x), f64::from(top) - 3.0);
        Ok(Self {
            ladder: world::kind(&tiles, "ladder")?,
            torch: world::kind(&tiles, "torch")?,
            grass: Grass::new(&tiles)?,
            items: items::items(&tiles, &strata)?,
            strata,
            noise,
            grid,
            tiles,
            digs: Digs::default(),
            body: Body::standing(feet, SIZE),
            stride: Stride::default(),
            aim: Aim { x: 32, y: 0 },
            left: false,
            held: 0,
            target: None,
            digging: false,
            drops: Vec::new(),
            hold: BTreeMap::new(),
            full: false,
            deepest: 0,
            seen: Seen::default(),
            power: 1.0,
            money: 0,
            events: Vec::new(),
        })
    }

    fn tick(
        &mut self,
        sim: &mut Sim,
        _: &oxel_chunks::View<'_, ()>,
        input: &InputFrame<Act>,
    ) -> anyhow::Result<()> {
        self.events.clear();
        self.aim.turn(input.look);
        let take = [
            Act::Pick,
            Act::Drill,
            Act::Laser,
            Act::Ladders,
            Act::Torches,
        ];
        if let Some(index) = take.into_iter().position(|act| input.pressed(act)) {
            self.held = index;
        }
        if input.pressed(Act::Next) {
            self.held = (self.held + 1) % KIT.len();
        }
        if input.pressed(Act::Back) {
            self.held = (self.held + KIT.len() - 1) % KIT.len();
        }
        let held = |act| f64::from(u8::from(input.held(act)));
        let steer = Steer {
            x: held(Act::Right) - held(Act::Left),
            up: input.held(Act::Up),
            down: input.held(Act::Down),
            jump: input.pressed(Act::Jump),
            hold: input.held(Act::Jump),
        };
        let legs = Legs::default();
        let jumped = self.stride.walk(
            &mut self.body,
            &legs,
            steer,
            &self.grid,
            &self.tiles,
            TICK_DT,
        );
        if jumped {
            self.say(Noise::Jump, self.body.feet(), Kind::AIR);
        }
        self.left = self.aim.x < 0;
        self.deepest = self.deepest.max(self.depth());
        self.seen.look(TilePos::at(self.body.pos));
        self.target = None;
        self.digging = false;
        match KIT[self.held].1 {
            Held::Tool(tool) => {
                self.target = self.reach();
                self.digging = input.held(Act::Dig) && self.target.is_some();
                if self.digging {
                    self.dig(tool, sim.tick.0);
                }
            }
            Held::Ladder if input.held(Act::Dig) => self.place(self.ladder),
            Held::Torch if input.pressed(Act::Dig) => self.place(self.torch),
            Held::Ladder | Held::Torch => {}
        }
        self.digs.heal(sim.tick.0, HEAL);
        if input.held(Act::Ladder) {
            self.place(self.ladder);
        }
        if input.pressed(Act::Torch) {
            self.place(self.torch);
        }
        if input.pressed(Act::Dump) {
            self.dump_dirt();
        }
        self.collect();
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
    }

    const SAVES: Option<SaveKind> = Some(SaveKind {
        game: "overburden",
        version: 1,
    });

    fn save(&self, _: &Sim, out: &mut GameState) -> Result<(), SaveError> {
        // Kinds are numbers that change when a tile is added to `tiles.ron`,
        // so their names come along.
        let names: Vec<&str> = self.tiles.iter().map(|(_, def)| &*def.name).collect();
        out.put("tiles", &names)?;
        out.put("edits", &self.grid.edits())?;
        out.put("digs", &self.digs)?;
        out.put("body", &self.body)?;
        out.put("stride", &self.stride)?;
        out.put("aim", &self.aim)?;
        out.put("left", &self.left)?;
        out.put("held", &self.held)?;
        out.put("drops", &self.drops)?;
        out.put("hold", &self.hold)?;
        out.put("deepest", &self.deepest)?;
        out.put("seen", &self.seen.rows())?;
        out.put("power", &self.power)?;
        out.put("money", &self.money)
    }

    fn load(
        sim: &mut Sim,
        chunks: &oxel_chunks::View<'_, ()>,
        state: &GameState,
    ) -> anyhow::Result<Self> {
        let mut game = Self::new(sim, chunks)?;
        let names: Vec<String> = state.get("tiles")?;
        let kinds = names
            .iter()
            .map(|name| world::kind(&game.tiles, name))
            .collect::<anyhow::Result<Vec<Kind>>>()?;
        let now = |kind: Kind| {
            let known = kinds.get(usize::from(kind.0)).copied();
            known.with_context(|| format!("the save has no tile {}", kind.0))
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
        game.held = state.get("held")?;
        ensure!(
            game.held < KIT.len(),
            "nothing to hold is number {}",
            game.held
        );
        game.drops = state.get("drops")?;
        for drop in &mut game.drops {
            drop.kind = now(drop.kind)?;
        }
        let hold: BTreeMap<Kind, u32> = state.get("hold")?;
        game.hold = hold
            .into_iter()
            .map(|(kind, count)| Ok((now(kind)?, count)))
            .collect::<anyhow::Result<_>>()?;
        game.deepest = state.get("deepest")?;
        game.seen = Seen::from_rows(&state.get::<Vec<String>>("seen")?)?;
        game.power = state.get("power")?;
        game.money = state.get("money")?;
        Ok(game)
    }

    fn dump(&self, _: &Sim, out: &mut Dump) -> Result<(), DumpError> {
        out.resource("body", &self.body)?;
        out.resource("stride", &self.stride)?;
        out.resource("aim", &self.aim)?;
        out.resource("held", &self.held)?;
        out.resource("hold", &self.hold)?;
        out.resource("deepest", &self.deepest)?;
        out.resource("drops", &self.drops)?;
        out.resource("digs", &self.digs)?;
        out.resource("edits", &self.grid.edits())
    }
}
