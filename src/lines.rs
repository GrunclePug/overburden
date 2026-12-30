//! What conveyors, splitters and loaders look like, and what rides on them.

use oxel_2d::glam::DVec2;
use oxel_2d::{Art, ArtError, Frame, Sprite, SpriteId, srgb_rgb};
use oxel_core::libm;
use oxel_inventory::ItemId;
use oxel_tiles::{Belts, Joint, Lane, TilePos, Way};

use overburden::base::{Machine, Station};
use overburden::belts::{SPEED, SWING};
use overburden::game::{Held, KIT, Mine};
use overburden::setup::{Copied, Fixture, Sides};

use crate::sides;
use crate::smoke::PIXEL;

/// How far the hand of a loader is from its middle, in tiles.
const REACH: f64 = 1.0;
/// Red light on what can't go where it is.
const NO: [f32; 4] = [1.0, 0.35, 0.3, 0.55];
const YES: [f32; 4] = [1.0, 1.0, 1.0, 0.6];

type Lanes = Belts<ItemId>;

/// The pictures.
pub struct Lines {
    /// Level and upright.
    belt: [SpriteId; 2],
    /// Corners, by the edges they join: left and down, and then clockwise.
    bend: [SpriteId; 4],
    /// Arrows, by [`Way`].
    arrow: [SpriteId; 4],
    splitter: SpriteId,
    crossing: SpriteId,
    loader: SpriteId,
    arm: SpriteId,
    /// The picture of each item on a belt, a piece out of the ground or a bar, and
    /// its colour.
    pieces: Vec<(SpriteId, [f32; 4])>,
    /// Ticks that the belts have run.
    run: u32,
}

/// The way as an offset of one tile.
fn step(way: Way) -> DVec2 {
    let (x, y) = way.step();
    DVec2::new(f64::from(x), f64::from(y))
}

/// A colour of the interface.
fn shade(color: u32) -> [f32; 4] {
    let [_, r, g, b] = color.to_be_bytes();
    srgb_rgb(r, g, b)
}

fn tinted(tint: [f32; 4]) -> Sprite {
    Sprite {
        tint,
        ..Sprite::default()
    }
}

/// Whether something comes onto a tile this way.
fn fed(belts: &Lanes, pos: TilePos, way: Way) -> bool {
    let mut lanes = belts.lanes(way.back().after(pos));
    lanes.any(|lane| lane.splits || lane.way == way)
}

/// Whether what leaves a tile this way gets anywhere.
fn goes_on(game: &Mine, pos: TilePos, way: Way) -> bool {
    let to = way.after(pos);
    game.base.belts.has(to) || game.base.stations.iter().any(|station| station.covers(to))
}

impl Lines {
    /// `pieces` are the colours of the items.
    pub fn new(art: &Art, game: &Mine, pieces: &[[f32; 4]]) -> Result<Self, ArtError> {
        let ride = [art.sprite("ride")?, art.sprite("ride_bar")?];
        let look = |(id, item): (ItemId, &oxel_inventory::Item<overburden::items::Item>)| {
            // Coal is as dark as the belt.
            let color = match &*item.name {
                "coal" => srgb_rgb(0x66, 0x6c, 0x82),
                _ => pieces[id.0 as usize],
            };
            (ride[usize::from(item.kind.tile.is_none())], color)
        };
        Ok(Self {
            belt: [art.sprite("belt_0")?, art.sprite("belt_1")?],
            bend: [
                art.sprite("belt_left_down")?,
                art.sprite("belt_up_left")?,
                art.sprite("belt_right_up")?,
                art.sprite("belt_down_right")?,
            ],
            arrow: [
                art.sprite("belt_arrow_0")?,
                art.sprite("belt_arrow_1")?,
                art.sprite("belt_arrow_2")?,
                art.sprite("belt_arrow_3")?,
            ],
            splitter: art.sprite("splitter")?,
            crossing: art.sprite("crossing")?,
            loader: art.sprite("loader")?,
            arm: art.sprite("loader_arm")?,
            pieces: game.items.iter().map(look).collect(),
            run: 0,
        })
    }

