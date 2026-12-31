//! How it looks: the sky, the ground, the robot and chips flying off.

use oxel_2d::glam::{DVec2, Vec2};
use oxel_2d::{
    Art, ArtError, Frame, Hud, Keys, Pointer, Scene, Shell, Sprite, SpriteId, WALL, srgb_rgb,
};
use oxel_core::{Command, Rng, Sim, libm};
use oxel_tiles::{Kind, Lamp, TilePos};

use overburden::base::{Machine, Order};
use overburden::blast::BLAST;
use overburden::blocks::Form;
use overburden::game::{Act, Held, KIT, Mine, Noise};
use overburden::heads::HEADS;
use overburden::world::{HEIGHT, SURFACE, WIDTH};

use crate::doors::Doors;
use crate::elevator::Elevators;
use crate::furnace::Furnaces;
use crate::hud::Board;
use crate::lines::Lines;
use crate::menu::Menu;
use crate::options::Options;
use crate::pod::{self, Pod};
use crate::smoke::Smoke;
use crate::works::Works;

/// A bit of rubble.
struct Chip {
    pos: DVec2,
    vel: DVec2,
    ticks: u32,
    color: [f32; 4],
}

/// How long the wrench turns when it takes something up, in ticks.
const TWIST: u32 = 12;

pub struct MineScene {
    robot: [SpriteId; 2],
    /// The robot on a wall to its right.
    on_wall: [SpriteId; 2],
    flame: [SpriteId; 2],
    eyes: SpriteId,
    blink: SpriteId,
    /// The pickaxe and the drill with each of their heads.
    picks: Vec<SpriteId>,
    drills: Vec<[SpriteId; 2]>,
    laser: SpriteId,
    wrench: SpriteId,
    torch: SpriteId,
    chunk: SpriteId,
    cloud: SpriteId,
    cracks: Vec<SpriteId>,
    /// A colour for the pieces of each kind of tile.
    colors: Vec<[f32; 4]>,
    /// And one for each item.
    pieces: Vec<[f32; 4]>,
    chips: Vec<Chip>,
    smoke: Smoke,
    pod: Pod,
    furnaces: Furnaces,
    elevators: Elevators,
    works: Works,
    lines: Lines,
    doors: Doors,
    rng: Rng,
    tick: u64,
    /// Ticks that the wrench still turns after it took something up.
    twist: u32,
    camera: [DVec2; 2],
    /// How far blasts shake it off its place.
    jolt: [DVec2; 2],
    board: Board,
    menu: Menu,
    /// How much the robot is in a winch's car, from 0 to 1.
    inside: f32,
    /// The light where none falls.
    ambient: f32,
    /// Whether a click keeps digging.
    click: bool,
}

/// The colour a tile's pieces have, by name.
fn color(name: &str) -> [f32; 4] {
    // Bricks and pillars are as what they are made of.
    let name = name.strip_suffix("_beam").unwrap_or(name);
    let name = name.strip_suffix("_brick").unwrap_or(name);
    let [r, g, b] = match name {
        "grass" | "dirt" => [0x8a, 0x5e, 0x3a],
        "stone" | "stone_platform" => [0x8b, 0x92, 0xa0],
        "deepstone" => [0x55, 0x68, 0x8c],
        "granite" => [0x8c, 0x55, 0x66],
        "coal" => [0x3a, 0x3d, 0x49],
        "copper" => [0xf0, 0x90, 0x50],
        "iron" => [0xe6, 0xcb, 0xb6],
        "gold" => [0xff, 0xd0, 0x40],
        "crystal" => [0xc0, 0x88, 0xff],
        "brick" => [0xb5, 0x5a, 0x40],
        "copper_bar" => [0xf0, 0x90, 0x50],
        "iron_bar" => [0xc9, 0xd2, 0xdc],
        "gold_bar" => [0xff, 0xd0, 0x40],
        "steel" => [0x8a, 0xa2, 0xcf],
        "lens" => [0xd2, 0xa6, 0xff],
        "charge" => [0xff, 0x5a, 0x4a],
        "furnace" | "blast_furnace" | "lab" | "post" | "belt" => [0x7d, 0x88, 0x9a],
        "steel_belt" | "steel_loader" => [0x5f, 0x93, 0xd6],
        "winch" | "rig" | "loader" | "splitter" | "door" => [0xd9, 0x72, 0x2b],
        _ => [0xb9, 0x82, 0x46],
    };
    srgb_rgb(r, g, b)
}

