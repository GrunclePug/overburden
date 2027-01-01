//! Conveyors, the splitters in them, and loaders. None of them takes power.
//!
//! A conveyor puts what it carries into the machine that it ends at. An auto
//! drill drops what it digs on a conveyor that leads away from it. Everything
//! else is up to loaders, which take from the tile behind them and put it on
//! the one before them.

use oxel_core::InputFrame;
use oxel_inventory::ItemId;
use oxel_inventory::container::Stack;
use oxel_tiles::{Belts, Kind, Lane, TilePos, Way};

use crate::base::{FUEL, IN, Machine, OUT, Station};
use crate::game::{Act, Held, KIT, Mine, Noise};
use crate::hatch::{after, behind, spouts};
use crate::items::{Items, Recipe};
use crate::rig::{STASH, TANK};
use crate::setup::Copied;
use crate::stores::stow;

/// How far things ride in a tick, of [`Belts::LONG`] for a tile, on each grade of
/// conveyor: the first ones, and those of steel.
pub const SPEEDS: [u16; 2] = [4, 8];
/// Ticks that the arm of the first loaders takes from one side to the other.
pub const SWING: u32 = 24;
/// How far the robot reaches to work on belts and loaders, in tiles.
pub(crate) const SPAN: f64 = 16.0;
/// How much coal a loader leaves in a machine, and how much of anything else.
/// The rest goes on to the next one.
const FEW: [u64; 2] = [10, 20];
/// The most tiles that a drag goes on in a tick.
pub(crate) const FAST: usize = 40;

/// What the button that is held down is up to.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum Stroke {
    /// Nothing with belts.
    #[default]
    None,
    /// It lays a conveyor along these tiles.
    Lay(Vec<Laid>),
    /// It takes up whatever the pointer passes. It was here last.
    Clear(TilePos),
    /// It places blocks along the way of the pointer, which was here last. They go `over`
    /// softer ground, or else only where nothing is.
    Build { last: TilePos, over: bool },
    /// It draws a pillar or a beam from here, which goes this way once that is settled.
    Beam {
        from: TilePos,
        upright: Option<bool>,
    },
    /// It takes off walls or pillars, and was here last.
    Bare(TilePos),
    /// It draws a duct, which is this far and goes this way once that is settled.
    Duct {
        from: TilePos,
        upright: Option<bool>,
    },
    /// It takes off things of this kind with the wrench, or of the first one that it
    /// comes to. It was here last.
    Wrench { last: TilePos, kit: Option<Held> },
    /// It draws a floor along this row, and was here last.
    Floor(TilePos),
    /// It puts better ones in the place of what it passes: see [`crate::upgrade`]. It was
    /// here last. If it began at the end of a line, that runs out this way.
    Better { last: TilePos, end: Option<Way> },
    /// Nothing until it is let go.
    Spent,
}

/// A tile that a drag went to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Laid {
    pos: TilePos,
    /// The way that the drag came here. It began here if there is none.
    from: Option<Way>,
    /// The way that the conveyor ran when it did. It is the other way round if the
    /// drag goes from the end to the start.
    way: Way,
    /// Whether it laid a belt here.
    new: bool,
    /// The way that a belt ran that was here, if the drag turned it.
    was: Option<Way>,
    /// The grade that it had, if the drag made it better, and whether that is the
    /// upright one here.
    old: Option<(u8, bool)>,
}

impl Laid {
    /// A drag that begins on a belt which runs this way.
    pub(crate) fn on(pos: TilePos, way: Way) -> Self {
        Self {
            pos,
            from: None,
            way,
            new: false,
            was: None,
            old: None,
        }
    }
}

impl Station {
    /// The slot of a machine where an item goes when nobody is there to choose.
    fn inlet(&self, items: &Items, item: ItemId) -> Option<usize> {
        let slots = match self.machine {
            Machine::Furnace | Machine::BlastFurnace => &[IN, FUEL][..],
            Machine::Rig | Machine::Post => &[TANK],
            _ => return None,
        };
        let mut slots = slots.iter().copied();
        slots.find(|&slot| self.store.slots()[slot].takes(items, item))
    }

