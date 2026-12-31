//! Nodes: hearts of rich veins where the ore never runs out, and spots in the rock
//! where that never does. Nothing breaks them. An auto drill that stands on one brings up piece
//! after piece, and tools get some out of it too, but slowly.

use std::collections::BTreeSet;

use oxel_core::TICK_DT;
use oxel_tiles::glam::DVec2;
use oxel_tiles::{Cut, Edits, Grid, Kind, Shape, TilePos, Tool};

use crate::base::{Machine, Station};
use crate::game::{Mine, Noise, REACH, TOOLS};
use crate::world;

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
        let tool = Tool {
            power: *BY_HAND.get(self.held)?,
            weak: 0.0,
            ..self.tool(self.held)?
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

    /// Finds the nodes in a world that was saved. The seed says where they are, but in an
    /// older version one could have been dug up or built on before it was there. Such
    /// a node goes to the nearest rock that nobody has touched. From then on it is
    /// among the `edits`.
    ///
    /// # Errors
    ///
    /// Returns an error if `layers.ron` is not a list of layers.
    pub(crate) fn settle_nodes(&mut self, edits: &Edits) -> anyhow::Result<()> {
        let front = |grid: &Grid, pos| grid.get(pos).map(|cell| cell.front);
        let is_whole = |game: &Self, node: &Node| {
            let mut tiles = node.tiles();
            tiles.all(|pos| front(&game.grid, pos) == Some(node.tile) && !game.stands_in(pos))
        };
        let nodes = std::mem::take(&mut self.nodes);
        let (nodes, mut lost): (Vec<_>, Vec<_>) =
            nodes.into_iter().partition(|node| is_whole(self, node));
        if lost.is_empty() {
            self.nodes = nodes;
            return Ok(());
        }
        let width = self.grid.width();
        let mut touched = BTreeSet::new();
        for run in &edits.0 {
            for at in (run.at..run.at + run.len).filter_map(|at| i32::try_from(at).ok()) {
                touched.insert(TilePos::new(at % width, at / width));
            }
        }
        // What is left of them is what was there before.
        for node in &lost {
            for pos in node.tiles() {
                if front(&self.grid, pos) == Some(node.tile) && !touched.contains(&pos) {
                    let open = world::hollow(self.noise, f64::from(pos.x), f64::from(pos.y));
                    let kind = if open { Kind::AIR } else { node.ore };
                    self.grid.set_front(pos, kind);
                }
            }
        }
        // Some have moved already.
        let mut moved: Vec<Node> = Vec::new();
        for &at in &touched {
            let kinds: Vec<&Node> = lost.iter().collect();
            let found = kinds.into_iter().find_map(|old| {
                let node = Node { at, ..*old };
                let new = moved.iter().chain(&nodes).all(|other| !other.covers(at));
                (new && node.tiles().all(|pos| touched.contains(&pos)) && is_whole(self, &node))
                    .then_some(node)
            });
            let Some(node) = found else {
                continue;
            };
            let away = |old: &Node| old.middle().distance(node.middle());
            let same = lost
                .iter()
                .enumerate()
                .filter(|(_, old)| old.tile == node.tile);
            let old = same.min_by(|(_, a), (_, b)| away(a).total_cmp(&away(b)));
            if let Some((index, _)) = old {
                lost.remove(index);
                moved.push(node);
            }
        }
        for old in lost {
            let others: Vec<Node> = nodes.iter().chain(&moved).copied().collect();
            let whole = |pos: TilePos| {
                let kind = front(&self.grid, pos).filter(|_| !touched.contains(&pos));
                let kind = kind.map(|kind| self.tiles.get(kind));
                let rock = kind.is_some_and(|def| def.shape == Shape::Solid);
                rock && !others.iter().any(|node| node.covers(pos)) && !self.stands_in(pos)
            };
            let place = world::moved((&self.tiles, self.noise), &old, &others, whole)?;
            let Some((node, vein)) = place else {
                continue;
            };
            for pos in vein {
                self.grid.set_front(pos, node.ore);
            }
            for pos in node.tiles() {
                self.grid.set_front(pos, node.tile);
            }
            moved.push(node);
        }
        moved.sort_by_key(|node| node.at);
        self.nodes = nodes;
        self.nodes.append(&mut moved);
        Ok(())
    }

    /// Whether the robot or something that was built is on this tile.
    fn stands_in(&self, pos: TilePos) -> bool {
        let base = &self.base;
        let apart = (pos.center() - self.body.pos).abs();
        let half = self.body.half + 0.5;
        base.belts.has(pos)
            || base.ducts.has(pos)
            || base.stations.iter().any(|station| station.covers(pos))
            || (apart.x < half.x && apart.y < half.y)
    }
}