    /// Runs the belts for a tick.
    pub fn tick(&mut self) {
        self.run = (self.run + u32::from(SPEED)) % u32::from(Lanes::LONG);
    }

    /// The small one in the robot's hand.
    pub fn small(&self, held: Held) -> SpriteId {
        match held {
            Held::Belt => self.belt[0],
            Held::Splitter => self.splitter,
            _ => self.loader,
        }
    }

    /// The belts, with everything on them.
    pub fn draw(&self, game: &Mine, alpha: f64, frame: &mut Frame<'_>) {
        let belts = &game.base.belts;
        if belts.is_empty() {
            return;
        }
        let (first, last) = frame.view.tiles();
        let seen = |pos: TilePos| {
            (first.x - 1..=last.x + 1).contains(&pos.x)
                && (first.y - 1..=last.y + 1).contains(&pos.y)
        };
        // Where two cross, the level one goes over the other.
        let lanes = belts.iter().filter(|&(pos, _)| seen(pos));
        let (over, under): (Vec<_>, Vec<_>) =
            lanes.partition(|&(pos, lane)| !lane.way.upright() && belts.lanes(pos).count() > 1);
        for &(pos, lane) in &under {
            self.belt(game, pos, lane, frame);
        }
        for &(pos, lane) in &under {
            self.arrows(game, pos, lane, alpha, frame);
        }
        let rides = || under.iter().chain(&over);
        for &(pos, lane) in rides() {
            self.ride(pos, lane, true, alpha, frame);
        }
        for &(pos, lane) in &over {
            self.belt(game, pos, lane, frame);
            self.arrows(game, pos, lane, alpha, frame);
            // A bridge, with a tunnel under it.
            frame.sprite(self.crossing, pos.center(), Sprite::default());
        }
        for &(pos, lane) in rides() {
            self.ride(pos, lane, false, alpha, frame);
        }
        for &(pos, lane) in under.iter().filter(|(_, lane)| lane.splits) {
            frame.sprite(self.splitter, pos.center(), Sprite::default());
            if let Some(sides) = lane.sides() {
                let leads = |way| belts.joint(pos, way) != Some(Joint::In);
                self.marks(sides, leads, pos.center(), frame);
            }
        }
    }

    /// Lights on the sides of a splitter: the colours of what leaves only there,
    /// and at the very edge whether that side goes first or last.
    fn marks(&self, sides: &Sides, leads: impl Fn(Way) -> bool, mid: DVec2, frame: &mut Frame<'_>) {
        for (way, side) in Way::ALL.into_iter().zip(sides) {
            let along = step(way.turned()).abs();
            // So deep and so long, in pixels.
            let mut bar = |out: f64, deep: f64, shift: f64, long: f64, color: [f32; 4]| {
                let size = (step(way).abs() * deep + along * long) * PIXEL;
                let at = mid + (step(way) * out + along * shift) * PIXEL;
                frame.rect(at - size / 2.0, size, color, 0.0);
            };
            if let Some([_, color]) = sides::light(side.rank) {
                bar(4.5, 1.0, 0.0, 6.0, shade(color));
            }
            let mut names = side.only.iter().filter(|_| leads(way));
            let Some(first) = names.next() else {
                continue;
            };
            bar(2.5, 3.0, 0.0, 4.0, srgb_rgb(0x17, 0x14, 0x1f));
            for (item, shift) in [(first, -0.5), (names.next().unwrap_or(first), 0.5)] {
                let (_, color) = self.pieces[item.0 as usize];
                bar(3.0, 2.0, shift, 1.0, color);
            }
        }
    }

