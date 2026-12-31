//! The wrench, which takes up again what the player built. A click takes one thing,
//! and with [`Act::Whole`] held everything of its kind that belongs together.

use oxel_core::InputFrame;
use oxel_tiles::{Kind, Net, TilePos, Way};

use crate::base::{Machine, Station};
use crate::belts::{FAST, Stroke, on, walk};
use crate::blocks::Form;
use crate::game::{Act, Held, KIT, Mine, Noise};
use crate::hatch::around;

/// Something that the wrench takes up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// A conveyor. Where two cross, `upright` says which one.
    Belt {
        /// Its tile.
        pos: TilePos,
        /// Whether it runs up or down.
        upright: bool,
    },
    /// The splitter on this tile.
    Splitter(TilePos),
    /// The platform on this tile.
    Platform(TilePos),
    /// The duct on this tile.
    Duct(TilePos),
    /// The torch on this tile.
    Torch(TilePos),
    /// The wall, pillar or beam on this tile.
    Behind(TilePos),
    /// A machine, a loader or a hatch, as an index into
    /// [`crate::base::Base::stations`].
    Station(usize),
}

impl Mine {
    /// What is in hand when one like this is put down.
    pub fn kit_of(&self, part: Part) -> Held {
        match part {
            Part::Belt { pos, upright } => {
                let mut lanes = self.base.belts.lanes(pos);
                let lane = lanes.find(|lane| lane.way.upright() == upright);
                Held::Belt(lane.map_or(0, |lane| lane.grade))
            }
            Part::Splitter(_) => Held::Splitter,
            Part::Platform(_) => Held::Platform,
            Part::Duct(_) => Held::Duct,
            Part::Torch(_) => Held::Torch,
            Part::Behind(pos) => {
                let built = self.built_behind(pos);
                Held::Behind(built.map_or(Form::Wall, |(_, form)| form))
            }
            Part::Station(index) => Held::Machine(self.base.stations[index].machine),
        }
    }

    /// The tiles that it is on.
    pub fn tiles_of(&self, part: Part) -> Vec<TilePos> {
        match part {
            Part::Belt { pos, .. }
            | Part::Splitter(pos)
            | Part::Platform(pos)
            | Part::Duct(pos)
            | Part::Torch(pos)
            | Part::Behind(pos) => vec![pos],
            Part::Station(index) => tiles(&self.base.stations[index]).collect(),
        }
    }

    /// Everything on a tile that comes off, from the front to the back. The pod
    /// stays, and so do the winch that the robot rides and platforms with a machine
    /// on them.
    pub(crate) fn parts(&self, pos: TilePos) -> Vec<Part> {
        let base = &self.base;
        let station = on(&base.stations, pos).filter(|&i| i > 0 && base.riding != Some(i));
        let lanes = base.belts.lanes(pos).map(|lane| match lane.splits {
            true => Part::Splitter(pos),
            false => Part::Belt {
                pos,
                upright: lane.way.upright(),
            },
        });
        let platform = self.has_platform(pos) && !self.holds_up(pos);
        let platform = platform.then_some(Part::Platform(pos)).into_iter();
        let duct = base.ducts.has(pos).then_some(Part::Duct(pos));
        let torch = self
            .grid
            .get(pos)
            .is_some_and(|cell| cell.front == self.torch);
        // What is behind a machine or a block only comes off after that.
        let covered = on(&base.stations, pos).is_some() || self.grid.solid(&self.tiles, pos);
        let wall = self.built_behind(pos).filter(|_| !covered);
        let station = station.map(Part::Station).into_iter();
        let behind = duct.into_iter().chain(torch.then_some(Part::Torch(pos)));
        let behind = behind.chain(wall.map(|_| Part::Behind(pos)));
        let front = station.chain(lanes).chain(platform);
        front.chain(behind).collect()
    }

