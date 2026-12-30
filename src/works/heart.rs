//! Nodes: what bursts out of the rock where an ore never runs out.

use oxel_2d::glam::{DVec2, Vec2};
use oxel_2d::{Art, Frame, Sprite, SpriteId};
use oxel_core::libm;
use oxel_tiles::{Kind, Lamp, Noise as Dice, Shape, TilePos};

use overburden::game::Mine;
use overburden::node::{Node, SIZE};

use super::boom::ring;
use crate::smoke::{PIXEL, Smoke, Stuff, dot};

/// Ticks that a glint takes to flare up and die away.
const GLINT: u64 = 20;
/// Ticks that a mote rises for.
const RISE: u64 = 90;
/// Ticks that one shines for when it is found.
const FOUND: u32 = 70;
/// How near the robot has to be to see one that is still in the ground, in
/// tiles: all of it, and any of it.
const NEAR: [f64; 2] = [4.5, 9.0];

/// How the node of one ore looks, and what goes on in it.
struct Ore {
    name: &'static str,
    /// The colour of its light, and how bright that is.
    light: [f32; 3],
    bright: f32,
    /// How much what shines in it does at least, how much more at most, and
    /// how fast it goes from one to the other.
    glow: [f32; 2],
    pace: f64,
    /// Ticks from one glint to the next, and their colour.
    every: u64,
    glint: [f32; 3],
    /// Where they can be, in pixels of the picture.
    spots: &'static [(u8, u8)],
    /// What rises out of it.
    motes: Option<[f32; 3]>,
}

const ORES: [Ore; 5] = [
    Ore {
        name: "coal",
        light: [1.0, 0.44, 0.16],
        bright: 0.5,
        glow: [0.35, 0.65],
        pace: 0.045,
        every: 150,
        glint: [0.72, 0.86, 1.0],
        spots: &[(6, 4), (16, 3), (10, 9), (23, 11), (3, 11)],
        motes: Some([1.0, 0.5, 0.14]),
    },
    Ore {
        name: "copper",
        light: [1.0, 0.6, 0.32],
        bright: 0.5,
        glow: [0.0, 0.16],
        pace: 0.035,
        every: 64,
        glint: [1.0, 0.93, 0.8],
        spots: &[
            (4, 3),
            (10, 7),
            (20, 3),
            (23, 11),
            (3, 12),
            (14, 5),
            (19, 13),
        ],
        motes: None,
    },
    Ore {
        name: "iron",
        light: [0.86, 0.9, 1.0],
        bright: 0.45,
        glow: [0.0, 0.12],
        pace: 0.03,
        every: 58,
        glint: [1.0, 1.0, 1.0],
        spots: &[
            (4, 3),
            (10, 8),
            (14, 5),
            (20, 1),
            (2, 13),
            (18, 13),
            (24, 9),
        ],
        motes: None,
    },
    Ore {
        name: "gold",
        light: [1.0, 0.8, 0.32],
        bright: 0.6,
        glow: [0.05, 0.25],
        pace: 0.05,
        every: 26,
        glint: [1.0, 0.97, 0.72],
        spots: &[
            (4, 4),
            (11, 6),
            (15, 3),
            (21, 4),
            (17, 10),
            (3, 13),
            (9, 13),
            (23, 14),
        ],
        motes: Some([1.0, 0.86, 0.36]),
    },
    Ore {
        name: "crystal",
        light: [0.72, 0.42, 1.0],
        bright: 0.95,
        glow: [0.25, 0.55],
        pace: 0.04,
        every: 70,
        glint: [0.98, 0.92, 1.0],
        spots: &[(13, 4), (8, 5), (18, 7), (9, 13), (17, 14), (4, 9)],
        motes: Some([0.82, 0.6, 1.0]),
    },
];

/// How much of a node is out of the ground.
struct Shown {
    /// The open tiles right next to it.
    open: Vec<TilePos>,
    /// Ticks since there are any, up to `FOUND`.
    age: u32,
}

impl Shown {
    /// How much it shines because it was just found, from 1 to 0.
    fn burst(&self) -> f64 {
        let left = 1.0 - f64::from(self.age) / f64::from(FOUND);
        left * left
    }
}