    /// The belt on a tile without anything on it.
    fn belt(&self, game: &Mine, pos: TilePos, lane: &Lane<ItemId>, frame: &mut Frame<'_>) {
        let belts = &game.base.belts;
        let mid = pos.center();
        if let Some(from) = belts.bend(pos) {
            frame.sprite(self.bend[bend(from, lane.way)], mid, Sprite::default());
            return;
        }
        let way = lane.way;
        frame.sprite(
            self.belt[usize::from(way.upright())],
            mid,
            Sprite::default(),
        );
        let crosses = belts.lanes(pos).count() > 1;
        // The edge opens where another belt leads in.
        for side in [way.turned(), way.turned().back()] {
            if !crosses && fed(belts, pos, side) {
                let gap = if side.upright() {
                    DVec2::new(0.75, 0.25)
                } else {
                    DVec2::new(0.25, 0.75)
                };
                let at = mid - step(side) * 0.375 - gap / 2.0;
                frame.rect(at, gap, srgb_rgb(0x33, 0x37, 0x46), 1.0);
            }
        }
        // A roller closes a loose end.
        let ends = [
            (way, goes_on(game, pos, way)),
            (way.back(), goes_on(game, pos, way.back())),
        ];
        for (end, joined) in ends {
            if joined || lane.splits {
                continue;
            }
            for (out, color) in [
                (3.5, srgb_rgb(0x76, 0x7d, 0x8c)),
                (2.5, srgb_rgb(0x12, 0x13, 0x1a)),
            ] {
                let size = if end.upright() {
                    DVec2::new(0.75, PIXEL)
                } else {
                    DVec2::new(PIXEL, 0.75)
                };
                let at = mid + step(end) * out * PIXEL - size / 2.0;
                frame.rect(at, size, color, 1.0);
            }
        }
    }

    /// The arrow that runs along a belt.
    fn arrows(
        &self,
        game: &Mine,
        pos: TilePos,
        lane: &Lane<ItemId>,
        alpha: f64,
        frame: &mut Frame<'_>,
    ) {
        if lane.splits {
            return;
        }
        let long = f64::from(Lanes::LONG);
        let along = (f64::from(self.run) + alpha * f64::from(SPEED)) % long / long - 0.5;
        let from = game.base.belts.bend(pos).unwrap_or(lane.way);
        let way = if along < 0.0 { from } else { lane.way };
        // It doesn't stick out of a loose end.
        let end = if along < 0.0 { way.back() } else { way };
        if along.abs() > 0.3 && !goes_on(game, pos, end) {
            return;
        }
        let mid = pos.center() + step(way) * along;
        frame.sprite(self.arrow[way as usize], mid, Sprite::default());
    }

    /// What is on a belt, if it is going up or down or else is not `upright`.
    fn ride(
        &self,
        pos: TilePos,
        lane: &Lane<ItemId>,
        upright: bool,
        alpha: f64,
        frame: &mut Frame<'_>,
    ) {
        let Some(ride) = &lane.ride else {
            return;
        };
        let at = ride.offset(lane.way, alpha);
        if (at.y != 0.0) == upright {
            let (picture, tint) = self.pieces[ride.item.0 as usize];
            frame.sprite(picture, pos.center() + at, tinted(tint));
        }
    }

    /// The loaders, which reach over what stands beside them.
    pub fn draw_loaders(&self, game: &Mine, frame: &mut Frame<'_>) {
        for station in &game.base.stations {
            if station.machine != Machine::Loader {
                continue;
            }
            let mid = station.middle();
            let (way, swing) = (station.way, Self::swing(station));
            frame.sprite(self.loader, mid, Sprite::default());
            if let Some(item) = station.grips() {
                let (picture, tint) = self.pieces[item.0 as usize];
                frame.sprite(picture, mid + hand(way, swing), tinted(tint));
            }
            self.arm(mid, way, swing, [1.0; 4], frame);
            if let Some(item) = station.picks(&game.items) {
                self.picks(item, mid, frame);
            }
        }
    }

    /// The light of a loader, which says what it takes.
    fn picks(&self, item: ItemId, mid: DVec2, frame: &mut Frame<'_>) {
        let (_, color) = self.pieces[item.0 as usize];
        let dark = srgb_rgb(0x17, 0x14, 0x1f);
        frame.rect(mid - 1.5 * PIXEL, DVec2::splat(3.0 * PIXEL), dark, 0.0);
        frame.rect(mid - PIXEL, DVec2::splat(2.0 * PIXEL), color, 0.0);
    }

    /// How far the arm of a loader has swung, from 0 to 1.
    fn swing(station: &Station) -> f64 {
        let part = f64::from(station.done.min(SWING)) / f64::from(SWING);
        part * part * (3.0 - 2.0 * part)
    }

