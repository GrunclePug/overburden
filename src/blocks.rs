//! Building with what the robot dug up: blocks out of the hold, and taking in
//! hand what the player clicks on.

use oxel_core::InputFrame;
use oxel_inventory::ItemId;
use oxel_tiles::{Kind, Shape, TilePos};

use crate::base::Machine;
use crate::belts::{Stroke, walk};
use crate::game::{Act, EMPTY, Held, KIT, Mine, Noise, REACH, TOOLS};

/// The most tiles that a stroke goes on in a tick.
const FAST: usize = 24;

impl Mine {
    /// The item that is placed as blocks: what the player clicked on last, or
    /// dirt.
    pub fn block(&self) -> ItemId {
        self.base.block.unwrap_or(self.dirt)
    }

    /// The tile that a block in hand becomes.
    pub fn block_kind(&self) -> Option<Kind> {
        self.items.get(self.block())?.kind.block
    }

    /// Whether the robot reaches a tile.
    fn reaches(&self, pos: TilePos) -> bool {
        pos.center().distance(self.shoulder()) <= REACH + 0.5
    }

    /// Whether a tile is free and has something beside or behind it that holds
    /// a torch or a block.
    pub(crate) fn hangs(&self, pos: TilePos) -> bool {
        let Some(cell) = self.grid.get(pos) else {
            return false;
        };
        let beside = [(0, 1), (1, 0), (-1, 0), (0, -1)];
        let mut beside = beside.iter().map(|&(dx, dy)| pos.offset(dx, dy));
        cell.front == Kind::AIR
            && (cell.back != Kind::AIR
                || beside.any(|pos| self.grid.shape(&self.tiles, pos) != Shape::Open))
            && !self.base.stations.iter().any(|station| station.covers(pos))
    }

    /// Whether a block can go on a tile. It can't where anything is, or in the way
    /// of the robot or of an elevator's car.
    fn takes_block(&self, pos: TilePos) -> bool {
        self.hangs(pos)
            && !self.base.belts.has(pos)
            && !self.base.ducts.has(pos)
            && !self.body.tiles().any(|tile| tile == pos)
            && !self.charges.iter().any(|charge| charge.at == pos)
            && !self.base.stations.iter().any(|winch| winch.hauls(pos))
    }

    /// Where the block in hand would go, and whether it can. `None` if the robot
    /// doesn't reach that far or there is ground already.
    pub fn block_spot(&self) -> Option<(TilePos, bool)> {
        let pos = TilePos::at(self.body.pos + self.aim.offset());
        let open = self.grid.get(pos)?.front == Kind::AIR;
        (open && self.reaches(pos)).then(|| (pos, self.takes_block(pos)))
    }

    /// Places blocks on every tile that the pointer passes with the button down.
    pub(crate) fn place_blocks(&mut self, input: &InputFrame<Act>) {
        let to = TilePos::at(self.body.pos + self.aim.offset().clamp_length_max(2.0 * REACH));
        let begins = input.pressed(Act::Dig);
        let from = match self.stroke {
            _ if begins => to,
            Stroke::Build(last) => last,
            _ => return,
        };
        self.stroke = Stroke::Build(to);
        let (item, Some(kind)) = (self.block(), self.block_kind()) else {
            return;
        };
        let mut placed = false;
        for pos in std::iter::once(from).chain(walk(from, to).take(FAST)) {
            if !self.reaches(pos) || !self.takes_block(pos) {
                continue;
            }
            if self.hold.take(item, 1).is_err() {
                self.stroke = Stroke::Spent;
                break;
            }
            self.grid.set_front(pos, kind);
            self.say(Noise::Place, pos.center(), kind);
            placed = true;
        }
        let open = self.block_spot().is_some();
        if !placed && (begins && open || self.stroke == Stroke::Spent) {
            self.say(Noise::Refuse, self.body.pos, Kind::AIR);
        }
    }

    /// The thing in [`KIT`] that puts down an item, if any does.
    pub fn hand_for(&self, item: ItemId) -> Option<usize> {
        let block = self.items.get(item)?.kind.block.is_some();
        (TOOLS..KIT.len()).find(|&index| match KIT[index].1 {
            Held::Block => block,
            _ => self.item_of(index) == Some(item),
        })
    }

    /// Takes an item out of the hold in hand, to put it down, or puts it away if it
    /// is in hand already.
    pub(crate) fn wield(&mut self, item: ItemId) {
        let index = self.hand_for(item).filter(|_| self.hold.count(item) > 0);
        let Some(index) = index else {
            self.say(Noise::Refuse, self.body.pos, Kind::AIR);
            return;
        };
        let same = index == self.held && self.item_of(index) == Some(item);
        if KIT[index].1 == Held::Block {
            self.base.block = Some(item);
        }
        self.held = if same { EMPTY } else { index };
        self.say(Noise::Move, self.body.pos, Kind::AIR);
    }

    /// Takes the thing at this place of [`Mine::bar`] in hand. If it is in hand
    /// already, that is empty from now on, so that nothing gets broken or placed.
    pub(crate) fn take_in_hand(&mut self, at: usize) {
        match self.bar().get(at) {
            Some(&index) if index == self.held => self.held = EMPTY,
            Some(&index) if self.owns(index) => self.held = index,
            _ => self.say(Noise::Refuse, self.body.pos, Kind::AIR),
        }
    }
}

impl Machine {
    /// Whether it stands on the ground in this column, counted from its left. Its
    /// two edges carry it, so what is between them can be dug away.
    pub fn has_leg(self, x: i32) -> bool {
        let [wide, _] = self.size();
        !self.is_small() && (x == 0 || x == wide - 1)
    }
}