    /// Whether it ever takes an item from a conveyor or a loader, once it has room.
    pub(crate) fn would_take(&self, items: &Items, item: ItemId) -> bool {
        self.machine == Machine::Pod || self.inlet(items, item).is_some()
    }

    /// Puts one of an item in, if it goes there and there are fewer than `few`.
    fn feed(&mut self, items: &Items, item: ItemId, few: u64) -> bool {
        self.wants(items, item, few) && self.store.put(items, Stack::new(item, 1)).is_ok()
    }

    /// Whether it takes one more of an item, up to `few`.
    fn wants(&self, items: &Items, item: ItemId, few: u64) -> bool {
        let one = Stack::new(item, 1);
        let room = || self.store.room(items, &one) > 0;
        if self.machine == Machine::Pod {
            return room();
        }
        let there = |slot: usize| self.store.get(slot).map_or(0, |stack| stack.count);
        let slot = self.inlet(items, item);
        slot.is_some_and(|slot| there(slot) < few) && room()
    }

    /// What a loader takes one of an item to a machine up to.
    fn few(&self, items: &Items, item: ItemId) -> u64 {
        let ore = self.machine.smelts() && self.inlet(items, item) == Some(IN);
        FEW[usize::from(ore)]
    }

    /// The slot with what a machine made, if it makes anything.
    pub(crate) fn product(&self) -> Option<usize> {
        match self.machine {
            Machine::Furnace | Machine::BlastFurnace => Some(OUT),
            Machine::Rig => Some(STASH),
            _ => None,
        }
    }

    /// What the arm of a loader holds.
    pub fn grips(&self) -> Option<ItemId> {
        let loader = self.machine.is_loader();
        Some(self.store.get(0).filter(|_| loader)?.item)
    }

    /// How far the arm of a loader swings in a tick, of [`SWING`].
    fn pace(&self) -> u32 {
        match self.machine {
            Machine::SteelLoader => 2,
            _ => 1,
        }
    }

    /// The tiles that a loader takes from and puts on.
    pub fn ends(&self) -> [TilePos; 2] {
        [self.way.back().after(self.at), self.way.after(self.at)]
    }
}

/// The station on a tile.
pub(crate) fn on(stations: &[Station], pos: TilePos) -> Option<usize> {
    stations.iter().position(|station| station.covers(pos))
}

impl Mine {
    /// The tile that a conveyor in hand would go on: the one under the pointer,
    /// or on the way to it as far as the robot reaches.
    pub(crate) fn aimed(&self) -> TilePos {
        TilePos::at(self.body.pos + self.aim.offset().clamp_length_max(SPAN))
    }

    /// The same if the pointer is on it.
    pub(crate) fn touched(&self) -> Option<TilePos> {
        let to = self.aim.offset();
        (to.length() <= SPAN).then(|| TilePos::at(self.body.pos + to))
    }

    /// The loader or the hatch that the player points at.
    pub(crate) fn small(&self) -> Option<usize> {
        let index = on(&self.base.stations, self.touched()?)?;
        self.base.stations[index]
            .machine
            .is_small()
            .then_some(index)
    }

    /// The loader that the player points at.
    fn loader(&self) -> Option<usize> {
        let loader = |&i: &usize| self.base.stations[i].machine.is_loader();
        self.small().filter(loader)
    }

    /// The station on a tile that a conveyor which runs this way can't pass. Straight
    /// across a loader it goes on below it.
    fn bars(&self, pos: TilePos, way: Way) -> Option<usize> {
        let stations = &self.base.stations;
        on(stations, pos).filter(|&i| {
            let station = &stations[i];
            !station.machine.is_loader() || station.way.upright() == way.upright()
        })
    }