    fn loader(&self, mid: DVec2, way: Way, swing: f64, tint: [f32; 4], frame: &mut Frame<'_>) {
        frame.sprite(self.loader, mid, tinted(tint));
        self.arm(mid, way, swing, tint, frame);
    }

    fn arm(&self, mid: DVec2, way: Way, swing: f64, tint: [f32; 4], frame: &mut Frame<'_>) {
        let how = Sprite {
            turn: turned(way, swing),
            tint,
            ..Sprite::default()
        };
        frame.sprite(self.arm, mid + hand(way, swing) * 0.5, how);
    }

    /// What of it is in hand, where it would go.
    pub fn ghost(&self, game: &Mine, frame: &mut Frame<'_>) {
        let way = game.base.way;
        let (spot, fits) = match KIT[game.held].1 {
            Held::Machine(Machine::Loader) => game.site(Machine::Loader),
            _ => match game.belt_spot() {
                Some(spot) => spot,
                None => return,
            },
        };
        let tint = if fits { YES } else { NO };
        if Self::points_at(game, spot) {
            return;
        }
        let mid = spot.center();
        match KIT[game.held].1 {
            Held::Belt if !game.base.belts.has(spot) => {
                frame.sprite(self.belt[usize::from(way.upright())], mid, tinted(tint));
                // The way it runs shows in the dark as well.
                let arrow = Sprite {
                    lit: 0.0,
                    ..tinted([tint[0], tint[1], tint[2], 1.0])
                };
                frame.sprite(self.arrow[way as usize], mid, arrow);
            }
            Held::Splitter => {
                frame.sprite(self.splitter, mid, tinted(tint));
                if let Some(Copied::Splitter(sides)) = game.base.stamp(Held::Splitter) {
                    self.marks(sides, |_| true, mid, frame);
                }
            }
            held @ Held::Machine(_) => {
                self.loader(mid, way, 0.0, tint, frame);
                self.lead(mid, way, frame);
                if let Some(Copied::Loader(Some(item))) = game.base.stamp(held) {
                    self.picks(*item, mid, frame);
                }
            }
            _ => {}
        }
    }

    /// Whether there is a loader already.
    fn points_at(game: &Mine, spot: TilePos) -> bool {
        let mut stations = game.base.stations.iter();
        stations.any(|station| station.machine == Machine::Loader && station.at == spot)
    }

    /// Where a loader takes from and puts things.
    fn lead(&self, mid: DVec2, way: Way, frame: &mut Frame<'_>) {
        for side in [-1.0, 1.0] {
            let shining = Sprite {
                lit: 0.0,
                ..tinted([1.0, 1.0, 1.0, 0.9])
            };
            let at = mid + step(way) * side * (REACH + 0.1);
            frame.sprite(self.arrow[way as usize], at, shining);
        }
    }

    /// Where the loader that the player points at takes from and puts things.
    pub fn point(&self, game: &Mine, frame: &mut Frame<'_>) {
        if let Some(Fixture::Loader(index)) = game.fixture() {
            let station = &game.base.stations[index];
            self.lead(station.middle(), station.way, frame);
        }
    }
}

/// The picture for a corner that comes in one way and leaves another.
fn bend(from: Way, way: Way) -> usize {
    // The edges it joins.
    let edges = [from.back(), way];
    let has = |edge| edges.contains(&edge);
    match (has(Way::Left), has(Way::Up)) {
        (true, false) => 0,
        (true, true) => 1,
        (false, true) => 2,
        (false, false) => 3,
    }
}

/// Which way the arm of a loader points, in radians. It goes from the back over
/// the top to the front.
fn turned(way: Way, swing: f64) -> f64 {
    use std::f64::consts::{FRAC_PI_2, PI};
    match way {
        Way::Right => PI + PI * swing,
        Way::Left => -PI * swing,
        Way::Up => FRAC_PI_2 + PI * swing,
        Way::Down => -FRAC_PI_2 + PI * swing,
    }
}

/// Where its hand is, from its middle.
fn hand(way: Way, swing: f64) -> DVec2 {
    let turn = turned(way, swing);
    DVec2::new(libm::cos(turn), libm::sin(turn)) * REACH
}