    /// What the wrench would take: the thing that the player points at, first, and
    /// if it is to be the `whole` line, what belongs to it.
    pub(crate) fn takes(&self, whole: bool) -> Vec<Part> {
        let first = self
            .touched()
            .and_then(|pos| self.parts(pos).first().copied());
        let Some(first) = first else {
            return Vec::new();
        };
        let mut all = if whole {
            self.line_of(first)
        } else {
            Vec::new()
        };
        all.retain(|&part| part != first);
        all.insert(0, first);
        all
    }

    /// Everything of its kind that belongs to a part: the line of a conveyor, a whole
    /// floor or wall, the run of a duct, the loaders along the same conveyors and the hatches on the
    /// same duct. Anything else, only if they touch.
    pub(crate) fn line_of(&self, part: Part) -> Vec<Part> {
        let base = &self.base;
        match part {
            Part::Belt { pos, upright } => {
                let line = base.belts.line_along(pos, upright).into_iter();
                let part = |(pos, way): (TilePos, Way)| Part::Belt {
                    pos,
                    upright: way.upright(),
                };
                line.map(part).collect()
            }
            Part::Splitter(pos) => {
                let splitters = base.belts.iter().filter(|(_, lane)| lane.splits);
                let splitters: Net = splitters.map(|(pos, _)| pos).collect();
                splitters.reach([pos]).iter().map(Part::Splitter).collect()
            }
            Part::Platform(pos) => {
                let floor = self.floor_of(pos).into_iter();
                let loose = floor.filter(|&pos| !self.holds_up(pos));
                loose.map(Part::Platform).collect()
            }
            Part::Duct(pos) => base.ducts.run(pos).iter().map(Part::Duct).collect(),
            Part::Torch(_) => vec![part],
            Part::Behind(pos) => {
                let walls = self.walls_of(pos).into_iter();
                let parts = walls.filter(|&pos| self.parts(pos).contains(&Part::Behind(pos)));
                parts.map(Part::Behind).collect()
            }
            Part::Station(index) => {
                let first = &base.stations[index];
                let along = self.along_with(first);
                let mut same = Vec::new();
                for (i, station) in base.stations.iter().enumerate() {
                    let like = Held::Machine(station.machine).is_like(Held::Machine(first.machine));
                    if like && base.riding != Some(i) {
                        same.push((i, station));
                    }
                }
                let near: Net = if along.is_empty() {
                    let all = same.iter().flat_map(|(_, station)| tiles(station));
                    all.collect::<Net>().reach([first.at])
                } else {
                    along
                };
                let belongs = |station: &Station| match station.machine {
                    _ if near.has(station.at) => true,
                    machine if machine.is_loader() => {
                        station.ends().iter().any(|&end| near.has(end))
                    }
                    Machine::Hatch => around(station.at).any(|pos| near.has(pos)),
                    _ => false,
                };
                let same = same.into_iter().filter(|(_, station)| belongs(station));
                same.map(|(i, _)| Part::Station(i)).collect()
            }
        }
    }

    /// The conveyors that a loader works on, or the ducts that a hatch is on.
    fn along_with(&self, station: &Station) -> Net {
        let base = &self.base;
        match station.machine {
            Machine::Loader | Machine::SteelLoader => {
                let mut line = Vec::new();
                for end in station.ends() {
                    for upright in [false, true] {
                        line.extend(base.belts.line_along(end, upright));
                    }
                }
                line.into_iter().map(|(pos, _)| pos).collect()
            }
            Machine::Hatch => {
                let ducts = around(station.at).filter(|&pos| base.ducts.has(pos));
                let runs = ducts.flat_map(|pos| base.ducts.run(pos).iter().collect::<Vec<_>>());
                runs.collect()
            }
            _ => Net::default(),
        }
    }

