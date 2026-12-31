//! What holds the machines up, so that the player hears of it.

use oxel_inventory::ItemId;
use oxel_inventory::container::Stack;
use oxel_tiles::{Joint, Kind, Lane, Rank, TilePos, Way};
use serde::{Deserialize, Serialize};

use crate::base::{Machine, Station};
use crate::flow::{MINUTE, Span};
use crate::game::{Mine, Noise};
use crate::hatch::{Pick, behind};
use crate::items::Group;
use crate::rig::Bore;

/// Ticks between two looks at everything.
const LOOK: u64 = 20;
/// Storage runs low once it has coal for fewer minutes than this.
const LOW: f64 = 10.0;
/// How much more coal has to go in a minute than comes, for storage to run low. Less
/// is just how it comes and goes.
const LOSS: f64 = 1.0;

/// What can be wrong with a machine or a conveyor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Trouble {
    /// It is out of coal.
    Cold,
    /// There is no room for what it makes.
    Full,
    /// It isn't good enough for what is below it.
    Hard,
    /// A furnace has nothing to smelt.
    Idle,
    /// This rides on a conveyor, and nothing there ever takes it.
    Stuck(ItemId),
    /// Storage will be out of coal soon.
    Low,
}

impl Trouble {
    /// Ticks that it has to go on before it counts.
    fn grace(self) -> u64 {
        match self {
            Self::Hard => 60,
            Self::Cold | Self::Full | Self::Low => 300,
            Self::Stuck(_) => 600,
            Self::Idle => MINUTE,
        }
    }
}

/// Something that is wrong.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Case {
    pub what: Trouble,
    /// When it began, as [`crate::flow::Flow::ticks`] was.
    since: u64,
}

/// What the player hears of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Report {
    /// The top left tile of the machine, or the conveyor's.
    pub at: TilePos,
    /// The machine, as an index into [`crate::base::Base::stations`].
    pub station: Option<usize>,
    pub what: Trouble,
    /// Ticks since it began.
    pub ticks: u64,
    /// What would be made if it weren't for that, and how much a minute.
    pub cost: Option<(ItemId, f64)>,
    /// Whether the player should do something about it. Otherwise the machine just
    /// waits.
    pub urgent: bool,
    /// Whether the player doesn't care.
    pub muted: bool,
}

impl Mine {
    /// What is wrong with a machine at this moment.
    pub fn trouble(&self, station: &Station) -> Option<Trouble> {
        match station.machine {
            Machine::Rig => match self.bore(station) {
                Bore::Digging => None,
                Bore::Cold => Some(Trouble::Cold),
                Bore::Full => Some(Trouble::Full),
                Bore::Hard => Some(Trouble::Hard),
            },
            Machine::Furnace | Machine::BlastFurnace => {
                let Some(recipe) = station.recipe(&self.recipes) else {
                    return Some(Trouble::Idle);
                };
                let batch = Stack::new(recipe.makes.0, recipe.makes.1);
                let last = station.melted(recipe) + 1 >= recipe.takes.1;
                if last && !station.store.can_make(&self.items, &[batch]) {
                    Some(Trouble::Full)
                } else if station.lacks_coal(recipe) {
                    Some(Trouble::Cold)
                } else {
                    None
                }
            }
            Machine::Post => (!station.has_coal()).then_some(Trouble::Cold),
            Machine::Pod => self.runs_low().then_some(Trouble::Low),
            Machine::Winch
            | Machine::Lab
            | Machine::Loader
            | Machine::SteelLoader
            | Machine::Hatch
            | Machine::Door => None,
        }
    }

    /// The minutes until no more coal comes out of storage, if more goes out than comes
    /// in.
    pub fn coal_lasts(&self) -> Option<f64> {
        let coal = self.items.find("coal")?;
        let [made, used] = self.base.flow.rate(coal, Span::Ten);
        let there = self.base.stations.first()?.store.count(coal);
        let there = there.saturating_sub(self.coal_left(coal).unwrap_or(0));
        (used - made > LOSS).then_some(there as f64 / (used - made))
    }