    /// Whether there is room for a conveyor that runs this way. It passes behind
    /// torches and platforms.
    fn is_clear(&self, pos: TilePos, way: Way) -> bool {
        self.lets_through(pos) && self.bars(pos, way).is_none()
    }

    /// Whether a conveyor passes under the loader on a tile.
    fn is_under(&self, pos: TilePos) -> bool {
        self.base.belts.has(pos) && on(&self.base.stations, pos).is_some()
    }

    /// Whether a loader with its arm this way fits over the conveyor on a tile, which
    /// has to run straight across.
    pub(crate) fn fits_over(&self, pos: TilePos, way: Way) -> bool {
        let across = |lane: &Lane<ItemId>| !lane.splits && lane.way.upright() != way.upright();
        self.alone(pos).is_some_and(across) && self.base.belts.bend(pos).is_none()
    }

    /// Keeps what a loader works on apart from the conveyor below it, if there is one.
    pub(crate) fn settle(&mut self, pos: TilePos) {
        let covered = on(&self.base.stations, pos).is_some();
        self.base.belts.close(pos, covered);
    }

    /// Where the conveyor or the splitter in hand would go, and whether it can.
    pub fn belt_spot(&self) -> Option<(TilePos, bool)> {
        let pos = self.touched()?;
        let splits = KIT[self.held].1 == Held::Splitter;
        let free = on(&self.base.stations, pos).is_none();
        let fits = if self.base.belts.has(pos) {
            splits && free && self.alone(pos).is_some_and(|lane| !lane.splits)
        } else {
            self.is_clear(pos, self.base.way) && (free || !splits)
        };
        Some((pos, fits))
    }

    /// The only lane on a tile.
    pub(crate) fn alone(&self, pos: TilePos) -> Option<&Lane<ItemId>> {
        let mut lanes = self.base.belts.lanes(pos);
        lanes.next().filter(|_| lanes.next().is_none())
    }

    /// Whether the end of this lane is loose.
    pub(crate) fn is_loose(&self, pos: TilePos, way: Way) -> bool {
        let to = way.after(pos);
        !self.base.belts.has(to) && on(&self.base.stations, to).is_none()
    }

    /// Does what the mouse asks for with belts. Returns whether it is busy with
    /// them, so that it can't dig as well.
    pub(crate) fn work_belts(&mut self, input: &InputFrame<Act>) -> bool {
        let held = KIT[self.held].1;
        let turns = matches!(
            held,
            Held::Belt(_) | Held::Splitter | Held::Machine(Machine::Loader | Machine::SteelLoader)
        );
        let parts = turns
            || matches!(
                held,
                Held::Duct | Held::Platform | Held::Machine(Machine::Hatch)
            );
        if input.pressed(Act::Other) && !self.base.has_window() {
            match std::mem::take(&mut self.stroke) {
                Stroke::Lay(mut path) => {
                    self.corner(&mut path);
                    self.stroke = Stroke::Lay(path);
                }
                other if held == Held::Block => {
                    self.stroke = other;
                    if self.stroke == Stroke::None {
                        self.reshape();
                    }
                }
                other => {
                    self.stroke = other;
                    self.turn(turns);
                }
            }
        }
        let main = input.held(Act::Dig);
        let behind = held == Held::Block && self.form().is_behind();
        let clears = (parts || behind) && input.held(Act::Torch);
        if !main && !clears {
            self.stroke = Stroke::None;
        }
        let begins = input.pressed(Act::Dig);
        let there = self.touched().filter(|&pos| {
            let small = || self.base.belts.has(pos) || self.small().is_some();
            match held {
                Held::Duct => self.base.ducts.has(pos),
                Held::Platform => self.has_platform(pos),
                _ => small(),
            }
        });
        if parts
            && input.pressed(Act::Torch)
            && let Some(pos) = there
        {
            self.stroke = Stroke::Clear(pos);
            self.strip(pos);
        } else if begins && !self.base.has_window() && self.begin_better(input) {
            // It is at work on what was there.
        } else if begins && matches!(held, Held::Belt(_)) {
            self.begin();
        } else if begins && held == Held::Splitter {
            self.split();
        } else if begins && held == Held::Duct {
            self.begin_duct();
        } else if begins && held == Held::Platform {
            self.begin_floor();
        }
        match std::mem::take(&mut self.stroke) {
            Stroke::Clear(last) => {
                let to = self.aimed();
                for pos in walk(last, to).take(FAST) {
                    self.strip(pos);
                }
                self.stroke = Stroke::Clear(to);
            }
            Stroke::Lay(path) => self.lay(path),
            Stroke::Duct { from, upright } => self.draw_duct(from, upright),
            Stroke::Floor(last) => self.draw_floor(last),
            Stroke::Better { last, end } => self.go_on_better(last, end),
            other => self.stroke = other,
        }
        parts || self.stroke != Stroke::None
    }