    /// Does what the mouse asks of the wrench.
    pub(crate) fn work_wrench(&mut self, input: &InputFrame<Act>) {
        if input.pressed(Act::Dig) {
            self.stroke = self.click_off(input.held(Act::Whole));
            return;
        }
        let Stroke::Wrench { last, kit } = self.stroke else {
            return;
        };
        // Whatever the pointer passes comes off as well, if it is of the same kind.
        let (mut kit, mut last) = (kit, last);
        let mut some = false;
        for pos in walk(last, self.aimed()).take(FAST) {
            let way = Way::between(last, pos);
            last = pos;
            let small = |part: &Part| match self.kit_of(*part) {
                Held::Machine(machine) => machine.is_small(),
                _ => true,
            };
            let mut parts = self.parts(pos);
            parts.retain(|part| {
                small(part) && kit.is_none_or(|kit| kit.is_like(self.kit_of(*part)))
            });
            let along = |part: &&Part| match part {
                // At a crossing the one that it goes along.
                Part::Belt { upright, .. } => way.is_some_and(|way| way.upright() == *upright),
                _ => true,
            };
            let part = parts.iter().find(along).or(parts.first());
            if let Some(&part) = part {
                kit = Some(self.kit_of(part));
                self.take_off(vec![part]);
                some = true;
            }
        }
        if some {
            self.say(Noise::Place, last.center(), Kind::AIR);
        }
        self.stroke = Stroke::Wrench { last, kit };
    }

    /// Takes off what is pointed at. Returns what the button is up to from then on.
    fn click_off(&mut self, whole: bool) -> Stroke {
        let Some(pos) = self.touched().filter(|_| !self.base.has_window()) else {
            return Stroke::Spent;
        };
        let parts = self.takes(whole);
        let Some(&first) = parts.first() else {
            if on(&self.base.stations, pos).is_some() || self.has_platform(pos) {
                self.say(Noise::Refuse, self.body.pos, Kind::AIR);
                return Stroke::Spent;
            }
            return Stroke::Wrench {
                last: pos,
                kit: None,
            };
        };
        let kit = self.kit_of(first);
        let big = matches!(kit, Held::Machine(machine) if !machine.is_small());
        self.take_off(parts);
        let noise = if big { Noise::Build } else { Noise::Place };
        self.say(noise, pos.center(), Kind::AIR);
        if big || whole {
            Stroke::Spent
        } else {
            Stroke::Wrench {
                last: pos,
                kit: Some(kit),
            }
        }
    }

    /// Takes all of these off, and what is in them.
    fn take_off(&mut self, parts: Vec<Part>) {
        let mut stations = Vec::new();
        for part in parts {
            match part {
                Part::Belt { pos, upright } => {
                    if let Some(lane) = self.base.belts.take_up_lane(pos, upright) {
                        self.keep(&lane);
                    }
                }
                Part::Splitter(pos) => {
                    self.base.sorts.remove(&pos);
                    for lane in self.base.belts.take_up(pos) {
                        self.keep(&lane);
                    }
                }
                Part::Platform(pos) => _ = self.take_platform(pos),
                Part::Duct(pos) => {
                    if self.base.ducts.take_up(pos) {
                        self.give(self.duct);
                    }
                }
                Part::Torch(pos) => {
                    self.grid.set_front(pos, Kind::AIR);
                }
                Part::Behind(pos) => _ = self.bare(pos),
                Part::Station(index) => stations.push(index),
            }
        }
        // The last one first, because those after one move up.
        stations.sort_unstable();
        for index in stations.into_iter().rev() {
            self.pack_up(index);
        }
        self.join();
    }

    /// Shows what the wrench would take now, or what would become better by what is in
    /// hand.
    pub(crate) fn mark(&mut self, input: &InputFrame<Act>) {
        let whole = input.held(Act::Whole);
        self.marks = match KIT[self.held].1 {
            _ if self.stroke != Stroke::None || self.base.has_window() => Vec::new(),
            Held::Wrench => self.takes(whole),
            _ => self.betterable(whole),
        };
    }
}

/// The tiles of a station.
fn tiles(station: &Station) -> impl Iterator<Item = TilePos> {
    let [w, h] = station.machine.size();
    let at = station.at;
    (0..w).flat_map(move |x| (0..h).map(move |y| at.offset(x, y)))
}