impl MineScene {
    fn throw(&mut self, at: DVec2, kind: Kind, count: u32, speed: f64) {
        let color = self.colors[usize::from(kind.0)];
        for _ in 0..count {
            let mut spread = || self.rng.unit_f64() * 2.0 - 1.0;
            let way = DVec2::new(spread(), spread());
            let vel = way * speed - DVec2::new(0.0, speed * 0.5);
            let ticks = 18 + self.rng.below(22);
            self.chips.push(Chip {
                pos: at + way * 0.4,
                vel,
                ticks,
                color,
            });
        }
    }

    /// Sparks where a tool bounces off a node.
    fn glance(&mut self, game: &Mine, at: DVec2) {
        if game.node_at(TilePos::at(at)).is_some() {
            let back = (game.body.pos - at).normalize_or_zero();
            let floor = at.y + 1.5;
            self.smoke.sparks(at + back * 0.55, 5, 8.0, floor);
        }
    }

    /// Bits of the ground around a blast, thrown out of its middle.
    fn scatter(&mut self, game: &Mine, at: DVec2) {
        for i in 0..28 {
            let turn = f64::from(i) * std::f64::consts::TAU / 28.0;
            let way = DVec2::new(libm::cos(turn), libm::sin(turn));
            // What it broke is gone, but the same ground goes on behind it.
            let mut kinds = (0..8).filter_map(|step| {
                let pos = TilePos::at(at + way * (1.0 + f64::from(step)));
                let kind = game.grid.get(pos)?.front;
                (kind != Kind::AIR).then_some(kind)
            });
            if let Some(kind) = kinds.next() {
                self.throw(at + way * BLAST * 0.6, kind, 3, 22.0);
            }
        }
    }

    /// The sky by day, and rows of hills that move slower the farther they are.
    /// High up it grows dark, and there are clouds on the way.
    fn sky(&self, frame: &mut Frame<'_>) {
        let (w, h) = (f64::from(frame.view.size.0), f64::from(frame.view.size.1));
        let middle = frame.view.to_world(DVec2::new(w, h).as_vec2() / 2.0);
        let high = f64::from(SURFACE) - middle.y;
        let dark = pod::ease(80.0, 250.0, high) as f32;
        let mix = |[r, g, b, a]: [f32; 4], [x, y, z, _]: [f32; 4]| {
            let part = |from: f32, to: f32| from + (to - from) * dark;
            [part(r, x), part(g, y), part(b, z), a]
        };
        frame.backdrop(
            mix(srgb_rgb(74, 140, 222), srgb_rgb(12, 14, 38)),
            mix(srgb_rgb(186, 224, 244), srgb_rgb(52, 92, 164)),
        );
        Self::stars(frame, middle, dark);
        Self::hills(frame);
        self.clouds(frame, middle);
    }

    /// Stars, which come out where the sky is dark.
    fn stars(frame: &mut Frame<'_>, middle: DVec2, dark: f32) {
        if dark < 0.2 {
            return;
        }
        let noise = oxel_tiles::Noise::new(11);
        let pixel = frame.view.scale / 8.0;
        let (w, h) = (f64::from(frame.view.size.0), f64::from(frame.view.size.1));
        // They hardly move.
        let shift = (middle * 0.4).floor();
        let cell = 26.0 * pixel;
        for row in 0..=(h / cell) as i32 {
            for column in 0..=(w / cell) as i32 {
                let roll = |salt: i32| noise.unit(column * 3 + salt, row * 7 - salt);
                let at = DVec2::new(f64::from(column) + roll(1), f64::from(row) + roll(2)) * cell
                    - shift * pixel;
                let (x, y) = (at.x.rem_euclid(w + cell), at.y.rem_euclid(h + cell));
                let place = (DVec2::new(x, y) / pixel).floor() * pixel;
                // Fainter towards the horizon.
                let bright = (roll(3) * (1.0 - y / h)) as f32 * dark * 1.3;
                if bright > 0.1 {
                    let size = DVec2::splat(pixel).as_vec2();
                    frame.pixels(place.as_vec2(), size, [0.9, 0.95, 1.0, bright.min(1.0)]);
                }
            }
        }
    }