    /// Turns what the player points at, or else what is in hand. A line of
    /// conveyors turns around as a whole.
    fn turn(&mut self, parts: bool) {
        let pos = self.touched();
        let splitter = pos.filter(|&pos| self.base.belts.sides(pos).is_some());
        let line = pos.map_or(0, |pos| self.base.belts.line(pos).len());
        let way = if let Some(loader) = self.loader() {
            let station = &self.base.stations[loader];
            let way = if self.base.belts.has(station.at) {
                // It stays across the conveyor below it.
                station.way.back()
            } else {
                station.way.turned()
            };
            self.turn_loader(loader, way);
            way
        } else if let Some(pos) = pos.filter(|_| line > 0) {
            if line > 1 {
                self.base.belts.reverse(pos);
            } else if let Some(way) = self.alone(pos).map(|lane| lane.way) {
                self.base.belts.turn(pos, way.turned());
            }
            self.alone(pos).map_or(self.base.way, |lane| lane.way)
        } else if self.turn_sides(splitter) {
            self.base.way
        } else if parts && splitter.is_none() {
            self.base.way.turned()
        } else {
            return;
        };
        if parts {
            self.base.way = way;
        }
        self.say(Noise::Move, self.body.pos, Kind::AIR);
    }

    /// Turns a loader that way. There may be no use for what it holds on its new side, so
    /// the robot gets that.
    pub(crate) fn turn_loader(&mut self, loader: usize, way: Way) {
        let station = &mut self.base.stations[loader];
        station.way = way;
        station.done = 0;
        if let Some(stack) = station.store.take_from(0, 1) {
            self.give(stack.item);
        }
    }

    /// Turns a corner in the middle of a drag, to the side that the pointer goes
    /// to next.
    fn corner(&mut self, path: &mut [Laid]) {
        let Some(last) = path.last_mut() else {
            return;
        };
        if self.is_under(last.pos) {
            // There it only goes straight on.
            self.say(Noise::Refuse, self.body.pos, Kind::AIR);
            return;
        }
        let way = self.base.way;
        self.base.way = match last.from {
            Some(from) if from.upright() != way.upright() => way.back(),
            _ => way.turned(),
        };
        if last.from.is_none() {
            last.way = self.base.way;
        }
        if last.new && last.from.is_none_or(|from| from == last.way) {
            self.base.belts.turn(last.pos, self.base.way);
        }
        self.say(Noise::Move, self.body.pos, Kind::AIR);
    }

    /// Begins a drag where the pointer is. On a machine it lays nothing yet.
    fn begin(&mut self) {
        let (spot, way) = (self.touched(), self.base.way);
        let has = spot.is_some_and(|pos| self.base.belts.has(pos) || self.bars(pos, way).is_some());
        let new =
            !has && spot.is_some_and(|pos| self.is_clear(pos, way) && self.put_belt(pos, way));
        let Some(pos) = spot.filter(|_| has || new) else {
            self.stroke = Stroke::Spent;
            self.say(Noise::Refuse, self.body.pos, Kind::AIR);
            return;
        };
        if new {
            self.settle(pos);
            self.say(Noise::Place, pos.center(), Kind::AIR);
        }
        self.stroke = Stroke::Lay(vec![Laid {
            new,
            ..Laid::on(pos, way)
        }]);
    }