    /// How much coal is still in storage when the first hatch or loader there runs dry.
    /// `None` if none takes any.
    fn coal_left(&self, coal: ItemId) -> Option<u64> {
        let stations = &self.base.stations;
        let lets_out = |station: &&Station| match station.machine {
            Machine::Hatch if station.host == Some(0) => station.outlet.line.iter().any(|pick| {
                matches!(pick, Pick::Item(item) if *item == coal) || *pick == Pick::Any(Group::Fuel)
            }),
            Machine::Loader | Machine::SteelLoader => {
                let slot = &station.store.slots()[0];
                slot.filter.is_some()
                    && slot.takes(&self.items, coal)
                    && behind(stations, station.ends()[0]) == Ok(Some(0))
            }
            _ => false,
        };
        let left = |station: &Station| match station.machine {
            Machine::Hatch => station.outlet.least(&self.base.keeps, coal),
            _ => 0,
        };
        stations.iter().filter(lets_out).map(left).max()
    }

    /// Whether coal leaves storage by itself, and won't for much longer.
    fn runs_low(&self) -> bool {
        let coal = self.items.find("coal");
        // A few minutes tell nothing yet.
        self.base.flow.ticks >= 3 * MINUTE
            && self.coal_lasts().is_some_and(|minutes| minutes < LOW)
            && coal.is_some_and(|coal| self.coal_left(coal).is_some())
    }

    /// Whether what is on a tile, or a machine there, ever takes an item from a
    /// conveyor.
    fn swallows(&self, pos: TilePos, item: ItemId) -> bool {
        let to = behind(&self.base.stations, pos).ok().flatten();
        to.is_some_and(|i| self.base.stations[i].would_take(&self.items, item))
    }

    /// Whether a loader ever takes an item from a tile.
    fn is_loaded(&self, pos: TilePos, item: ItemId) -> bool {
        self.base.stations.iter().any(|station| {
            if !station.machine.is_loader() || station.ends()[0] != pos {
                return false;
            }
            let to = station.ends()[1];
            station.store.slots()[0].takes(&self.items, item)
                && (self.base.belts.has(to) || self.swallows(to, item))
        })
    }

    /// Whether what lies still on a conveyor will never leave it.
    fn is_stuck(&self, pos: TilePos, lane: &Lane<ItemId>, item: ItemId) -> bool {
        let belts = &self.base.belts;
        if lane.splits {
            let sides = lane.sides();
            let side = |way: Way| sides.map(|sides| &sides[way as usize]);
            let names = |way: Way| side(way).is_some_and(|side| side.only.contains(&item));
            let kept = Way::ALL
                .into_iter()
                .any(|way| names(way) && side(way).is_some_and(|side| side.keeps));
            let lets = |way: Way| {
                let plain = side(way).is_none_or(|side| side.only.is_empty());
                let last = side(way).is_some_and(|side| side.rank == Rank::Last);
                names(way) || plain && (!kept || last)
            };
            return !Way::ALL.into_iter().any(|way| {
                let out = matches!(belts.joint(pos, way), Some(Joint::Out | Joint::Both));
                let out = out || self.swallows(way.after(pos), item);
                out && lane.leads(way) && lets(way)
            });
        }
        let next = lane.way.after(pos);
        let crosses = belts.lanes(next).count() > 1;
        let goes_on = belts.lanes(next).any(|to| {
            if to.splits {
                to.leads(lane.way.back())
            } else if crosses || to.closed {
                to.way == lane.way
            } else {
                to.way != lane.way.back()
            }
        });
        if goes_on || self.swallows(next, item) {
            return false;
        }
        let line = belts.line_along(pos, lane.way.upright());
        !line.iter().any(|&(pos, _)| self.is_loaded(pos, item))
    }

