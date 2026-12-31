//! What the machines make and use, minute by minute. What the robot digs, carries
//! and builds is not part of it.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use oxel_inventory::ItemId;
use oxel_tiles::TilePos;
use serde::{Deserialize, Serialize};

use crate::trouble::{Case, Trouble};

/// Ticks in a minute.
pub const MINUTE: u64 = 3600;
/// How many ticks go into each part of a track, and how many parts it keeps. The
/// first has six more than ten minutes for a mean over the last one.
const TRACKS: [(u64, usize); 3] = [(600, 66), (MINUTE, 63), (10 * MINUTE, 240)];
/// How many breaks it remembers.
const BREAKS: usize = 24;

/// How much of each item was made and used.
type Counts = BTreeMap<ItemId, [u32; 2]>;

/// What came and went, in parts of the same length.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Track {
    /// The parts that are over, the latest at the end.
    done: VecDeque<Counts>,
    /// The part that is still going on.
    now: Counts,
}

/// How far back to look.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Span {
    Minute,
    #[default]
    Ten,
    Hour,
    All,
}

impl Span {
    /// All of them, the shortest first.
    pub const ALL: [Self; 4] = [Self::Minute, Self::Ten, Self::Hour, Self::All];

    /// The track with the parts for it, how many of them it takes, and over how many
    /// of them each point of a line is a mean.
    fn parts(self, ticks: u64) -> (usize, usize, usize) {
        match self {
            Self::Minute => (0, 6, 6),
            Self::Ten => (0, 60, 6),
            Self::Hour => (1, 60, 3),
            // The finest that goes back to the start.
            Self::All if ticks <= 10 * MINUTE => (0, 60, 6),
            Self::All if ticks <= 60 * MINUTE => (1, 60, 3),
            Self::All => (2, TRACKS[2].1, 1),
        }
    }
}

/// Something that stopped, for the graph.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Break {
    /// When, as [`Flow::ticks`] was.
    pub at: u64,
    /// What isn't made since then.
    pub item: ItemId,
    pub what: Trouble,
}

/// What the machines made and used, and what holds them up.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Flow {
    /// The ticks that it has counted.
    pub ticks: u64,
    tracks: [Track; 3],
    /// All there ever was.
    all: BTreeMap<ItemId, [u64; 2]>,
    /// What is wrong where, and since when.
    pub(crate) cases: BTreeMap<TilePos, Case>,
    /// The machines whose troubles the player doesn't care about.
    pub(crate) muted: BTreeSet<TilePos>,
    /// What stopped, the latest at the end.
    pub breaks: VecDeque<Break>,
}

impl Flow {
    fn note(&mut self, item: ItemId, count: u64, side: usize) {
        let few = u32::try_from(count).unwrap_or(u32::MAX);
        for track in &mut self.tracks {
            let sum = &mut track.now.entry(item).or_default()[side];
            *sum = sum.saturating_add(few);
        }
        let sum = &mut self.all.entry(item).or_default()[side];
        *sum = sum.saturating_add(count);
    }

    /// Counts what a machine made.
    pub(crate) fn made(&mut self, item: ItemId, count: u64) {
        self.note(item, count, 0);
    }

    /// Counts what a machine used up.
    pub(crate) fn used(&mut self, item: ItemId, count: u64) {
        self.note(item, count, 1);
    }

    /// Goes on by a tick.
    pub(crate) fn tick(&mut self) {
        self.ticks += 1;
        for (track, (every, most)) in self.tracks.iter_mut().zip(TRACKS) {
            if self.ticks.is_multiple_of(every) {
                track.done.push_back(std::mem::take(&mut track.now));
                let old = track.done.len().saturating_sub(most);
                track.done.drain(..old);
            }
        }
    }

    pub(crate) fn note_break(&mut self, item: ItemId, what: Trouble) {
        let at = self.ticks;
        self.breaks.push_back(Break { at, item, what });
        let old = self.breaks.len().saturating_sub(BREAKS);
        self.breaks.drain(..old);
    }

    /// How much of an item was made and used in a minute, on average.
    pub fn rate(&self, item: ItemId, span: Span) -> [f64; 2] {
        let per = |sum: [u64; 2], ticks: u64| {
            let minutes = ticks.max(1) as f64 / MINUTE as f64;
            sum.map(|sum| sum as f64 / minutes)
        };
        if span == Span::All {
            return per(self.total(item), self.ticks);
        }
        let (track, parts, _) = span.parts(self.ticks);
        let every = TRACKS[track].0;
        let track = &self.tracks[track];
        let last = track.done.iter().rev().take(parts);
        let some = last.chain([&track.now]).filter_map(|part| part.get(&item));
        let sum = some.fold([0; 2], |sum, part| {
            [sum[0] + u64::from(part[0]), sum[1] + u64::from(part[1])]
        });
        let whole = track.done.len().min(parts) as u64;
        per(sum, whole * every + self.ticks % every)
    }

    /// How much of an item was ever made and used.
    pub fn total(&self, item: ItemId) -> [u64; 2] {
        self.all.get(&item).copied().unwrap_or_default()
    }

    /// Whether any of an item was made or used in that time.
    pub fn has(&self, item: ItemId, span: Span) -> bool {
        self.rate(item, span).iter().any(|&rate| rate > 0.0)
    }