    /// Two rows of clouds, too high to be seen from the ground.
    fn clouds(&self, frame: &mut Frame<'_>, middle: DVec2) {
        let noise = oxel_tiles::Noise::new(23);
        let half = DVec2::new(f64::from(frame.view.size.0), f64::from(frame.view.size.1))
            / frame.view.scale
            / 2.0;
        for (id, slow, tint) in [
            (0, 0.4, [0.62, 0.78, 0.94, 0.75]),
            (1, 0.75, [1.0, 1.0, 1.0, 0.92]),
        ] {
            let cell = DVec2::new(26.0, 15.0);
            let reach = half / slow + cell;
            let from = ((middle - reach) / cell).floor();
            let to = ((middle + reach) / cell).floor();
            for y in from.y as i32..=to.y as i32 {
                for x in from.x as i32..=to.x as i32 {
                    let roll = |salt: u64| noise.fork(id * 4 + salt).unit(x, y);
                    let spot = DVec2::new(f64::from(x) + roll(0), f64::from(y) + roll(1)) * cell;
                    let high = f64::from(SURFACE) - spot.y;
                    if roll(2) > 0.5 || !(66.0..215.0).contains(&high) {
                        continue;
                    }
                    let how = Sprite {
                        flip: roll(3) > 0.5,
                        tint,
                        lit: 0.0,
                        ..Sprite::default()
                    };
                    frame.sprite(self.cloud, middle + (spot - middle) * slow, how);
                }
            }
        }
    }

    fn hills(frame: &mut Frame<'_>) {
        let (w, h) = (frame.view.size.0 as f32, frame.view.size.1 as f32);
        let here = frame.view.to_world(Vec2::new(w, h) / 2.0);
        let art = (frame.view.scale / 8.0) as f32;
        let noise = oxel_tiles::Noise::new(5);
        for (id, slow, height, color) in [
            (0, 0.12, 0.40, srgb_rgb(134, 178, 214)),
            (1, 0.25, 0.46, srgb_rgb(96, 148, 160)),
            (2, 0.45, 0.53, srgb_rgb(66, 118, 98)),
        ] {
            let step = art * 4.0;
            // How far this row has moved, in its own columns.
            let moved = here.x * slow * frame.view.scale / f64::from(step);
            let first = moved.floor();
            let base =
                h * height + ((f64::from(SURFACE) - here.y) * slow * frame.view.scale) as f32;
            for i in 0..=(w / step) as i32 + 1 {
                let column = first + f64::from(i);
                let hill = noise.fork(id).layered(column / 34.0, 0.5, 3);
                let top = base - ((hill as f32 - 0.5) * h * 0.34 / step).round() * step;
                let x = (column - moved) as f32 * step;
                if top < h {
                    let min = Vec2::new(x.round(), top.round());
                    let size = Vec2::new(step + 1.0, h - top.round());
                    frame.pixels(min, size, color);
                }
            }
        }
    }

    /// Solid dark rock beyond the sides and the bottom of the world.
    fn edges(frame: &mut Frame<'_>) {
        const FAR: f64 = 400.0;
        let (wide, tall) = (f64::from(WIDTH), f64::from(HEIGHT));
        let top = f64::from(SURFACE) - 14.0;
        let rock = srgb_rgb(9, 8, 12);
        for x in [-FAR, wide] {
            frame.rect(DVec2::new(x, top), DVec2::new(FAR, tall + FAR), rock, 0.0);
        }
        frame.rect(DVec2::new(0.0, tall), DVec2::new(wide, FAR), rock, 0.0);
    }

