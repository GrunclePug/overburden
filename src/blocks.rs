//! Building with what the robot dug up: blocks out of the hold, walls and pillars behind
//! everything, and taking in hand what the player clicks on.

use oxel_core::InputFrame;
use oxel_inventory::ItemId;
use oxel_tiles::{Kind, Shape, TilePos, Way};
use serde::{Deserialize, Serialize};

use crate::base::Machine;
use crate::belts::{FAST, SPAN, Stroke, walk};
use crate::game::{Act, EMPTY, Held, KIT, Mine, Noise, TOOLS};

/// Where the block in hand would go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spot {
    /// The tile.
    pub pos: TilePos,
    /// The tile it becomes.
    pub kind: Kind,
    /// What it is put down as.
    pub form: Form,
    /// Whether it can go there.
    pub fits: bool,
}

/// How many pieces of wall, pillar or beam a block makes.
pub const PIECES: u8 = 4;

/// What the block in hand is put down as. Only bricks can be more than blocks, so that
/// walls never look like the ground that is behind everything anyway.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Form {
    /// Ground that one stands on.
    #[default]
    Block,
    /// A wall, behind everything.
    Wall,
    /// A pillar or a beam, behind everything but walls.
    Beam,
}

impl Form {
    /// Whether it isn't in the way of anything.
    pub fn is_behind(self) -> bool {
        self != Self::Block
    }

    /// Whether it is what everything can be.
    pub(crate) fn is_first(&self) -> bool {
        *self == Self::default()
    }

