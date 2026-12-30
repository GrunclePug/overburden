//! Nodes: hearts of rich veins where the ore never runs out. Nothing breaks
//! them, and only an auto drill that stands on one gets anything out of it.

use oxel_tiles::glam::DVec2;
use oxel_tiles::{Kind, Shape, TilePos};

use crate::base::{Machine, Station};
use crate::game::Mine;

/// How many tiles a node is wide and high.
pub const SIZE: [i32; 2] = [3, 2];
/// How far from the pointer an auto drill finds a node to stand on, in tiles.
const SNAP: f64 = 7.0;

/// Where an ore never runs out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Node {
    /// Its top left tile.
    pub at: TilePos,
    /// The ore there, as a tile.
    pub ore: Kind,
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

    /// Whether some of the ground on top of a node is gone.
    pub fn is_bare(&self, node: &Node) -> bool {
        let open = |x| self.grid.shape(&self.tiles, node.at.offset(x, -1)) == Shape::Open;
        (0..SIZE[0]).any(open)
    }

    /// Where the auto drill in hand would go, and whether it can: on the node
    /// by the pointer and nowhere else. A node that is still in the ground keeps
    /// to itself.
    pub(crate) fn rig_site(&self) -> (TilePos, bool) {
        let machine = Machine::Rig;
        let to = self.body.pos + self.aim.offset();
        let away = |node: &&Node| node.middle().distance(to);
        let near = (self.nodes.iter()).filter(|node| away(node) <= SNAP && self.is_bare(node));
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
        let (tile, grid) = (self.node, &mut self.grid);
        self.nodes.retain(|node| {
            let whole = |pos| grid.get(pos).is_some_and(|cell| cell.front == tile);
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