/// The pictures of all nodes.
pub struct Hearts {
    /// For each ore its tile, the whole picture, what shines in it, and the
    /// same tiles as if there was no node.
    looks: Vec<(Kind, [SpriteId; 3], &'static Ore)>,
    /// One for every node of the game, in the same order.
    shown: Vec<Shown>,
    dice: Dice,
}

impl Hearts {
    pub fn new(art: &Art, game: &Mine) -> anyhow::Result<Self> {
        let mut looks = Vec::new();
        for ore in &ORES {
            let whole = art.sprite(&format!("node_{}", ore.name))?;
            let glow = art.sprite(&format!("node_{}_glow", ore.name))?;
            let hidden = art.sprite(&format!("node_{}_hidden", ore.name))?;
            if let Some(tile) = game.tiles.find(ore.name) {
                looks.push((tile, [whole, glow, hidden], ore));
            }
        }
        let dice = Dice::new(47);
        let shown = Vec::new();
        Ok(Self { looks, shown, dice })
    }

    fn look(&self, node: &Node) -> Option<(&[SpriteId; 3], &'static Ore)> {
        let look = self.looks.iter().find(|(tile, ..)| *tile == node.ore)?;
        Some((&look.1, look.2))
    }

    /// Follows the game, once after every tick.
    pub fn tick(&mut self, game: &Mine, smoke: &mut Smoke) {
        // At first, and in another world, nothing was just found, however far.
        let fresh = self.shown.len() != game.nodes.len();
        if fresh {
            let none = |_| Shown {
                open: Vec::new(),
                age: FOUND,
            };
            self.shown = game.nodes.iter().map(none).collect();
        }
        for (node, shown) in game.nodes.iter().zip(&mut self.shown) {
            shown.age = (shown.age + 1).min(FOUND);
            if !fresh && !is_near(game, node) {
                continue;
            }
            let hidden = shown.open.is_empty();
            shown.open.clear();
            shown.open.extend(open(game, node));
            if let (true, false, Some(tile)) = (hidden, fresh, shown.open.first()) {
                shown.age = 0;
                smoke.sparks(tile.center(), 16, 11.0, tile.center().y + 0.5);
                for side in [-1.0, 1.0] {
                    let out = DVec2::new(side * 4.0, -1.5);
                    smoke.puff(Stuff::Dust, tile.center(), out, 2);
                }
            }
        }
    }

    /// The light of those that aren't all in the ground.
    pub fn lamps(&self, game: &Mine, tick: u64, lamps: &mut Vec<Lamp>) {
        for (node, shown) in game.nodes.iter().zip(&self.shown) {
            let Some((_, ore)) = self.look(node).filter(|_| is_near(game, node)) else {
                continue;
            };
            let bright = ore.bright * (0.8 + 0.2 * wave(ore, node, tick));
            let bright = bright + 1.4 * shown.burst() as f32;
            let color = ore.light.map(|part| part * bright);
            lamps.extend(shown.open.iter().map(|tile| Lamp {
                pos: tile.center(),
                color,
            }));
        }
    }

    /// Draws them over the ground, `lit` the one that shines for an auto drill
    /// in hand, and how much.
    pub fn draw(&self, game: &Mine, tick: u64, lit: Option<(TilePos, f32)>, frame: &mut Frame<'_>) {
        let (first, last) = frame.view.tiles();
        let [w, h] = SIZE;
        for (node, shown) in game.nodes.iter().zip(&self.shown) {
            let at = node.at;
            let inside = at.x + w >= first.x
                && at.x <= last.x + 1
                && at.y + h >= first.y
                && at.y <= last.y + 1;
            let Some((&[whole, glow, hidden], ore)) = self.look(node).filter(|_| inside) else {
                continue;
            };
            let mid = node.middle();
            if shown.open.is_empty() {
                // It looks like the vein around it until the robot is close, and
                // it is as dark.
                let [near, far] = NEAR;
                let away = mid.distance(game.body.pos);
                let seen = ((far - away) / (far - near)).clamp(0.0, 1.0);
                let how = Sprite {
                    tint: [1.0, 1.0, 1.0, seen as f32],
                    ..Sprite::default()
                };
                frame.sprite(hidden, mid, Sprite::default());
                if seen > 0.0 {
                    frame.sprite(whole, mid, how);
                }
                continue;
            }
            frame.sprite(whole, mid, Sprite::default());
            let burst = shown.burst() as f32;
            let more = lit.map_or(0.0, |(at, more)| if at == node.at { more } else { 0.0 });
            let more = more.max(burst);
            let shine = ore.glow[0] + ore.glow[1] * wave(ore, node, tick);
            let hot = 1.0 + 0.35 * more + 0.5 * burst;
            let how = Sprite {
                tint: [hot, hot, hot, shine.max(more)],
                lit: 0.0,
                ..Sprite::default()
            };
            frame.sprite(glow, mid, how);
            if shown.age < FOUND {
                found(node, ore, shown, frame);
            }
            self.glints(node, ore, tick, frame);
            self.motes(node, ore, tick, frame);
        }
    }

