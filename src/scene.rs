//! How it looks: the sky, the ground, the robot and chips flying off.

use oxel_2d::glam::{DVec2, Vec2};
use oxel_2d::{Art, Frame, Hud, Keys, Pointer, Scene, Shell, Sprite, SpriteId, srgb_rgb};
use oxel_core::{Command, Rng, Sim, libm};
use oxel_tiles::{Kind, Lamp};

use overburden::base::Order;
use overburden::game::{Act, Held, KIT, Mine, Noise};
use overburden::world::{HEIGHT, SURFACE, WIDTH};

use crate::hud::Board;
use crate::menu::Menu;
use crate::options::Options;

/// A bit of rubble.
struct Chip {
    pos: DVec2,
    vel: DVec2,
    ticks: u32,
    color: [f32; 4],
}

pub struct MineScene {
    robot: [SpriteId; 2],
    /// The robot on a wall to its right.
    on_wall: [SpriteId; 2],
    flame: [SpriteId; 2],
    eyes: SpriteId,
    blink: SpriteId,
    pick: SpriteId,
    drill: [SpriteId; 2],
    laser: SpriteId,
    torch: SpriteId,
    chunk: SpriteId,
    cracks: Vec<SpriteId>,
    /// A colour for the pieces of each kind of tile.
    colors: Vec<[f32; 4]>,
    /// And one for each item.
    pieces: Vec<[f32; 4]>,
    chips: Vec<Chip>,
    rng: Rng,
    tick: u64,
    camera: [DVec2; 2],
    board: Board,
    menu: Menu,
    /// The light where none falls.
    ambient: f32,
    /// Whether a click keeps digging.
    click: bool,
}