    fn robot(&self, game: &Mine, alpha: f64, frame: &mut Frame<'_>) {
        // At first it is in the pod, whose floor is a little over the ground.
        let Some((up, bright)) = pod::step_out(game, alpha) else {
            return;
        };
        let body = &game.body;
        let wall = game.stride.wall;
        let rolling = if game.landing() {
            up > 0.02 && up < 0.85
        } else if wall == 0 {
            body.grounded && body.vel.x.abs() > 0.5
        } else {
            body.vel.y != 0.0
        };
        let each = if game.sprints { 2 } else { 4 };
        let step = if rolling { self.tick / each % 2 } else { 0 } as usize;
        // On a wall it faces that, whichever way it looks.
        let (robot, flip) = if wall == 0 {
            (self.robot[step], game.left)
        } else {
            (self.on_wall[step], wall < 0)
        };
        let side = if flip { -1.0 } else { 1.0 };
        // The art is 20 pixels tall for a body of 19.2, so it sits a little higher.
        let mid = body.drawn(alpha) - DVec2::new(0.0, 0.05 + up);
        let how = Sprite {
            flip,
            tint: [bright, bright, bright, 1.0],
            ..Sprite::default()
        };
        if game.stride.flying {
            let at = mid + DVec2::new(0.0, 1.65);
            let glow = Sprite { lit: 0.0, ..how };
            frame.sprite(self.flame[(self.tick / 3 % 2) as usize], at, glow);
        }
        frame.sprite(robot, mid, how);
        let look = game.aim.offset().normalize_or_zero();
        let eyes = if self.tick % 210 < 7 {
            self.blink
        } else {
            self.eyes
        };
        frame.sprite(
            eyes,
            mid + DVec2::new(0.19 * side + look.x * 0.08, -0.42 + look.y * 0.08),
            Sprite {
                tint: [1.0; 4],
                lit: 0.0,
                ..how
            },
        );
    }

    /// A box around the tile that a tool points at.
    fn target(&self, game: &Mine, target: TilePos, frame: &mut Frame<'_>) {
        let color = [1.0, 0.9, 0.5, 0.55];
        // A node is all one piece.
        if let Some(node) = game.node_at(target) {
            self.works.draw_target(node, color, frame);
            return;
        }
        let min = target.center() - 0.5;
        let thin = 0.125;
        for (at, size) in [
            ((0.0, 0.0), (1.0, thin)),
            ((0.0, 1.0 - thin), (1.0, thin)),
            ((0.0, thin), (thin, 1.0 - 2.0 * thin)),
            ((1.0 - thin, thin), (thin, 1.0 - 2.0 * thin)),
        ] {
            frame.rect(min + DVec2::from(at), DVec2::from(size), color, 0.0);
        }
    }