    /// Lays one of the conveyors in hand. Returns `false` if there is none left.
    fn put_belt(&mut self, pos: TilePos, way: Way) -> bool {
        let Held::Belt(grade) = KIT[self.held].1 else {
            return false;
        };
        let some = self.hold.take(self.belts[usize::from(grade)], 1).is_ok();
        if some {
            self.base.belts.lay(pos, way);
            self.base.belts.set_grade(pos, way.upright(), grade);
        }
        some
    }

    /// The tile that a drag goes to from its last one. The way that is set says
    /// whether the line is level or upright, so it is the one next to the pointer.
    fn along(&self, last: TilePos) -> TilePos {
        let to = self.aimed();
        if self.base.way.upright() {
            TilePos { x: last.x, ..to }
        } else {
            TilePos { y: last.y, ..to }
        }
    }

    /// Whether a drag came over a belt that was there before and runs across it. It
    /// either ends here and joins that one, or goes on straight.
    fn over(&self, last: Laid) -> bool {
        let across = |from: Way| {
            let mut lane = self.alone(last.pos).filter(|lane| !lane.splits).into_iter();
            lane.any(|lane| lane.way.upright() != from.upright())
        };
        !last.new && last.from.is_some_and(across)
    }

    /// Whether the player draws a conveyor that would join another one if it ended
    /// now.
    pub fn joins(&self) -> bool {
        match &self.stroke {
            Stroke::Lay(path) => path
                .last()
                .is_some_and(|&last| last.from == Some(last.way) && self.over(last)),
            _ => false,
        }
    }

    /// Whether the pointer is well off the line that the player draws, which only
    /// goes on along the way that is set.
    pub fn strays(&self) -> bool {
        let Stroke::Lay(path) = &self.stroke else {
            return false;
        };
        path.last().is_some_and(|last| {
            let (to, on) = (self.aimed(), self.along(last.pos));
            to.x.abs_diff(on.x) + to.y.abs_diff(on.y) > 1
        })
    }

    /// Takes up what a drag laid after the tile that the pointer went back to.
    fn go_back(&mut self, path: &mut Vec<Laid>) {
        let Some(&last) = path.last() else {
            return;
        };
        let find = |to: TilePos| path.iter().position(|laid| laid.pos == to);
        let to = find(self.aimed()).or_else(|| find(self.along(last.pos)));
        let Some(at) = to.filter(|&at| at + 1 < path.len()) else {
            return;
        };
        self.base.way = path[at + 1].way;
        for laid in path.drain(at + 1..).rev() {
            self.undo(laid);
        }
        if let Some(last) = path.last_mut()
            && last.new
            && self.base.belts.lanes(last.pos).count() > 1
        {
            // It doesn't cross here any more.
            self.undo(*last);
            last.new = false;
        }
    }