    fn next(self) -> Self {
        match self {
            Self::Block => Self::Wall,
            Self::Wall => Self::Beam,
            Self::Beam => Self::Block,
        }
    }
}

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

    /// Whether the block in hand makes walls and pillars too.
    pub fn makes_walls(&self) -> bool {
        let item = self.items.get(self.block());
        item.is_some_and(|item| item.kind.beam.is_some())
    }

    /// What the block in hand is put down as.
    pub fn form(&self) -> Form {
        if self.makes_walls() {
            self.base.form
        } else {
            Form::Block
        }
    }

    /// Turns to the next [`Form`], if the block in hand has another.
    pub(crate) fn reshape(&mut self) {
        let walls = self.makes_walls();
        if walls {
            self.base.form = self.base.form.next();
        }
        let noise = if walls { Noise::Move } else { Noise::Refuse };
        self.say(noise, self.body.pos, Kind::AIR);
    }

    /// The tile that the block in hand is in this form.
    fn kind_as(&self, form: Form) -> Option<Kind> {
        let item = &self.items.get(self.block())?.kind;
        match form {
            Form::Beam => item.beam,
            _ => item.block,
        }
    }

    /// The wall or the pillar that the player built on a tile, and of what.
    pub fn built_behind(&self, pos: TilePos) -> Option<(ItemId, Form)> {
        let back = self.grid.get(pos)?.back;
        let mut items = self.items.iter();
        items.find_map(|(id, item)| {
            let beam = item.kind.beam?;
            if beam == back {
                Some((id, Form::Beam))
            } else if item.kind.block == Some(back) {
                Some((id, Form::Wall))
            } else {
                None
            }
        })
    }

    /// Whether there is a wall on a tile, of whatever kind, that daylight stops at.
    pub(crate) fn is_walled(&self, pos: TilePos) -> bool {
        let wall = |cell: oxel_tiles::Cell| self.tiles.get(cell.back).shape != Shape::Open;
        self.grid.get(pos).is_some_and(wall)
    }

    /// Whether the robot reaches a tile.
    fn reaches(&self, pos: TilePos) -> bool {
        pos.center().distance(self.shoulder()) <= SPAN
    }

    /// Whether a tile is harder than another, and so takes its place.
    fn is_harder(&self, new: Kind, old: Kind) -> bool {
        self.tiles.get(new).hardness > self.tiles.get(old).hardness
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

    /// Whether a free tile is right on top of a pillar or a beam, which carries a block.
    fn rests(&self, pos: TilePos) -> bool {
        let below = self.built_behind(Way::Down.after(pos));
        below.is_some_and(|(_, form)| form == Form::Beam)
            && self
                .grid
                .get(pos)
                .is_some_and(|cell| cell.front == Kind::AIR)
            && !self.base.stations.iter().any(|station| station.covers(pos))
    }

    /// Whether a block can go on a tile where nothing is. It can't in the way of the
    /// robot or of an elevator's car.
    fn takes_block(&self, pos: TilePos) -> bool {
        (self.hangs(pos) || self.rests(pos))
            && !self.base.belts.has(pos)
            && !self.base.ducts.has(pos)
            && !self.body.tiles().any(|tile| tile == pos)
            && !self.charges.iter().any(|charge| charge.at == pos)
            && !self.base.stations.iter().any(|winch| winch.hauls(pos))
    }

    /// Whether a block takes the place of the ground on a tile, which it does if it is
    /// harder. Nodes stay.
    fn replaces(&self, kind: Kind, pos: TilePos) -> bool {
        let front = self.grid.get(pos).map_or(Kind::AIR, |cell| cell.front);
        self.grid.solid(&self.tiles, pos)
            && self.piece(front).is_some()
            && self.node_at(pos).is_none()
            && self.is_harder(kind, front)
    }

    /// Whether a wall, a pillar or a beam can go on a tile. It has to begin at something,
    /// walls never take the place of pillars, and nothing gets softer.
    fn takes_behind(&self, kind: Kind, form: Form, pos: TilePos) -> bool {
        if self.grid.get(pos).is_none() || self.grid.solid(&self.tiles, pos) {
            return false;
        }
        match self.built_behind(pos) {
            Some((_, Form::Wall)) if form == Form::Beam => true,
            Some((_, old)) => {
                let back = self.grid.get(pos).map_or(Kind::AIR, |cell| cell.back);
                old == form && self.is_harder(kind, back)
            }
            None => {
                let there = |pos| {
                    let back = self
                        .grid
                        .get(pos)
                        .is_some_and(|cell| cell.back != Kind::AIR);
                    back || self.grid.shape(&self.tiles, pos) != Shape::Open
                };
                there(pos) || Way::ALL.iter().any(|way| there(way.after(pos)))
            }
        }
    }

    /// Where the block in hand would go. `None` if the robot doesn't reach that far or there is ground already that isn't any softer.
    pub fn block_spot(&self) -> Option<Spot> {
        let form = self.form();
        let mut pos = TilePos::at(self.body.pos + self.aim.offset());
        if let Stroke::Beam { from, upright } = self.stroke {
            pos = along(from, upright, pos);
        }
        let cell = self.grid.get(pos).filter(|_| self.reaches(pos))?;
        let kind = self.kind_as(form)?;
        if form.is_behind() {
            let solid = self.grid.solid(&self.tiles, pos);
            let same = cell.back == kind;
            let fits = self.takes_behind(kind, form, pos);
            return (!solid && !same).then_some(Spot {
                pos,
                kind,
                form,
                fits,
            });
        }
        let over = self.replaces(kind, pos);
        let fits = over || self.takes_block(pos);
        (over || cell.front == Kind::AIR).then_some(Spot {
            pos,
            kind,
            form,
            fits,
        })
    }

    /// How many more pieces of wall there are of an item, with those left over from the
    /// last one.
    pub fn pieces(&self, item: ItemId) -> u64 {
        let spare = self.base.spare.get(&item).copied().unwrap_or(0);
        self.hold.count(item) * u64::from(PIECES) + u64::from(spare)
    }

    /// Takes a piece of wall off a block in the hold. The others stay for the next ones.
    fn take_piece(&mut self, item: ItemId) -> bool {
        let spare = self.base.spare.get(&item).copied().unwrap_or(0);
        let left = match spare.checked_sub(1) {
            Some(left) => left,
            None if self.hold.take(item, 1).is_ok() => PIECES - 1,
            None => return false,
        };
        self.set_spare(item, left);
        true
    }

    /// Brings a piece back, and with the last one the block.
    fn give_piece(&mut self, item: ItemId) {
        let spare = self.base.spare.get(&item).copied().unwrap_or(0) + 1;
        if spare >= PIECES {
            self.give(item);
        }
        self.set_spare(item, spare % PIECES);
    }

    fn set_spare(&mut self, item: ItemId, count: u8) {
        if count == 0 {
            self.base.spare.remove(&item);
        } else {
            self.base.spare.insert(item, count);
        }
    }

    /// Takes off the wall or the pillar on a tile. What was there before anyone built is
    /// there again.
    pub(crate) fn bare(&mut self, pos: TilePos) -> bool {
        let Some((item, _)) = self.built_behind(pos) else {
            return false;
        };
        let made = self.grid.made(pos).map_or(Kind::AIR, |cell| cell.back);
        self.grid.set_back(pos, made);
        self.give_piece(item);
        true
    }

    /// Puts the block in hand on a tile, as this. Returns `None` if there are none left,
    /// or else whether it went there.
    fn put_block(&mut self, pos: TilePos, form: Form, over: bool) -> Option<bool> {
        let (item, Some(kind)) = (self.block(), self.kind_as(form)) else {
            return Some(false);
        };
        if !self.reaches(pos) {
            return Some(false);
        }
        if form.is_behind() {
            if !self.takes_behind(kind, form, pos) {
                return Some(false);
            }
            if !self.take_piece(item) {
                return None;
            }
            self.bare(pos);
            self.grid.set_back(pos, kind);
        } else {
            let fits = if over {
                self.replaces(kind, pos)
            } else {
                self.takes_block(pos)
            };
            if !fits {
                return Some(false);
            }
            if self.hold.take(item, 1).is_err() {
                return None;
            }
            let old = self.grid.get(pos).map_or(Kind::AIR, |cell| cell.front);
            self.grid.set_front(pos, kind);
            if let Some(old) = self.piece(old).filter(|_| over) {
                self.give(old);
            }
        }
        self.say(Noise::Place, pos.center(), kind);
        Some(true)
    }

    /// Places blocks on every tile that the pointer passes with the button down. If it
    /// began on ground, only softer ground makes room for them, and otherwise only what is
    /// open, so that a stroke never does more than it looks like. A pillar or a beam goes
    /// straight.
    pub(crate) fn place_blocks(&mut self, input: &InputFrame<Act>) {
        let form = self.form();
        if form.is_behind() && self.clear_behind(input) {
            return;
        }
        let far = self.aim.offset().clamp_length_max(SPAN);
        let mut to = TilePos::at(self.body.pos + far);
        let begins = input.pressed(Act::Dig) && !self.base.has_window();
        let solid = |pos| self.grid.solid(&self.tiles, pos);
        if begins {
            self.stroke = match form {
                Form::Beam => Stroke::Beam {
                    from: to,
                    upright: None,
                },
                _ => Stroke::Build {
                    last: to,
                    over: solid(to),
                },
            };
        }
        let (from, over) = match &mut self.stroke {
            Stroke::Build { last, over } => (std::mem::replace(last, to), *over),
            Stroke::Beam { from, upright } => {
                let (dx, dy) = (to.x - from.x, to.y - from.y);
                if upright.is_none() && (dx, dy) != (0, 0) {
                    *upright = Some(dy.abs() > dx.abs());
                }
                to = along(*from, *upright, to);
                (*from, false)
            }
            _ => return,
        };
        let (open, mut placed) = (self.block_spot().is_some(), false);
        for pos in std::iter::once(from).chain(walk(from, to).take(FAST)) {
            match self.put_block(pos, form, over) {
                Some(done) => placed |= done,
                None => {
                    self.stroke = Stroke::Spent;
                    break;
                }
            }
        }
        if !placed && (begins && open || self.stroke == Stroke::Spent) {
            self.say(Noise::Refuse, self.body.pos, Kind::AIR);
        }
    }

    /// Takes walls or pillars off with the other button, whatever is in hand. Returns
    /// whether it does.
    fn clear_behind(&mut self, input: &InputFrame<Act>) -> bool {
        let form = self.form();
        let to = self.aimed();
        let from = match self.stroke {
            _ if input.pressed(Act::Torch) => to,
            Stroke::Bare(last) if input.held(Act::Torch) => last,
            _ => return false,
        };
        self.stroke = Stroke::Bare(to);
        let mut some = false;
        for pos in std::iter::once(from).chain(walk(from, to).take(FAST)) {
            let same = self.built_behind(pos).is_some_and(|(_, old)| old == form);
            some |= same && self.bare(pos);
        }
        if some {
            self.say(Noise::Place, to.center(), Kind::AIR);
        }
        true
    }

    /// All the walls that touch the one on a tile, or its pillars and beams.
    pub(crate) fn walls_of(&self, pos: TilePos) -> Vec<TilePos> {
        let Some((_, form)) = self.built_behind(pos) else {
            return Vec::new();
        };
        let width = self.grid.width();
        let (mut all, mut seen) = (vec![pos], std::collections::BTreeSet::from([pos]));
        let mut at = 0;
        while let Some(&next) = all.get(at) {
            at += 1;
            for way in Way::ALL {
                let pos = way.after(next);
                let same = |(_, old): (ItemId, Form)| old == form;
                if (0..width).contains(&pos.x)
                    && self.built_behind(pos).is_some_and(same)
                    && seen.insert(pos)
                {
                    all.push(pos);
                }
            }
        }
        all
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

/// The tile nearest to `to` on the line from `from`, once it is settled which way that goes.
fn along(from: TilePos, upright: Option<bool>, to: TilePos) -> TilePos {
    match upright {
        Some(true) => TilePos { x: from.x, y: to.y },
        Some(false) => TilePos { x: to.x, y: from.y },
        None => from,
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