    /// Looks at everything now and then, and remembers what is wrong for how long.
    pub(crate) fn look_for_trouble(&mut self) {
        let now = self.base.flow.ticks;
        if !now.is_multiple_of(LOOK) {
            return;
        }
        let stations = self.base.stations.iter();
        let mut found: Vec<(TilePos, Trouble)> = stations
            .filter_map(|station| Some((station.at, self.trouble(station)?)))
            .collect();
        for (pos, lane) in self.base.belts.iter() {
            if let Some(ride) = lane.ride.as_ref().filter(|ride| ride.went == 0)
                && self.is_stuck(pos, lane, ride.item)
            {
                found.push((pos, Trouble::Stuck(ride.item)));
            }
        }
        let old = std::mem::take(&mut self.base.flow.cases);
        let cases = found.into_iter().map(|(pos, what)| {
            let before = old.get(&pos).filter(|case| case.what == what);
            (pos, before.copied().unwrap_or(Case { what, since: now }))
        });
        self.base.flow.cases = cases.collect();
        let (belts, stations) = (&self.base.belts, &self.base.stations);
        let stands = |pos: &TilePos| belts.has(*pos) || stations.iter().any(|s| s.at == *pos);
        self.base.flow.muted.retain(stands);

        // Those that count from now on.
        let fresh = |report: &Report| report.ticks < report.what.grace() + LOOK && report.urgent;
        let mut fresh: Vec<Report> = self.reports().into_iter().filter(fresh).collect();
        for report in &fresh {
            if let Some((item, _)) = report.cost {
                self.base.flow.note_break(item, report.what);
            }
        }
        fresh.retain(|report| !report.muted);
        if !fresh.is_empty() {
            self.say(Noise::Alarm, self.body.pos, Kind::AIR);
        }
    }

    /// Everything that has been wrong for a while. What the player should do
    /// something about comes first, and of that what costs the most.
    pub fn reports(&self) -> Vec<Report> {
        let flow = &self.base.flow;
        let cases = flow.cases.iter().filter_map(|(&at, case)| {
            let ticks = flow.ticks.saturating_sub(case.since);
            if ticks < case.what.grace() {
                return None;
            }
            let mut stations = self.base.stations.iter();
            let station = stations.position(|station| station.at == at);
            let cost = station.and_then(|i| self.would_make(&self.base.stations[i]));
            let cost = cost.filter(|_| !matches!(case.what, Trouble::Idle | Trouble::Low));
            let fuel = |item| self.items.get(item)?.kind.group;
            let urgent = match case.what {
                Trouble::Idle => false,
                // There is just enough coal everywhere.
                Trouble::Full => cost.and_then(|(item, _)| fuel(item)) != Some(Group::Fuel),
                Trouble::Cold => {
                    station.is_none_or(|i| self.base.stations[i].machine != Machine::Post)
                }
                Trouble::Hard | Trouble::Stuck(_) | Trouble::Low => true,
            };
            Some(Report {
                at,
                station,
                what: case.what,
                ticks,
                cost,
                urgent,
                muted: flow.muted.contains(&at),
            })
        });
        let mut reports: Vec<Report> = cases.collect();
        let loss = |report: &Report| {
            report.cost.map_or(0, |(item, rate)| {
                (rate * self.worth(item) as f64 * 100.0) as u64
            })
        };
        reports.sort_by_key(|report| {
            let last = (report.muted, !report.urgent);
            (last, std::cmp::Reverse(loss(report)), report.at)
        });
        reports
    }

    /// What a machine makes a minute when nothing is wrong.
    pub fn would_make(&self, station: &Station) -> Option<(ItemId, f64)> {
        let minute = MINUTE as f64;
        match station.machine {
            Machine::Rig => {
                let (item, ticks) = self.yields(station)?;
                Some((item, minute / f64::from(ticks)))
            }
            Machine::Furnace | Machine::BlastFurnace => {
                let recipe = station.recipe(&self.recipes)?;
                let (item, count) = recipe.makes;
                Some((item, count as f64 * minute / f64::from(recipe.ticks)))
            }
            _ => None,
        }
    }

    /// Whether two reports say the same of machines of the same kind.
    pub fn alike(&self, a: &Report, b: &Report) -> bool {
        let kind = |report: &Report| {
            let machine = report.station.map(|i| self.base.stations[i].machine);
            let item = report.cost.map(|(item, _)| item);
            (machine, item, report.what, report.muted)
        };
        kind(a) == kind(b)
    }

    /// Mutes the trouble at a tile and all that is like it, or no longer does. Returns
    /// whether there is any.
    pub(crate) fn mute(&mut self, at: TilePos) -> bool {
        let reports = self.reports();
        let Some(one) = reports.iter().find(|report| report.at == at) else {
            return false;
        };
        let same = reports.iter().filter(|report| self.alike(one, report));
        let same: Vec<TilePos> = same.map(|report| report.at).collect();
        let muted = &mut self.base.flow.muted;
        if one.muted {
            muted.retain(|at| !same.contains(at));
        } else {
            muted.extend(same);
        }
        true
    }
}