    /// How much of an item was made a minute, and used, from long ago until now. The
    /// points are as far apart as [`Flow::step`] says. There are fewer if it hasn't
    /// counted for so long.
    pub fn line(&self, item: ItemId, span: Span) -> Vec<[f64; 2]> {
        let (track, parts, over) = span.parts(self.ticks);
        let minutes = TRACKS[track].0 as f64 / MINUTE as f64;
        let done = &self.tracks[track].done;
        let count = |i: usize| done[i].get(&item).copied().unwrap_or_default();
        let first = done.len().saturating_sub(parts + 1);
        let point = |i: usize| {
            let from = (i + 1).saturating_sub(over);
            let sum = (from..=i).map(count).fold([0.0; 2], |sum, part| {
                [sum[0] + f64::from(part[0]), sum[1] + f64::from(part[1])]
            });
            sum.map(|sum| sum / (minutes * (i + 1 - from) as f64))
        };
        (first..done.len()).map(point).collect()
    }

    /// The ticks between two points of such a line, and from the last one until now.
    pub fn step(&self, span: Span) -> [u64; 2] {
        let every = TRACKS[span.parts(self.ticks).0].0;
        [every, self.ticks % every]
    }

    /// The ticks that a graph over this time goes back.
    pub fn reach(&self, span: Span) -> u64 {
        match span {
            Span::Minute => MINUTE,
            Span::Ten => 10 * MINUTE,
            Span::Hour => 60 * MINUTE,
            Span::All => {
                let (track, parts, _) = span.parts(self.ticks);
                self.ticks.clamp(MINUTE, TRACKS[track].0 * parts as u64)
            }
        }
    }

    /// Gives items the numbers that they have now.
    pub(crate) fn renumber(&mut self, now: impl Fn(ItemId) -> Option<ItemId>) {
        let parts = |counts: &mut Counts| {
            let old = std::mem::take(counts).into_iter();
            *counts = old.filter_map(|(id, n)| Some((now(id)?, n))).collect();
        };
        for track in &mut self.tracks {
            track.done.iter_mut().for_each(parts);
            parts(&mut track.now);
        }
        let all = std::mem::take(&mut self.all).into_iter();
        self.all = all.filter_map(|(id, n)| Some((now(id)?, n))).collect();
        self.cases.retain(|_, case| match &mut case.what {
            Trouble::Stuck(item) => now(*item).map(|id| *item = id).is_some(),
            _ => true,
        });
        self.breaks.retain_mut(|gap| match now(gap.item) {
            Some(id) => {
                gap.item = id;
                true
            }
            None => false,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORE: ItemId = ItemId(3);

    fn run(flow: &mut Flow, minutes: u64, a_minute: u64) {
        for tick in 0..minutes * MINUTE {
            if a_minute > 0 && tick % (MINUTE / a_minute) == 0 {
                flow.made(ORE, 1);
            }
            flow.tick();
        }
    }

    #[test]
    fn it_tells_how_much_comes_in_a_minute() {
        let mut flow = Flow::default();
        assert_eq!(flow.rate(ORE, Span::Ten), [0.0; 2]);
        assert!(flow.line(ORE, Span::Ten).is_empty());
        run(&mut flow, 2, 12);
        for span in Span::ALL {
            assert_eq!(flow.rate(ORE, span), [12.0, 0.0], "{span:?}");
        }
        run(&mut flow, 100, 6);
        for (span, rate) in [(Span::Minute, 6.0), (Span::Ten, 6.0), (Span::Hour, 6.0)] {
            assert_eq!(flow.rate(ORE, span)[0], rate, "{span:?}");
        }
        assert_eq!(flow.total(ORE), [624, 0]);
        run(&mut flow, 1, 0);
        assert_eq!(flow.rate(ORE, Span::Minute)[0], 0.0);
        assert!(!flow.has(ORE, Span::Minute) && flow.has(ORE, Span::Ten));
    }

    #[test]
    fn a_line_goes_back_as_far_as_there_is_something() {
        let mut flow = Flow::default();
        run(&mut flow, 5, 12);
        let line = flow.line(ORE, Span::Ten);
        assert_eq!(line.len(), 30);
        assert!(line.iter().all(|point| (point[0] - 12.0).abs() < 1e-9));
        assert_eq!(flow.reach(Span::All), 5 * MINUTE);
        run(&mut flow, 90, 12);
        for (span, points) in [(Span::Minute, 7), (Span::Ten, 61), (Span::Hour, 61)] {
            assert_eq!(flow.line(ORE, span).len(), points, "{span:?}");
        }
        assert_eq!(flow.line(ORE, Span::All).len(), 9);
        assert_eq!(flow.step(Span::All), [10 * MINUTE, 5 * MINUTE]);
    }

    #[test]
    fn items_that_are_gone_are_forgotten() {
        let mut flow = Flow::default();
        flow.made(ORE, 2);
        flow.used(ItemId(4), 1);
        flow.note_break(ItemId(4), Trouble::Cold);
        flow.tick();
        flow.renumber(|id| (id == ORE).then_some(ItemId(9)));
        assert_eq!(flow.total(ItemId(9)), [2, 0]);
        assert_eq!(flow.total(ItemId(4)), [0, 0]);
        assert!(flow.breaks.is_empty() && !flow.has(ORE, Span::All));
    }
}