    /// Glints that wander over it.
    fn glints(&self, node: &Node, ore: &Ore, tick: u64, frame: &mut Frame<'_>) {
        let dice = self.dice.fork(1);
        let now = tick + node.at.x.unsigned_abs() as u64 * 13;
        // The one before may still be there.
        for turn in [now / ore.every, (now / ore.every).saturating_sub(1)] {
            let Some(age) = now.checked_sub(turn * ore.every).filter(|&age| age < GLINT) else {
                continue;
            };
            let roll = dice.unit(node.at.x, turn as i32);
            let spot = ore.spots[(roll * ore.spots.len() as f64) as usize % ore.spots.len()];
            star(frame, pixel(node, spot), age, ore.glint);
        }
    }

    /// What rises out of it and fades.
    fn motes(&self, node: &Node, ore: &Ore, tick: u64, frame: &mut Frame<'_>) {
        let Some([r, g, b]) = ore.motes else {
            return;
        };
        for i in 0..4 {
            let dice = self.dice.fork(2 + i);
            let now = tick + i * RISE / 4 + node.at.y.unsigned_abs() as u64 * 7;
            let roll = |salt: i32| dice.unit(node.at.x + salt, (now / RISE) as i32);
            // Not every time.
            if roll(0) > 0.6 {
                continue;
            }
            let t = (now % RISE) as f64 / RISE as f64;
            let sway = 1.5 * libm::sin(t * 7.0 + roll(1) * 6.3);
            let x = 3.0 + 18.0 * roll(2) + sway;
            let y = 5.0 * roll(3) - (9.0 + 9.0 * roll(4)) * t;
            let thin = (4.0 * t.min(0.25) * (1.0 - t)) as f32;
            let at = DVec2::new(f64::from(node.at.x), f64::from(node.at.y));
            let at = at + (DVec2::new(x, y).floor() + 0.5) * PIXEL;
            dot(frame, at, Vec2::splat(3.0), [r, g, b, 0.22 * thin]);
            dot(frame, at, Vec2::ONE, [r, g, b, thin]);
        }
    }

    /// Corners around one, `wide` pixels off it.
    pub fn frame(node: &Node, wide: f64, color: [f32; 4], frame: &mut Frame<'_>) {
        let size = DVec2::new(f64::from(SIZE[0]), f64::from(SIZE[1])) / PIXEL;
        let half = size / 2.0 + wide.floor();
        let long = 5.0;
        for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            let way = DVec2::new(x, y);
            let place = |off: DVec2| node.middle() + (half - off) * way * PIXEL;
            let flat = DVec2::new(long / 2.0, 0.5);
            let tall = DVec2::new(0.5, 1.0 + (long - 1.0) / 2.0);
            // A dark line around it, so that it is seen on anything.
            let dark = [0.05, 0.04, 0.08, color[3] * 0.8];
            dot(frame, place(flat), Vec2::new(long as f32 + 2.0, 3.0), dark);
            dot(frame, place(tall), Vec2::new(3.0, long as f32 + 1.0), dark);
        }
        for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            let way = DVec2::new(x, y);
            let place = |off: DVec2| node.middle() + (half - off) * way * PIXEL;
            let flat = DVec2::new(long / 2.0, 0.5);
            let tall = DVec2::new(0.5, 1.0 + (long - 1.0) / 2.0);
            dot(frame, place(flat), Vec2::new(long as f32, 1.0), color);
            dot(frame, place(tall), Vec2::new(1.0, long as f32 - 1.0), color);
        }
    }
}

/// Light that spreads from one that was just found, and a glint on all of it.
fn found(node: &Node, ore: &Ore, shown: &Shown, frame: &mut Frame<'_>) {
    let t = f64::from(shown.age) / f64::from(FOUND);
    let left = shown.burst() as f32;
    let [r, g, b] = ore.light;
    let wide = 1.5 + 5.0 * (1.0 - (1.0 - t) * (1.0 - t));
    for (off, thin) in [(0.0, 0.4), (0.25, 0.26), (0.5, 0.16), (0.75, 0.08)] {
        let color = [r, g, b, thin * left];
        ring(frame, node.middle(), wide - off, 0.25, color);
    }
    for (i, &spot) in (0..).zip(ore.spots) {
        if let Some(age) = u64::from(shown.age).checked_sub(6 + i * 5)
            && age < GLINT
        {
            star(frame, pixel(node, spot), age, ore.glint);
        }
    }
}