    /// Goes on with a drag, up to the pointer.
    pub(crate) fn lay(&mut self, mut path: Vec<Laid>) {
        self.go_back(&mut path);
        for _ in 0..FAST {
            let Some(&last) = path.last() else {
                break;
            };
            let to = self.along(last.pos);
            let Some(step) = towards(last.pos, to)[0] else {
                break;
            };
            if let Some(from) = last.from.filter(|from| from.upright() != step.upright()) {
                // Around a corner it goes on running the way that it did: along with
                // the drag, or against it.
                self.base.way = if from == last.way { step } else { step.back() };
            }
            let way = self.base.way;
            let pos = step.after(last.pos);
            let against = |lane: &Lane<ItemId>| lane.way == way.back();
            if last.from == Some(step) && self.over(last) && self.base.belts.lanes(pos).any(against)
            {
                // What comes from there would be cut off.
                break;
            }
            let [here, goal, next] = [last.pos, to, pos].map(|pos| self.bars(pos, way));
            // Out of a machine that it began at, and into the one it goes to.
            let into = next.is_some() && (next == here || next == goal);
            if !self.base.belts.has(pos) && !self.is_clear(pos, way) && !into {
                break;
            }
            if !self.lead(path.last_mut(), step) {
                self.stroke = Stroke::Spent;
                self.say(Noise::Refuse, self.body.pos, Kind::AIR);
                return;
            }
            if next.is_some() && here.is_none() {
                // It ends here.
                break;
            }
            let new = next.is_none() && !self.base.belts.has(pos);
            let old = if new {
                let laid = self.put_belt(pos, way);
                laid.then_some(None).ok_or(())
            } else {
                self.raise(pos, way.upright())
            };
            let Ok(old) = old else {
                self.stroke = Stroke::Spent;
                self.say(Noise::Refuse, self.body.pos, Kind::AIR);
                return;
            };
            if new {
                self.settle(pos);
            }
            if new || old.is_some() {
                self.say(Noise::Place, pos.center(), Kind::AIR);
            }
            path.push(Laid {
                pos,
                from: Some(step),
                way,
                new,
                was: self.set(pos),
                old: old.map(|grade| (grade, way.upright())),
            });
        }
        self.stroke = Stroke::Lay(path);
    }

    /// Turns a belt around that runs against the way that is set. Returns the way
    /// that it ran, if there was one.
    fn set(&mut self, pos: TilePos) -> Option<Way> {
        let way = self.base.way;
        let against = |lane: &Lane<ItemId>| !lane.splits && lane.way == way.back();
        let turns = self.base.belts.lanes(pos).any(against) && self.base.belts.lay(pos, way);
        turns.then_some(way.back())
    }

    /// Makes the last tile of a drag lead on this way. One that was there before
    /// only follows if its end is loose. Going straight across it lays a belt of
    /// its own. Returns `false` if there is none left for that.
    fn lead(&mut self, last: Option<&mut Laid>, step: Way) -> bool {
        let Some(last) = last else {
            return true;
        };
        last.was = last.was.or(self.set(last.pos));
        if self.is_under(last.pos) {
            return true;
        }
        let way = self.base.way;
        let Some(lane) = self.alone(last.pos).filter(|lane| !lane.splits) else {
            return true;
        };
        let across = lane.way.upright() != way.upright();
        let crosses = across && last.from == Some(step);
        let loose = across && !crosses && self.is_loose(last.pos, lane.way);
        if step == way && (last.new || loose) {
            last.was = last.was.or(loose.then_some(lane.way));
            self.base.belts.turn(last.pos, way);
        } else if crosses {
            if !self.put_belt(last.pos, way) {
                return false;
            }
            last.new = true;
        }
        true
    }

    /// Takes up what a drag laid on a tile.
    fn undo(&mut self, laid: Laid) {
        if !laid.new {
            if let Some((grade, upright)) = laid.old
                && let Some(new) = self.base.belts.set_grade(laid.pos, upright, grade)
                && self.hold.take(self.belts[usize::from(grade)], 1).is_ok()
            {
                self.give(self.belts[usize::from(new)]);
            }
            if let Some(was) = laid.was
                && !self.base.belts.turn(laid.pos, was)
            {
                self.base.belts.lay(laid.pos, was);
            }
            return;
        }
        let belts = &mut self.base.belts;
        let crosses = belts.lanes(laid.pos).count() > 1;
        let from = laid.from.filter(|_| crosses).map(Way::upright);
        let lanes = belts.lanes(laid.pos).map(|lane| lane.way.upright());
        let mine = { lanes }.find(|&upright| from.is_none_or(|from| from == upright));
        let lane = mine.and_then(|upright| belts.take_up_lane(laid.pos, upright));
        if let Some(lane) = lane {
            self.keep(&lane);
        }
    }

