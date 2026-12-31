//! Nodes: hearts of rich veins where the ore never runs out, and spots in the rock
//! where that never does. Nothing breaks them. An auto drill that stands on one brings up piece
//! after piece, and tools get some out of it too, but slowly.

use oxel_core::TICK_DT;
use oxel_tiles::glam::DVec2;
use oxel_tiles::{Cut, Kind, TilePos, Tool};

use crate::base::{Machine, Station};
use crate::game::{Held, KIT, Mine, Noise, REACH, TOOLS};

/// How many tiles a node is wide and high.
pub const SIZE: [i32; 2] = [3, 2];
/// How far from the pointer an auto drill finds a node to stand on, in tiles.
const SNAP: f64 = 7.0;
/// The power that each tool has on a node. The drill is as fast as the first auto
/// drill, the pickaxe takes about three times as long and the laser half. That is
/// far slower than in loose ore, so that no tool takes the place of auto drills.
const BY_HAND: [f64; TOOLS] = [0.2, 0.55, 1.1];

/// Where an ore never runs out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Node {
    /// Its top left tile.
    pub at: TilePos,
    /// The ore there, as a tile.
    pub ore: Kind,
    /// What its own tiles are.
    pub tile: Kind,
}

impl Node {
    /// Its middle, in tiles.
    pub fn middle(&self) -> DVec2 {
        let [w, h] = SIZE.map(f64::from);
        DVec2::new(
            f64::from(self.at.x) + w / 2.0,
            f64::from(self.at.y) + h / 2.0,
        )
    }

    /// Its tiles, row by row.
    pub fn tiles(self) -> impl Iterator<Item = TilePos> {
        let [w, h] = SIZE;
        (0..h).flat_map(move |y| (0..w).map(move |x| self.at.offset(x, y)))
    }

    /// Whether a tile is part of it.
    pub fn covers(&self, pos: TilePos) -> bool {
        self.tiles().any(|tile| tile == pos)
    }

    /// Where an auto drill on it has its top left tile.
    pub fn seat(&self) -> TilePos {
        let [_, h] = Machine::Rig.size();
        self.at.offset(0, -h)
    }
}

impl Mine {
    /// The node that this tile is part of.
    pub fn node_at(&self, pos: TilePos) -> Option<&Node> {
        self.nodes.iter().find(|node| node.covers(pos))
    }

    /// The node that an auto drill stands on.
    pub fn node_under(&self, station: &Station) -> Option<&Node> {
        let rig = station.machine == Machine::Rig;
        self.nodes
            .iter()
            .find(|node| rig && node.seat() == station.at)
    }

    /// Whether an auto drill stands on a node.
    pub fn drilled(&self, node: &Node) -> bool {
        let mut stations = self.base.stations.iter();
        stations.any(|station| self.node_under(station) == Some(node))
    }

    /// How much of a node's hardness the tool in hand takes off in a second, if
    /// there is one in hand and it is good enough for the ore there.
    fn gnaws(&self, node: &Node) -> Option<f64> {
        let Held::Tool(tool) = KIT[self.held].1 else {
            return None;
        };
        let power = *BY_HAND.get(self.held)?;
        let tool = Tool {
            power,
            weak: 0.0,
            ..tool
        };
        Some(tool.speed(self.tiles.get(node.ore))).filter(|&speed| speed > 0.0)
    }

    /// How many ticks the tool in hand takes for a piece of a node, if there is
    /// one in hand and it is good enough.
    pub fn by_hand(&self, node: &Node) -> Option<u32> {
        let speed = self.gnaws(node)?;
        let hardness = self.tiles.get(node.tile).hardness;
        Some((hardness / speed / TICK_DT).round() as u32)
    }

    /// Digs at a tile of a node for a tick. That gives a piece now and then and
    /// leaves the node whole. An auto drill has its node for itself, and who
    /// points past a node doesn't want to dig there.
    pub(crate) fn gnaw(&mut self, node: Node, pos: TilePos, tick: u64) {
        let beat = tick.is_multiple_of(9);
        let to = TilePos::at(self.body.pos + self.aim.offset());
        let free = node.covers(to) && !self.drilled(&node);
        let Some(speed) = self.gnaws(&node).filter(|_| free) else {
            if beat {
                self.say(Noise::TooHard, pos.center(), node.tile);
            }
            return;
        };
        let before = self.bite.filter(|(at, _)| node.at == *at);
        let done = before.map_or(0.0, |(_, cut)| cut.done) + speed * TICK_DT;
        // Many small steps must still add up to a whole piece.
        if done < self.tiles.get(node.tile).hardness - 1e-9 {
            self.bite = Some((node.at, Cut { done, tick }));
            if beat {
                self.say(Noise::Hit, pos.center(), node.ore);
            }
            return;
        }
        self.bite = None;
        self.say(Noise::Break, pos.center(), node.ore);
        if let Some(item) = self.piece(node.ore) {
            // It comes out on the robot's side.
            let way = self.shoulder() - pos.center();
            let spots = (1..=12).map(|i| pos.center() + way * f64::from(i) / 12.0);
            let mut open = spots.map(TilePos::at);
            let open = open.find(|&spot| !self.grid.solid(&self.tiles, spot));
            self.throw(item, open.unwrap_or(pos), tick);
        }
    }

    /// How far a tool is with the next piece of a node, from 0 to 1.
    pub fn bitten(&self, node: &Node) -> f64 {
        let bite = self.bite.filter(|(at, _)| node.at == *at);
        let hardness = self.tiles.get(node.tile).hardness;
        bite.map_or(0.0, |(_, cut)| (cut.done / hardness).min(1.0))
    }

    /// The tile of the node under the pointer that a tool gets at: the closest to
    /// the pointer that the robot sees and reaches.
    pub(crate) fn face(&self) -> Option<TilePos> {
        let from = self.shoulder();
        let to = self.body.pos + self.aim.offset();
        let tiles = self.node_at(TilePos::at(to))?.tiles();
        let near = tiles.filter(|tile| tile.center().distance(from) <= REACH);
        let seen = near.filter(|&tile| self.sees(from, tile));
        let away = |tile: &TilePos| tile.center().distance(to);
        seen.min_by(|a, b| away(a).total_cmp(&away(b)))
    }

    /// Where the auto drill in hand would go, and whether it can: on the node
    /// by the pointer and nowhere else.
    pub(crate) fn rig_site(&self) -> (TilePos, bool) {
        let machine = Machine::Rig;
        let to = self.body.pos + self.aim.offset();
        let away = |node: &&Node| node.middle().distance(to);
        let near = self.nodes.iter().filter(|node| away(node) <= SNAP);
        if let Some(node) = near.min_by(|a, b| away(a).total_cmp(&away(b))) {
            let at = node.seat();
            return (at, self.has_room(machine, at) && self.in_reach(machine, at));
        }
        let [w, h] = machine.size();
        (TilePos::at(to).offset(-(w / 2), 1 - h), false)
    }

    /// Forgets the nodes in ground that was dug up in an older version, and
    /// makes ore of what is left of them.
    pub(crate) fn check_nodes(&mut self) {
        let grid = &mut self.grid;
        self.nodes.retain(|node| {
            let whole = |pos| grid.get(pos).is_some_and(|cell| cell.front == node.tile);
            if node.tiles().all(whole) {
                return true;
            }
            let left: Vec<TilePos> = node.tiles().filter(|&pos| whole(pos)).collect();
            for pos in left {
                grid.set_front(pos, node.ore);
            }
            false
        });
    }
}