    /// The corners of the one tile that precise digging is about, fainter if there
    /// is nothing to dig.
    fn precise(spot: TilePos, digs: bool, frame: &mut Frame<'_>) {
        let color = [0.55, 0.95, 1.0, if digs { 0.95 } else { 0.4 }];
        let (thin, long) = (0.125, 0.375);
        for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            let side = DVec2::new(x, y);
            let mut bar = |size: DVec2, inset: DVec2| {
                let mid = spot.center() + side * (0.5 - inset - size / 2.0);
                frame.rect(mid - size / 2.0, size, color, 0.0);
            };
            bar(DVec2::new(long, thin), DVec2::ZERO);
            bar(DVec2::new(thin, long - thin), DVec2::new(0.0, thin));
        }
    }

    /// What is in hand, held towards the pointer.
    fn tool(&self, game: &Mine, alpha: f64, frame: &mut Frame<'_>) {
        let digging = game.digging;
        let hand = game.body.drawn(alpha) + DVec2::new(0.0, 0.35);
        let look = game.aim.offset().normalize_or(DVec2::X);
        let beat = self.tick as f64 + alpha;
        let mut turn = libm::atan2(look.y, look.x);
        let mut out = 1.0;
        let placing = match KIT[game.held].1 {
            Held::Nothing | Held::Behind(_) => return,
            Held::Tool | Held::Wrench => None,
            Held::Torch => Some((self.torch, 0.75)),
            Held::Charge => Some((self.works.charge(), 1.0)),
            Held::Block => {
                let how = Sprite {
                    tint: self.pieces[game.block().0 as usize],
                    scale: 1.3,
                    ..Sprite::default()
                };
                if game.hold.count(game.block()) > 0 {
                    frame.sprite(self.chunk, hand + look * 0.95, how);
                }
                return;
            }
            held @ (Held::Belt(_)
            | Held::Splitter
            | Held::Duct
            | Held::Platform
            | Held::Machine(Machine::Loader | Machine::SteelLoader | Machine::Hatch)) => {
                Some((self.lines.small(held), 1.0))
            }
            Held::Machine(machine) => {
                if !carries(game, machine) {
                    return;
                }
                let small = match machine {
                    Machine::Winch => self.elevators.small(),
                    Machine::Furnace | Machine::BlastFurnace | Machine::Pod => {
                        self.furnaces.small(machine)
                    }
                    Machine::Door => self.doors.small(),
                    machine => self.works.small(machine),
                };
                Some((small, 1.0))
            }
        };
        if let Some((id, scale)) = placing {
            let how = Sprite {
                scale,
                ..Sprite::default()
            };
            frame.sprite(id, hand + look * 0.95, how);
            return;
        }
        let id = match game.held {
            0 => {
                if digging {
                    let side = if game.left { -1.0 } else { 1.0 };
                    turn += side * (libm::sin(beat * 0.7) * 0.6 - 0.2);
                }
                self.picks[game.heads[0]]
            }
            1 => {
                if digging {
                    out += libm::sin(beat * 2.4) * 0.06;
                }
                self.drills[game.heads[1]][if digging { self.tick / 2 % 2 } else { 0 } as usize]
            }
            2 => self.laser,
            _ => {
                let part = f64::from(self.twist) / f64::from(TWIST);
                let side = if game.left { -1.0 } else { 1.0 };
                turn += side * libm::sin(part * std::f64::consts::PI) * 0.7;
                self.wrench
            }
        };
        let way = DVec2::new(libm::cos(turn), libm::sin(turn));
        if game.held == 2
            && digging
            && let Some(target) = game.target
        {
            let from = hand + way * 1.7;
            let flicker = 0.75 + 0.25 * libm::sin(beat * 1.9) as f32;
            let end = target.center();
            frame.line(from, end, 0.42, [0.1, 0.65, 1.0, 0.3 * flicker], 0.0);
            frame.line(from, end, 0.14, [0.75, 1.0, 1.0, flicker], 0.0);
        }
        frame.sprite(
            id,
            hand + way * out,
            Sprite {
                // Mirrored art turned the other way keeps its top up.
                flip: game.left,
                turn: if game.left {
                    turn + std::f64::consts::PI
                } else {
                    turn
                },
                ..Sprite::default()
            },
        );
    }
}

/// Whether the hold has one of these to put down.
fn carries(game: &Mine, machine: Machine) -> bool {
    let kit = game.kit(machine);
    kit.is_some_and(|kit| game.hold.count(kit) > 0)
}

impl Scene for MineScene {
    type Game = Mine;
    type Options = Options;

    fn escape(&self, game: &Mine) -> Option<Command> {
        let shut = game.base.has_window() || game.hidden;
        shut.then(|| Order::Close.into())
    }

