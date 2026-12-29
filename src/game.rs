//! The rules: a robot, its three tools, and what falls out of the ground.

use std::collections::BTreeMap;

use oxel_core::glam::{DVec2, DVec3};
use oxel_core::{
    Action, Dump, DumpError, Game, InputFrame, Sim, Snapshot, SoundEvent, SoundId, TICK_DT,
};
use oxel_tiles::{
    Aim, Body, Dig, Digs, Grid, Kind, Legs, Shape, Steer, Stride, TilePos, TileSet, Tool,
    first_solid, in_the_way,
};
use serde::{Deserialize, Serialize};

use crate::grass::Grass;
use crate::world::{self, SURFACE, WIDTH};

/// How far the robot reaches, in tiles.
const REACH: f64 = 5.5;
/// How near a drop has to be to fly to the robot, in tiles.
const PULL: f64 = 4.0;
/// The robot's size in tiles.
const SIZE: DVec2 = DVec2::new(1.25, 2.4);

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
    /// Dig with the current tool.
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
    /// Take the next tool.
    Next,
    /// Take the tool before.
    Back,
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
    ];

    fn index(self) -> u32 {
        self as u32
    }
}

/// The tools, weakest first.
pub const TOOLS: [(&str, Tool); 3] = [
    (
        "Pickaxe",
        Tool {
            power: 3.0,
            tier: 0,
        },
    ),
    (
        "Drill",
        Tool {
            power: 16.0,
            tier: 1,
        },
    ),
    (
        "Laser",
        Tool {
            power: 160.0,
            tier: 2,
        },
    ),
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
}

/// A piece of a tile on its way to the robot.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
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
    /// The tool in hand, as an index into [`TOOLS`].
    pub tool: usize,
    /// The tile that digging would hit, if any.
    pub target: Option<TilePos>,
    /// Whether the robot is digging at `target`.
    pub digging: bool,
    /// Pieces that lie around or fly to the robot.
    pub drops: Vec<Drop>,
    /// How many pieces of each kind the robot carries.
    pub bag: BTreeMap<Kind, u32>,
    /// What happened in the last tick.
    pub events: Vec<Event>,
    ladder: Kind,
    torch: Kind,
    grass: Grass,
}

impl Mine {
    /// The robot's shoulder, where its tool is held.
    pub fn shoulder(&self) -> DVec2 {
        self.body.pos + DVec2::new(0.0, 0.3)
    }

    /// How deep the robot stands, in tiles below the middle of the surface.
    pub fn depth(&self) -> i32 {
        self.body.feet().y.round() as i32 - SURFACE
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

    fn dig(&mut self, tick: u64) {
        let Some(pos) = self.target else {
            return;
        };
        let kind = self.grid.get(pos).map_or(Kind::AIR, |cell| cell.front);
        let tool = TOOLS[self.tool].1;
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

    fn place(&mut self, kind: Kind) {
        let Some(pos) = self.pointed() else {
            return;
        };
        let free = self.grid.get(pos).is_some_and(|c| c.front == Kind::AIR);
        // Things need something to hang on: a wall, or a tile beside them.
        let held = self.grid.get(pos).is_some_and(|c| c.back != Kind::AIR)
            || [(0, 1), (1, 0), (-1, 0), (0, -1)]
                .iter()
                .any(|&(dx, dy)| self.grid.shape(&self.tiles, pos.offset(dx, dy)) != Shape::Open);
        if free && held {
            self.grid.set_front(pos, kind);
            self.say(Noise::Place, pos.center(), kind);
        }
    }

    fn collect(&mut self) {
        let to = self.body.pos;
        let mut drops = std::mem::take(&mut self.drops);
        drops.retain_mut(|drop| {
            let way = to - drop.body.pos;
            let far = way.length();
            if far < 0.9 {
                *self.bag.entry(drop.kind).or_default() += 1;
                self.say(Noise::Collect, drop.body.pos, drop.kind);
                return false;
            }
            if far < PULL {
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
        let x = i32::from(WIDTH) / 2;
        let top = world::surface(oxel_tiles::Noise::new(sim.seed()), x);
        let feet = DVec2::new(f64::from(x), f64::from(top) - 3.0);
        Ok(Self {
            ladder: world::kind(&tiles, "ladder")?,
            torch: world::kind(&tiles, "torch")?,
            grass: Grass::new(&tiles)?,
            grid,
            tiles,
            digs: Digs::default(),
            body: Body::standing(feet, SIZE),
            stride: Stride::default(),
            aim: Aim { x: 32, y: 0 },
            left: false,
            tool: 0,
            target: None,
            digging: false,
            drops: Vec::new(),
            bag: BTreeMap::new(),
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
        for (tool, act) in [Act::Pick, Act::Drill, Act::Laser].into_iter().enumerate() {
            if input.pressed(act) {
                self.tool = tool;
            }
        }
        if input.pressed(Act::Next) {
            self.tool = (self.tool + 1) % TOOLS.len();
        }
        if input.pressed(Act::Back) {
            self.tool = (self.tool + TOOLS.len() - 1) % TOOLS.len();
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
        self.target = self.reach();
        self.digging = input.held(Act::Dig) && self.target.is_some();
        if self.digging {
            self.dig(sim.tick.0);
        }
        self.digs.heal(sim.tick.0);
        if input.held(Act::Ladder) {
            self.place(self.ladder);
        }
        if input.pressed(Act::Torch) {
            self.place(self.torch);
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

    fn dump(&self, _: &Sim, out: &mut Dump) -> Result<(), DumpError> {
        out.resource("body", &self.body)?;
        out.resource("stride", &self.stride)?;
        out.resource("aim", &self.aim)?;
        out.resource("tool", &self.tool)?;
        out.resource("bag", &self.bag)?;
        out.resource("drops", &self.drops)?;
        out.resource("digs", &self.digs)?;
        out.resource("edits", &self.grid.edits())
    }
}