    /// Gives the robot a belt that was taken up, with what was on it.
    pub(crate) fn keep(&mut self, lane: &Lane<ItemId>) {
        let part = if lane.splits {
            self.splitter
        } else {
            self.belts[usize::from(lane.grade).min(SPEEDS.len() - 1)]
        };
        self.give(part);
        if let Some(ride) = lane.ride {
            self.give(ride.item);
        }
    }

    /// Puts an item in the hold, or in storage if that is full.
    pub(crate) fn give(&mut self, item: ItemId) {
        if !stow(&mut self.hold, &self.items, item) {
            self.put_away(Stack::new(item, 1));
        }
    }

    /// Takes up what is on a tile: belts, a splitter, a loader or a hatch. With ducts
    /// or platforms in hand only those go. Of a loader and the conveyor below it only
    /// the one goes that is in hand.
    fn strip(&mut self, pos: TilePos) {
        let held = KIT[self.held].1;
        match held {
            Held::Duct => {
                self.take_duct(pos);
                return;
            }
            Held::Platform => {
                if self.take_platform(pos) {
                    self.say(Noise::Place, pos.center(), Kind::AIR);
                }
                return;
            }
            _ => {}
        }
        let index = on(&self.base.stations, pos);
        let small = index.filter(|&i| self.base.stations[i].machine.is_small());
        let (both, lifts) = (self.is_under(pos), matches!(held, Held::Machine(_)));
        let small = small.filter(|_| !both || lifts);
        let lanes = if both && lifts {
            Vec::new()
        } else {
            self.base.belts.take_up(pos)
        };
        let some = small.is_some() || !lanes.is_empty();
        self.base.sorts.remove(&pos);
        for lane in lanes {
            self.keep(&lane);
        }
        if let Some(small) = small {
            self.pack_up(small);
        }
        if some {
            self.say(Noise::Place, pos.center(), Kind::AIR);
        }
    }

    /// Puts the splitter in hand down, on its own or in place of a belt.
    fn split(&mut self) {
        self.stroke = Stroke::Spent;
        let spot = self.belt_spot().filter(|&(_, fits)| fits);
        let Some((pos, _)) = spot.filter(|_| self.hold.take(self.splitter, 1).is_ok()) else {
            self.say(Noise::Refuse, self.body.pos, Kind::AIR);
            return;
        };
        if let Some(lane) = self.alone(pos) {
            self.give(self.belts[usize::from(lane.grade)]);
        } else {
            self.base.belts.lay(pos, self.base.way);
        }
        if let Some(item) = self.base.belts.split(pos) {
            self.give(item);
        }
        if let Some(Copied::Splitter(sides)) = self.base.stamp(Held::Splitter).cloned() {
            self.set_sides(pos, sides);
        }
        self.say(Noise::Build, pos.center(), Kind::AIR);
    }

    /// Moves everything that rides on a belt or in the arm of a loader.
    pub(crate) fn run_belts(&mut self) {
        let mut belts = std::mem::take(&mut self.base.belts);
        for index in 0..self.base.stations.len() {
            if self.base.stations[index].machine.is_loader() {
                self.run_loader(index, &mut belts);
            }
        }
        self.run_hatches(&mut belts);
        let (items, stations) = (&self.items, &mut self.base.stations);
        let spouts = spouts(stations, &belts);
        belts.step_beside(&SPEEDS, |pos, way, &item| {
            // What a hatch lets out onto a splitter doesn't go back in there.
            if spouts.contains(&(pos, way)) {
                return false;
            }
            let to = behind(stations, pos).ok().flatten();
            to.is_some_and(|i| stations[i].feed(items, item, u64::MAX))
        });
        self.base.belts = belts;
    }