    fn new(art: &Art, game: &Mine, sim: &Sim) -> anyhow::Result<Self> {
        let cracks = (0..4).map(|i| art.sprite(&format!("crack_{i}")));
        let pieces = game.items.iter().map(|(_, item)| color(&item.name));
        let pieces: Vec<_> = pieces.collect();
        let picks = HEADS[0].iter();
        let picks = picks.map(|head| art.sprite(&format!("pick_{}", head.name)));
        let drills = HEADS[1].iter().map(|head| {
            let turn = |turn| art.sprite(&format!("drill_{}_{turn}", head.name));
            Ok::<_, ArtError>([turn('a')?, turn('b')?])
        });
        let camera = pod::camera(game, game.body.pos).unwrap_or(game.body.pos);
        Ok(Self {
            robot: [art.sprite("robot_a")?, art.sprite("robot_b")?],
            on_wall: [art.sprite("robot_wall_a")?, art.sprite("robot_wall_b")?],
            flame: [art.sprite("flame_a")?, art.sprite("flame_b")?],
            eyes: art.sprite("eyes")?,
            blink: art.sprite("blink")?,
            picks: picks.collect::<Result<_, _>>()?,
            drills: drills.collect::<Result<_, _>>()?,
            laser: art.sprite("laser")?,
            wrench: art.sprite("wrench")?,
            torch: art.sprite("torch")?,
            chunk: art.sprite("chunk")?,
            cloud: art.sprite("cloud")?,
            cracks: cracks.collect::<Result<_, _>>()?,
            colors: game.tiles.iter().map(|(_, def)| color(&def.name)).collect(),
            pieces: pieces.clone(),
            chips: Vec::new(),
            smoke: Smoke::new(art, sim.seed())?,
            pod: Pod::new(art)?,
            furnaces: Furnaces::new(art)?,
            elevators: Elevators::new(art)?,
            lines: Lines::new(art, game, &pieces)?,
            doors: Doors::new(art)?,
            works: Works::new(art, game, pieces)?,
            rng: Rng::new(sim.seed()),
            tick: 0,
            twist: 0,
            camera: [camera; 2],
            jolt: [DVec2::ZERO; 2],
            board: Board::new(art, game)?,
            menu: Menu::new(art)?,
            inside: 0.0,
            ambient: Options::default().ambient(),
            click: false,
        })
    }

    fn set_options(&mut self, options: &Options, keys: &Keys<Self>) {
        self.ambient = options.ambient();
        self.click = options.click;
        self.works.set_jolts(options.jolts);
        self.board.set_options(options, keys);
    }

    fn tick(&mut self, game: &Mine, _: &Sim) {
        self.tick += 1;
        self.camera[0] = self.camera[1];
        // A little ahead of the robot, towards the pointer.
        let ahead = game.aim.offset().clamp_length_max(24.0) * 0.12;
        let to = game.body.pos + ahead;
        self.camera[1] = match pod::camera(game, to) {
            Some(at) => at,
            None => self.camera[1] + (to - self.camera[1]) * 0.14,
        };
        let riding = game.base.riding.is_some();
        self.inside = (self.inside + if riding { 0.05 } else { -0.05 }).clamp(0.0, 1.0);
        self.twist = self.twist.saturating_sub(1);
        for event in &game.events {
            match event.noise {
                Noise::Place | Noise::Build if KIT[game.held].1 == Held::Wrench => {
                    self.twist = TWIST;
                }
                Noise::Hit => self.throw(event.at, event.kind, 3, 5.0),
                Noise::Break => self.throw(event.at, event.kind, 9, 8.0),
                Noise::Dump => self.throw(event.at, event.kind, 60, 9.0),
                Noise::Land => self.throw(event.at, event.kind, 46, 15.0),
                Noise::Blast => self.scatter(game, event.at),
                Noise::TooHard => self.glance(game, event.at),
                _ => {}
            }
        }
        if game.stride.flying && self.tick.is_multiple_of(2) {
            let mut spread = || self.rng.unit_f64() * 2.0 - 1.0;
            let color = if self.tick.is_multiple_of(4) {
                srgb_rgb(0xf7, 0xa6, 0x4c)
            } else {
                srgb_rgb(0x8d, 0x84, 0x96)
            };
            self.chips.push(Chip {
                pos: game.body.feet() + DVec2::new(spread() * 0.35, 0.6),
                vel: DVec2::new(spread() * 2.5, 9.0 + spread() * 2.0),
                ticks: 14,
                color,
            });
        }
        if game.sprints && game.body.grounded && self.tick.is_multiple_of(2) {
            // Dust flies up behind the treads.
            let back = -game.body.vel.x.signum();
            let mut some = || self.rng.unit_f64();
            let color = if self.tick.is_multiple_of(4) {
                srgb_rgb(0xc9, 0xb7, 0x9c)
            } else {
                srgb_rgb(0x8f, 0x7d, 0x68)
            };
            self.chips.push(Chip {
                pos: game.body.feet() + DVec2::new(back * (0.45 + some() * 0.3), -0.1),
                vel: DVec2::new(back * (2.0 + some() * 4.0), -3.0 - some() * 5.0),
                ticks: 16,
                color,
            });
        }
        for chip in &mut self.chips {
            chip.vel.y += 0.7;
            chip.pos += chip.vel / 60.0;
            chip.ticks -= 1;
        }
        self.chips.retain(|chip| chip.ticks > 0);
        self.smoke.tick();
        self.pod.tick(game, &mut self.smoke);
        self.furnaces.tick(game, &mut self.smoke);
        self.elevators.tick(game, &mut self.smoke);
        let hand = match KIT[game.held].1 {
            Held::Machine(machine) if carries(game, machine) => Some(machine),
            _ => None,
        };
        self.works.tick(game, hand, &mut self.smoke);
        self.lines.tick();
        for (at, kind, count) in self.works.chips() {
            self.throw(at, kind, count, 7.0);
        }
        self.jolt = [self.jolt[1], self.works.jolt(game)];
        self.board.tick(game);
    }