/// The colour a tile's pieces have, by name.
fn color(name: &str) -> [f32; 4] {
    let [r, g, b] = match name {
        "grass" | "dirt" => [0x8a, 0x5e, 0x3a],
        "stone" => [0x8b, 0x92, 0xa0],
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
        "furnace" => [0x7d, 0x88, 0x9a],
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

    /// The sky by day, and rows of hills that move slower the farther they are.
    fn sky(frame: &mut Frame<'_>) {
        frame.backdrop(srgb_rgb(74, 140, 222), srgb_rgb(186, 224, 244));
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
        let body = &game.body;
        let wall = game.stride.wall;
        let rolling = if wall == 0 {
            body.grounded && body.vel.x.abs() > 0.5
        } else {
            body.vel.y != 0.0
        };
        let step = if rolling { self.tick / 4 % 2 } else { 0 } as usize;
        // On a wall it faces that, whichever way it looks.
        let (robot, flip) = if wall == 0 {
            (self.robot[step], game.left)
        } else {
            (self.on_wall[step], wall < 0)
        };
        let side = if flip { -1.0 } else { 1.0 };
        // The art is 20 pixels tall for a body of 19.2, so it sits a little higher.
        let mid = body.drawn(alpha) - DVec2::new(0.0, 0.05);
        let how = Sprite {
            flip,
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
            Sprite { lit: 0.0, ..how },
        );
        self.tool(game, alpha, frame);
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
            Held::Tool(_) | Held::Machine(_) => None,
            Held::Torch => Some(self.torch),
        };
        if let Some(id) = placing {
            let how = Sprite {
                scale: 0.75,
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
                self.pick
            }
            1 => {
                if digging {
                    out += libm::sin(beat * 2.4) * 0.06;
                }
                self.drill[if digging { self.tick / 2 % 2 } else { 0 } as usize]
            }
            _ => self.laser,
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

impl Scene for MineScene {
    type Game = Mine;
    type Options = Options;

    fn escape(&self, game: &Mine) -> Option<Command> {
        game.base.desk.map(|_| Order::Close.into())
    }

    fn new(art: &Art, game: &Mine, sim: &Sim) -> anyhow::Result<Self> {
        let cracks = (0..4).map(|i| art.sprite(&format!("crack_{i}")));
        Ok(Self {
            robot: [art.sprite("robot_a")?, art.sprite("robot_b")?],
            on_wall: [art.sprite("robot_wall_a")?, art.sprite("robot_wall_b")?],
            flame: [art.sprite("flame_a")?, art.sprite("flame_b")?],
            eyes: art.sprite("eyes")?,
            blink: art.sprite("blink")?,
            pick: art.sprite("pick")?,
            drill: [art.sprite("drill_a")?, art.sprite("drill_b")?],
            laser: art.sprite("laser")?,
            torch: art.sprite("torch")?,
            chunk: art.sprite("chunk")?,
            cracks: cracks.collect::<Result<_, _>>()?,
            colors: game.tiles.iter().map(|(_, def)| color(&def.name)).collect(),
            pieces: game
                .items
                .iter()
                .map(|(_, item)| color(&item.name))
                .collect(),
            chips: Vec::new(),
            rng: Rng::new(sim.seed()),
            tick: 0,
            camera: [game.body.pos; 2],
            board: Board::new(art, game)?,
            menu: Menu::new(art)?,
            ambient: Options::default().ambient(),
            click: false,
        })
    }

    fn set_options(&mut self, options: &Options, keys: &Keys<Self>) {
        self.ambient = options.ambient();
        self.click = options.click;
        self.board.set_options(options, keys);
    }

    fn tick(&mut self, game: &Mine, _: &Sim) {
        self.tick += 1;
        self.camera[0] = self.camera[1];
        // A little ahead of the robot, towards the pointer.
        let ahead = game.aim.offset().clamp_length_max(24.0) * 0.12;
        let to = game.body.pos + ahead;
        self.camera[1] += (to - self.camera[1]) * 0.14;
        for event in &game.events {
            match event.noise {
                Noise::Hit => self.throw(event.at, event.kind, 3, 5.0),
                Noise::Break => self.throw(event.at, event.kind, 9, 8.0),
                Noise::Dump => self.throw(event.at, event.kind, 60, 9.0),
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
        for chip in &mut self.chips {
            chip.vel.y += 0.7;
            chip.pos += chip.vel / 60.0;
            chip.ticks -= 1;
        }
        self.chips.retain(|chip| chip.ticks > 0);
        self.board.tick(game);
    }

    fn camera(&self, _: &Mine, _: &Sim, alpha: f64) -> DVec2 {
        self.camera[0].lerp(self.camera[1], alpha)
    }

    fn pointer(&self, game: &Mine, _: &Sim) -> Option<Pointer> {
        Some(Pointer {
            from: game.body.pos,
            aim: game.aim,
        })
    }

    fn draw(&mut self, game: &Mine, _: &Sim, alpha: f64, frame: &mut Frame<'_>) {
        let (grid, tiles) = (&game.grid, &game.tiles);
        let mut lamps = vec![Lamp {
            pos: game.body.drawn(alpha) - DVec2::new(0.0, 0.5),
            // Past daylight, so that it stays bright for a few tiles.
            color: [2.1, 1.9, 1.55],
        }];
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
        Self::sky(frame);
        frame.tiles(grid, tiles);
        Self::edges(frame);
        frame.cracks(&game.digs, grid, tiles, &self.cracks);
        if let Some(target) = game.target {
            let min = target.center() - 0.5;
            let color = [1.0, 0.9, 0.5, 0.55];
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
        // What placing would add, half there.
        let ghost = match KIT[game.held].1 {
            Held::Tool(_) | Held::Machine(_) => None,
            Held::Torch => Some(self.torch),
        };
        if let (Some(id), Some(spot)) = (ghost, game.spot()) {
            let how = Sprite {
                tint: [1.0, 1.0, 1.0, 0.45],
                lit: 0.0,
                ..Sprite::default()
            };
            frame.sprite(id, spot.center(), how);
        }
        for drop in &game.drops {
            let how = Sprite {
                tint: self.pieces[drop.item.0 as usize],
                ..Sprite::default()
            };
            frame.sprite(self.chunk, drop.body.drawn(alpha), how);
        }
        self.robot(game, alpha, frame);
        for chip in &self.chips {
            let at = chip.pos + chip.vel / 60.0 * alpha;
            frame.rect(at, DVec2::splat(0.125), chip.color, 1.0);
        }
    }

    fn hud(&mut self, game: &Mine, _: &Sim, hud: &mut Hud<'_>) {
        self.board.draw(game, hud);
    }

    fn latches(&self, game: &Mine, action: Act) -> bool {
        self.click && action == Act::Dig && matches!(KIT[game.held].1, Held::Tool(_))
    }

    fn paused(
        &mut self,
        game: &Mine,
        sim: &Sim,
        hud: &mut Hud<'_>,
        shell: &mut Shell<'_, Act, Options>,
    ) {
        self.menu.draw(game, sim, hud, shell);
    }
}