    /// Runs a loader for a tick. [`Station::done`] is how far its arm has swung.
    fn run_loader(&mut self, index: usize, belts: &mut Belts<ItemId>) {
        let station = &self.base.stations[index];
        let ([from, to], way) = (station.ends(), station.way);
        let (grips, done, pace) = (station.grips(), station.done, station.pace());
        let (done, grips) = match grips {
            None if done > 0 => (done.saturating_sub(pace), None),
            None => (done, self.grab(index, from, to, belts)),
            Some(item) if done < SWING => (done + pace, Some(item)),
            Some(item) => {
                let stations = &mut self.base.stations;
                let gone = match behind(stations, to) {
                    Ok(Some(i)) => stations[i].feed(&self.items, item, u64::MAX),
                    Ok(None) => belts.put_along(to, way, item),
                    Err(()) => false,
                };
                (done, (!gone).then_some(item))
            }
        };
        let station = &mut self.base.stations[index];
        station.done = done;
        if grips.is_none() {
            station.store.take_from(0, 1);
        } else if let Some(item) = grips
            && station.store.get(0).is_none()
        {
            let kept = station.store.put(&self.items, Stack::new(item, 1));
            debug_assert!(kept.is_ok(), "an empty arm holds one of anything it takes");
        }
    }

    /// Takes something for a loader that there is a use for at its other end.
    fn grab(
        &mut self,
        loader: usize,
        from: TilePos,
        to: TilePos,
        belts: &mut Belts<ItemId>,
    ) -> Option<ItemId> {
        let items = &self.items;
        let stations = &mut self.base.stations;
        let (goal, source) = (behind(stations, to).ok()?, behind(stations, from).ok()?);
        if goal.is_none() && !belts.has(to) || goal.is_some() && goal == source {
            return None;
        }
        let picky = stations[loader].store.slots()[0].filter.is_some();
        // What is made of a bar is up to the player.
        let made = |recipe: &Recipe, item| recipe.by_hand && recipe.takes.0 == item;
        let by_hand = |item| self.recipes.iter().any(|recipe| made(recipe, item));
        let wanted = |stations: &[Station], item: ItemId| {
            stations[loader].store.slots()[0].takes(items, item)
                && goal.is_none_or(|goal| {
                    let goal = &stations[goal];
                    let locked = || goal.store.slots()[IN].filter.is_some();
                    let furnace = goal.machine.smelts();
                    goal.wants(items, item, goal.few(items, item))
                        && (!furnace || picky || !by_hand(item) || locked())
                })
        };
        let Some(source) = source else {
            return belts.pick(from, |&item| wanted(stations, item));
        };
        let store = &stations[source].store;
        if stations[source].machine == Machine::Pod {
            // Out of storage it only takes what it was told to, all of that in turn.
            let there = items
                .iter()
                .map(|(id, _)| id)
                .filter(|&id| store.count(id) > 0);
            let there = there.filter(|&id| picky && wanted(stations, id));
            let item = after(there, stations[loader].last)?;
            stations[loader].last = Some(item);
            return stations[source].store.take(item, 1).is_ok().then_some(item);
        }
        let slot = stations[source].product()?;
        let item = store.get(slot)?.item;
        if !wanted(stations, item) {
            return None;
        }
        stations[source]
            .store
            .take_from(slot, 1)
            .map(|stack| stack.item)
    }
}

/// The ways from a tile to another, the longer one first.
fn towards(from: TilePos, to: TilePos) -> [Option<Way>; 2] {
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let level = (dx != 0).then_some(if dx > 0 { Way::Right } else { Way::Left });
    let upright = (dy != 0).then_some(if dy > 0 { Way::Down } else { Way::Up });
    if dx.abs() >= dy.abs() {
        [level, upright]
    } else {
        [upright, level]
    }
}

/// The tiles after one on the way to another.
pub(crate) fn walk(from: TilePos, to: TilePos) -> impl Iterator<Item = TilePos> {
    std::iter::successors(Some(from), move |&pos| {
        Some(towards(pos, to)[0]?.after(pos))
    })
    .skip(1)
}