    fn camera(&self, _: &Mine, _: &Sim, alpha: f64) -> DVec2 {
        let jolt = self.jolt[0].lerp(self.jolt[1], alpha);
        self.camera[0].lerp(self.camera[1], alpha) + jolt
    }

    fn pointer(&self, game: &Mine, _: &Sim) -> Option<Pointer> {
        Some(Pointer {
            from: game.body.pos,
            aim: game.aim,
        })
    }

    fn draw(&mut self, game: &Mine, _: &Sim, alpha: f64, frame: &mut Frame<'_>) {
        let (grid, tiles) = (&game.grid, &game.tiles);
        let mut lamps = Vec::new();
        if pod::step_out(game, alpha).is_some() {
            lamps.push(Lamp {
                pos: game.body.drawn(alpha) - DVec2::new(0.0, 0.5),
                // Past daylight, so that it stays bright for a few tiles. In a
                // car it is turned down, for the car has a lamp of its own.
                color: [2.1, 1.9, 1.55].map(|part| part * (1.0 - 0.6 * self.inside)),
            });
        }
        self.pod.lamps(game, alpha, &mut lamps);
        self.furnaces.lamps(game, &mut lamps);
        self.elevators.lamps(game, alpha, &mut lamps);
        self.works.lamps(game, alpha, &mut lamps);
        if game.stride.flying {
            lamps.push(Lamp {
                pos: game.body.feet() + DVec2::new(0.0, 0.8),
                color: [1.9, 1.1, 0.5],
            });
        }
        if let (2, true, Some(target)) = (game.held, game.digging, game.target) {
            lamps.push(Lamp {
                pos: target.center(),
                color: [0.8, 1.6, 1.9],
            });
        }
        frame.ambient = self.ambient;
        frame.light(grid, tiles, [1.0, 0.98, 0.94], &lamps);
        self.sky(frame);
        self.smoke.draw_behind(frame, alpha);
        self.pod.draw_brakes(game, alpha, frame);
        frame.tiles(grid, tiles);
        self.works.draw_nodes(game, frame);
        Self::edges(frame);
        self.lines.draw_ducts(game, frame);
        self.lines.draw(game, alpha, frame);
        self.lines.draw_platforms(game, frame);
        self.doors.draw(game, frame);
        self.elevators.draw(game, alpha, frame);
        self.furnaces.draw(game, frame);
        self.works.draw(game, alpha, frame);
        self.pod.draw(game, alpha, frame);
        self.lines.draw_small(game, frame);
        frame.cracks(&game.digs, grid, tiles, &self.cracks);
        let marks = !game.landing() && !game.is_plain();
        if let Some(spot) = game.precise_spot().filter(|_| marks) {
            Self::precise(spot, game.target.is_some(), frame);
        } else if let Some(target) = game.target.filter(|_| marks) {
            self.target(game, target, frame);
        }
        // What placing would add, half there.
        match KIT[game.held].1 {
            _ if !marks => {}
            Held::Wrench => Lines::draw_marks(game, frame),
            Held::Tool | Held::Behind(_) | Held::Nothing => {}
            Held::Machine(machine) if !carries(game, machine) => {}
            Held::Belt(_)
            | Held::Splitter
            | Held::Duct
            | Held::Platform
            | Held::Machine(Machine::Loader | Machine::SteelLoader | Machine::Hatch) => {
                self.lines.ghost(game, frame);
                Lines::draw_marks(game, frame);
            }
            Held::Machine(Machine::Winch) => self.elevators.ghost(game, frame),
            Held::Machine(Machine::Door) => self.doors.ghost(game, frame),
            Held::Machine(machine @ (Machine::Furnace | Machine::BlastFurnace | Machine::Pod)) => {
                self.furnaces.ghost(game, machine, frame);
            }
            Held::Machine(machine) => self.works.ghost(game, machine, frame),
            Held::Block => {
                if let Some(spot) = game.block_spot() {
                    let some = match spot.form.is_behind() {
                        true => game.pieces(game.block()) > 0,
                        false => game.hold.count(game.block()) > 0,
                    };
                    let tint = match spot.form {
                        _ if !(spot.fits && some) => [1.0, 0.25, 0.2, 0.3],
                        Form::Block => [1.0, 1.0, 1.0, 0.75],
                        // A little brighter than the walls that are there.
                        Form::Wall => [1.6 * WALL, 1.6 * WALL, 1.6 * WALL, 0.75],
                        Form::Beam => [0.9, 0.9, 0.9, 0.75],
                    };
                    frame.preview(grid, tiles, spot.pos, spot.kind, tint);
                }
                Lines::draw_marks(game, frame);
            }
            held @ (Held::Torch | Held::Charge) => {
                let spot = match held {
                    Held::Charge => game.charge_spot(),
                    _ => game.spot(),
                };
                if let Some(spot) = spot {
                    let how = Sprite {
                        tint: [1.0, 1.0, 1.0, 0.45],
                        lit: 0.0,
                        ..Sprite::default()
                    };
                    let picture = match held {
                        Held::Charge => self.works.charge(),
                        _ => self.torch,
                    };
                    frame.sprite(picture, spot.center(), how);
                }
            }
        }
        if marks {
            self.lines.point(game, frame);
        }
        for drop in &game.drops {
            let how = Sprite {
                tint: self.pieces[drop.item.0 as usize],
                ..Sprite::default()
            };
            frame.sprite(self.chunk, drop.body.drawn(alpha), how);
        }
        self.robot(game, alpha, frame);
        self.elevators.draw_front(game, alpha, frame);
        self.works.draw_front(game, alpha, frame);
        if !game.landing() {
            self.tool(game, alpha, frame);
        }
        for chip in &self.chips {
            let at = chip.pos + chip.vel / 60.0 * alpha;
            frame.rect(at, DVec2::splat(0.125), chip.color, 1.0);
        }
        self.smoke.draw(frame, alpha);
    }

    fn hud(&mut self, game: &Mine, _: &Sim, hud: &mut Hud<'_>) {
        self.board.draw(game, hud);
    }

    fn latches(&self, game: &Mine, action: Act) -> bool {
        self.click && action == Act::Dig && matches!(KIT[game.held].1, Held::Tool)
    }

    fn paused(
        &mut self,
        game: &Mine,
        sim: &Sim,
        hud: &mut Hud<'_>,
        shell: &mut Shell<'_, Act, Options>,
    ) {
        self.board.pause();
        self.menu.draw(game, sim, hud, shell);
    }
}