/// Whether the light of a node can reach into the picture.
fn is_near(game: &Mine, node: &Node) -> bool {
    let away = (node.middle() - game.body.pos).abs();
    away.cmplt(super::SEEN * 1.5).all()
}

/// The open tiles right next to a node.
fn open<'a>(game: &'a Mine, node: &Node) -> impl Iterator<Item = TilePos> + use<'a> {
    let (at, [w, h]) = (node.at, SIZE);
    let rows = (0..w).flat_map(move |x| [at.offset(x, -1), at.offset(x, h)]);
    let sides = (0..h).flat_map(move |y| [at.offset(-1, y), at.offset(w, y)]);
    let inside = |pos: &TilePos| game.grid.get(*pos).is_some();
    let open = |pos: &TilePos| game.grid.shape(&game.tiles, *pos) == Shape::Open;
    rows.chain(sides)
        .filter(move |pos| inside(pos) && open(pos))
}

/// Up and down from 0 to 1, each node in its own time.
fn wave(ore: &Ore, node: &Node, tick: u64) -> f32 {
    let beat = tick as f64 * ore.pace + f64::from(node.at.x);
    // Two of them, so that it never looks like a machine.
    let sum = libm::sin(beat) + 0.5 * libm::sin(beat * 2.7 + 1.0);
    (0.5 + sum / 3.0) as f32
}

/// The middle of a pixel of a node's picture, which reaches two over its tiles.
fn pixel(node: &Node, (x, y): (u8, u8)) -> DVec2 {
    let corner = DVec2::new(f64::from(node.at.x), f64::from(node.at.y));
    corner + DVec2::new(f64::from(x) - 1.5, f64::from(y) - 1.5) * PIXEL
}

/// A star of light that opens and closes.
fn star(frame: &mut Frame<'_>, at: DVec2, age: u64, [r, g, b]: [f32; 3]) {
    let long = match age {
        4..6 | 15..17 => 3.0,
        6..8 | 12..15 => 5.0,
        8..12 => 7.0,
        _ => 1.0,
    };
    if long > 3.0 {
        dot(frame, at, Vec2::splat(3.0), [r, g, b, 0.35]);
    }
    if long > 1.0 {
        dot(frame, at, Vec2::new(long, 1.0), [r, g, b, 0.6]);
        dot(frame, at, Vec2::new(1.0, long), [r, g, b, 0.6]);
    }
    dot(frame, at, Vec2::ONE, [r, g, b, 1.0]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use overburden::world;
    use oxel_core::SimRunner;

    #[test]
    fn a_node_is_found_once() {
        let sheet = include_str!("../../assets/sheet.ron");
        let art = Art::from_ron(sheet, &world::tiles().unwrap()).unwrap();
        let mut game = SimRunner::<Mine>::new(7).unwrap().game;
        let mut hearts = Hearts::new(&art, &game).unwrap();
        let mut smoke = Smoke::new(&art, 7).unwrap();
        for node in game.nodes.clone() {
            assert!(hearts.look(&node).is_some(), "{node:?} has no picture");
        }
        let node = game.nodes[0];
        game.body.pos = node.middle() - DVec2::new(0.0, 6.0);
        hearts.tick(&game, &mut smoke);
        assert!(hearts.shown[0].open.is_empty());
        assert_eq!(hearts.shown[0].age, FOUND);
        let mut lamps = Vec::new();
        hearts.lamps(&game, 0, &mut lamps);
        assert!(lamps.is_empty(), "it doesn't shine in the ground");
        for (x, open) in [(1, 1), (0, 2)] {
            game.grid.set_front(node.at.offset(x, -1), Kind::AIR);
            let age = hearts.shown[0].age;
            hearts.tick(&game, &mut smoke);
            assert_eq!(hearts.shown[0].open.len(), open);
            assert_eq!(hearts.shown[0].age, if open == 1 { 0 } else { age + 1 });
        }
        hearts.lamps(&game, 0, &mut lamps);
        assert_eq!(lamps.len(), 2);
        // Back in this world from far away, it was found before.
        let mut hearts = Hearts::new(&art, &game).unwrap();
        for away in [500.0, 6.0] {
            game.body.pos = node.middle() + DVec2::new(away, 0.0);
            hearts.tick(&game, &mut smoke);
            assert_eq!(hearts.shown[0].age, FOUND, "{away}");
        }
    }

    #[test]
    fn glints_are_on_the_picture() {
        let [w, h] = SIZE.map(|side| side * 8 + 4);
        for ore in &ORES {
            for &(x, y) in ore.spots {
                assert!(i32::from(x) < w && i32::from(y) < h, "{}", ore.name);
            }
        }
    }
}
