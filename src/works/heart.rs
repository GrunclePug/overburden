//! Nodes: the thick of a vein or a spot in the rock, which never runs out.

use oxel_2d::glam::{DVec2, Vec2};
use oxel_2d::{Art, Frame, Sprite, SpriteId};
use oxel_tiles::Kind;

use overburden::game::Mine;
use overburden::node::{Node, SIZE};
use overburden::world::Stratum;

use crate::smoke::{PIXEL, dot};

/// The pictures of all nodes: the pieces of ore, over the rock of their tiles.
pub struct Hearts {
    /// For each ore.
    looks: Vec<(Kind, SpriteId)>,
}

impl Hearts {
    pub fn new(art: &Art, game: &Mine) -> anyhow::Result<Self> {
        let mut looks = Vec::new();
        for ore in game.strata.iter().flat_map(Stratum::endless) {
            let name = &game.tiles.get(ore).name;
            looks.push((ore, art.sprite(&format!("node_{name}"))?));
        }
        Ok(Self { looks })
    }

    /// Draws them over the ground, in the same light.
    pub fn draw(&self, game: &Mine, frame: &mut Frame<'_>) {
        let (first, last) = frame.view.tiles();
        let [w, h] = SIZE;
        for node in &game.nodes {
            let at = node.at;
            let inside =
                at.x + w >= first.x && at.x <= last.x && at.y + h >= first.y && at.y <= last.y;
            let look = self.looks.iter().find(|(ore, _)| *ore == node.ore);
            if let Some(&(_, look)) = look.filter(|_| inside) {
                frame.sprite(look, node.middle(), Sprite::default());
            }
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
