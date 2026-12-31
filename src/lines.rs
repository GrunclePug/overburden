//! What conveyors, splitters, loaders, hatches and ducts look like, and what rides
//! on them.

use std::collections::BTreeSet;

use oxel_2d::glam::DVec2;
use oxel_2d::{Art, ArtError, Frame, Sprite, SpriteId, srgb_rgb};
use oxel_core::libm;
use oxel_inventory::{Filter, ItemId};
use oxel_tiles::{Belts, Joint, Lane, Side, TilePos, Way};

use overburden::base::{Machine, Station};
use overburden::belts::{SPEEDS, SWING};
use overburden::game::{Held, KIT, Mine};
use overburden::hatch::Pick;
use overburden::setup::{Copied, Fixture, members, spelled_out};

use crate::necks;
use crate::sides;
use crate::smoke::PIXEL;

/// How far the hand of a loader is from its middle, in tiles.
const REACH: f64 = 1.0;
/// Red light on what can't go where it is.
const NO: [f32; 4] = [1.0, 0.35, 0.3, 0.55];
const YES: [f32; 4] = [1.0, 1.0, 1.0, 0.6];
/// The light on what the wrench would take, and around it.
const OFF: [[f32; 4]; 2] = [[1.0, 0.04, 0.03, 0.42], [1.0, 0.1, 0.07, 1.0]];
/// The same for what would become better.
const BETTER: [[f32; 4]; 2] = [[0.1, 0.45, 1.0, 0.36], [0.3, 0.7, 1.0, 1.0]];
/// Ducts are behind everything, so they are a little darker. They show through
/// that while there is one in hand.
const BEHIND: [f32; 4] = [0.8, 0.8, 0.84, 1.0];
const THROUGH: [f32; 4] = [0.8, 0.95, 1.0, 0.45];
/// The light of a hatch that is on something, and of one that isn't.
const JOINED: u32 = 0x8fdc55;
const LOOSE: u32 = 0xff4a3a;

type Lanes = Belts<ItemId>;

/// What conveyors of one grade look like.
struct Track {
    /// Level and upright.
    belt: [SpriteId; 2],
    /// Corners, by the edges they join: left and down, and then clockwise.
    bend: [SpriteId; 4],
    /// Arrows, by [`Way`].
    arrow: [SpriteId; 4],
    /// The colours of its edge, of the belt itself and of the gap between them.
    colors: [[f32; 4]; 3],
}

impl Track {
    fn new(art: &Art, name: &str, colors: [u32; 3]) -> Result<Self, ArtError> {
        let get = |part: &str| art.sprite(&format!("{name}_{part}"));
        Ok(Self {
            belt: [get("0")?, get("1")?],
            bend: [
                get("left_down")?,
                get("up_left")?,
                get("right_up")?,
                get("down_right")?,
            ],
            arrow: [
                get("arrow_0")?,
                get("arrow_1")?,
                get("arrow_2")?,
                get("arrow_3")?,
            ],
            colors: colors.map(shade),
        })
    }
}

/// The pictures.
pub struct Lines {
    /// By grade.
    tracks: [Track; SPEEDS.len()],
    splitter: SpriteId,
    crossing: SpriteId,
    /// The first ones, and those of steel, each with its arm.
    loaders: [[SpriteId; 2]; 2],
    hatch: SpriteId,
    platform: SpriteId,
    /// What holds the end of a floor on a wall to its left.
    brace: SpriteId,
    /// Level and upright, and where it doesn't just go straight on.
    duct: [SpriteId; 2],
    hub: SpriteId,
    /// The picture of each item on a belt, a piece out of the ground or a bar, and
    /// its colour.
    pieces: Vec<(SpriteId, [f32; 4])>,
    /// Ticks that the belts have run, up to [`Lanes::LONG`].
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

fn mixed(color: [f32; 4], tint: [f32; 4]) -> [f32; 4] {
    std::array::from_fn(|part| color[part] * tint[part])
}

/// Whether a tile shows, or nearly.
fn seen(frame: &Frame<'_>) -> impl Fn(TilePos) -> bool + use<> {
    let (first, last) = frame.view.tiles();
    move |pos| {
        (first.x - 1..=last.x + 1).contains(&pos.x) && (first.y - 1..=last.y + 1).contains(&pos.y)
    }
}

/// Whether a duct joins what is on a tile: the pod or a hatch.
fn opens(game: &Mine, pos: TilePos) -> bool {
    let kind = |station: &Station| matches!(station.machine, Machine::Pod | Machine::Hatch);
    let mut stations = game.base.stations.iter();
    stations.any(|station| kind(station) && station.covers(pos))
}

/// Whether something comes onto a tile this way.
fn fed(belts: &Lanes, pos: TilePos, way: Way) -> bool {
    let mut lanes = belts.lanes(way.back().after(pos));
    lanes.any(|lane| lane.leads(way))
}

/// The way things come onto a conveyor that turns a corner: from another one, or out
/// of a hatch where it begins.
fn corner(game: &Mine, pos: TilePos) -> Option<Way> {
    (game.base.belts.bend(pos)).or_else(|| game.filled_from(pos))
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
            tracks: [
                Track::new(art, "belt", [0x767d8c, 0x333746, 0x12131a])?,
                Track::new(art, "steel_belt", [0x3f8cff, 0x2c3d63, 0x0f1628])?,
            ],
            splitter: art.sprite("splitter")?,
            crossing: art.sprite("crossing")?,
            loaders: [
                [art.sprite("loader")?, art.sprite("loader_arm")?],
                [art.sprite("steel_loader")?, art.sprite("steel_loader_arm")?],
            ],
            hatch: art.sprite("hatch")?,
            platform: art.sprite("platform")?,
            brace: art.sprite("platform_brace")?,
            duct: [art.sprite("duct_0")?, art.sprite("duct_1")?],
            hub: art.sprite("duct_hub")?,
            pieces: game.items.iter().map(look).collect(),
            run: 0,
        })
    }

    /// Runs the belts for a tick.
    pub fn tick(&mut self) {
        self.run = (self.run + 1) % u32::from(Lanes::LONG);
    }

    /// What conveyors of a grade look like.
    fn track(&self, grade: u8) -> &Track {
        &self.tracks[usize::from(grade).min(SPEEDS.len() - 1)]
    }

    /// A loader and its arm.
    fn look(&self, machine: Machine) -> [SpriteId; 2] {
        self.loaders[usize::from(machine == Machine::SteelLoader)]
    }

    /// The small one in the robot's hand.
    pub fn small(&self, held: Held) -> SpriteId {
        match held {
            Held::Belt(grade) => self.track(grade).belt[0],
            Held::Splitter => self.splitter,
            Held::Duct => self.duct[0],
            Held::Platform => self.platform,
            Held::Machine(Machine::Hatch) => self.hatch,
            Held::Machine(machine) => self.look(machine)[0],
            _ => self.loaders[0][0],
        }
    }

    /// The belts, with everything on them.
    pub fn draw(&self, game: &Mine, alpha: f64, frame: &mut Frame<'_>) {
        let belts = &game.base.belts;
        if belts.is_empty() {
            return;
        }
        let seen = seen(frame);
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
                let comes =
                    |way| belts.joint(pos, way) == Some(Joint::In) || game.has_spout(pos, way);
                let leads = |way| lane.leads(way) && !comes(way);
                self.marks(sides, leads, pos.center(), frame);
            }
        }
    }

    /// Lights on the sides of a splitter: the colours of what leaves only there,
    /// and at the very edge whether that side goes first or last or is shut.
    fn marks(
        &self,
        sides: &[Side<ItemId>; 4],
        leads: impl Fn(Way) -> bool,
        mid: DVec2,
        frame: &mut Frame<'_>,
    ) {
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
        let (mid, track) = (pos.center(), self.track(lane.grade));
        let [rim, floor, dark] = track.colors;
        if let Some(from) = corner(game, pos) {
            frame.sprite(track.bend[bend(from, lane.way)], mid, Sprite::default());
            return;
        }
        let way = lane.way;
        frame.sprite(
            track.belt[usize::from(way.upright())],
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
                frame.rect(at, gap, floor, 1.0);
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
            for (out, color) in [(3.5, rim), (2.5, dark)] {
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
        let grade = usize::from(lane.grade).min(SPEEDS.len() - 1);
        let along = (f64::from(self.run) + alpha) * f64::from(SPEEDS[grade]) % long / long - 0.5;
        let from = corner(game, pos).unwrap_or(lane.way);
        let way = if along < 0.0 { from } else { lane.way };
        // It doesn't stick out of a loose end.
        let end = if along < 0.0 { way.back() } else { way };
        if along.abs() > 0.3 && !goes_on(game, pos, end) {
            return;
        }
        let mid = pos.center() + step(way) * along;
        frame.sprite(
            self.track(lane.grade).arrow[way as usize],
            mid,
            Sprite::default(),
        );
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

    /// The platforms, over the conveyors and ducts that go through them.
    pub fn draw_platforms(&self, game: &Mine, frame: &mut Frame<'_>) {
        let (first, last) = frame.view.tiles();
        for y in first.y - 1..=last.y {
            for x in first.x..=last.x {
                let pos = TilePos { x, y };
                if game.has_platform(pos) {
                    self.platform(game, pos, [1.0; 4], frame);
                }
            }
        }
    }

    /// The platform on a tile, with a brace where it meets a wall and an edge where
    /// it ends in the open.
    fn platform(&self, game: &Mine, pos: TilePos, tint: [f32; 4], frame: &mut Frame<'_>) {
        let mid = pos.center();
        let top = DVec2::new(mid.x, f64::from(pos.y));
        frame.sprite(
            self.platform,
            top + DVec2::new(0.0, 2.0 * PIXEL),
            tinted(tint),
        );
        for (way, side) in [(Way::Left, -1.0), (Way::Right, 1.0)] {
            let beside = way.after(pos);
            if game.has_platform(beside) {
                continue;
            }
            if game.grid.solid(&game.tiles, beside) {
                let how = Sprite {
                    flip: side > 0.0,
                    ..tinted(tint)
                };
                let at = top + DVec2::new(side * 2.0, 5.5) * PIXEL;
                frame.sprite(self.brace, at, how);
            } else {
                let at = top + DVec2::new(side * 3.5 - 0.5, 0.0) * PIXEL;
                let color = mixed(shade(0x1A1826), tint);
                frame.rect(at, DVec2::new(1.0, 4.0) * PIXEL, color, 1.0);
            }
        }
    }

    /// The ducts.
    pub fn draw_ducts(&self, game: &Mine, frame: &mut Frame<'_>) {
        self.ducts(game, BEHIND, frame);
        necks::draw(game, BEHIND, frame);
    }

    fn ducts(&self, game: &Mine, tint: [f32; 4], frame: &mut Frame<'_>) {
        let ducts = &game.base.ducts;
        let seen = seen(frame);
        for pos in ducts.iter().filter(|&pos| seen(pos)) {
            let mut joints = ducts.joints(pos);
            for way in Way::ALL {
                joints[way as usize] |= opens(game, way.after(pos));
            }
            self.duct(pos, joints, tint, frame);
        }
    }

    /// The duct on a tile, joined to what is on these sides of it.
    fn duct(&self, pos: TilePos, joints: [bool; 4], tint: [f32; 4], frame: &mut Frame<'_>) {
        let mid = pos.center();
        let joined = |way: Way| joints[way as usize];
        let [level, upright] = [Way::Right, Way::Down].map(|way| {
            let along = joined(way) && joined(way.back());
            along && joints.iter().filter(|&&joint| joint).count() == 2
        });
        if level || upright {
            frame.sprite(self.duct[usize::from(upright)], mid, tinted(tint));
            return;
        }
        frame.sprite(self.hub, mid, tinted(tint));
        for way in Way::ALL.into_iter().filter(|&way| joined(way)) {
            let across = step(way.turned()).abs();
            // The rim of the box opens, with the same shades as the duct beside it.
            for (at, color) in [0xb9c4d0, 0x7d889a, 0x7d889a, 0x4a5162]
                .into_iter()
                .enumerate()
            {
                let at = mid + (step(way) * 3.5 + across * (at as f64 - 1.5)) * PIXEL;
                let color = mixed(shade(color), tint);
                frame.rect(at - PIXEL / 2.0, DVec2::splat(PIXEL), color, 1.0);
            }
        }
    }

    /// The lights of a hatch: what it was told to let out, or whether it is `on`
    /// anything.
    fn lights(&self, game: &Mine, line: &[Pick], on: bool, mid: DVec2, frame: &mut Frame<'_>) {
        let mut colors = Vec::new();
        for pick in line.iter().filter(|_| on) {
            let item = match *pick {
                Pick::Item(item) => Some(item),
                Pick::Any(group) => members(&game.items, group).next().map(|(item, _)| item),
            };
            let color = item.map(|item| self.pieces[item.0 as usize].1);
            colors.extend(color.filter(|color| !colors.contains(color)));
        }
        if colors.is_empty() {
            colors.push(shade(if on { JOINED } else { LOOSE }));
        }
        Self::pips(&colors, mid, frame);
    }

    /// Four lights around a point, in these colours in turn.
    fn pips(colors: &[[f32; 4]], mid: DVec2, frame: &mut Frame<'_>) {
        let places = [(-1.0, -1.0), (0.0, -1.0), (0.0, 0.0), (-1.0, 0.0)];
        for (place, &color) in places.into_iter().zip(colors.iter().cycle()) {
            let at = mid + DVec2::from(place) * PIXEL;
            frame.rect(at, DVec2::splat(PIXEL), color, 0.0);
        }
    }

    /// The hatches, and the loaders, which reach over what stands beside them.
    pub fn draw_small(&self, game: &Mine, frame: &mut Frame<'_>) {
        for hatch in &game.base.stations {
            if hatch.machine == Machine::Hatch {
                let mid = hatch.middle();
                frame.sprite(self.hatch, mid, Sprite::default());
                self.lights(game, &hatch.outlet.line, hatch.host.is_some(), mid, frame);
            }
        }
        for station in &game.base.stations {
            if !station.machine.is_loader() {
                continue;
            }
            let mid = station.middle();
            let (way, swing) = (station.way, Self::swing(station));
            let [body, arm] = self.look(station.machine);
            frame.sprite(body, mid, Sprite::default());
            if let Some(item) = station.grips() {
                let (picture, tint) = self.pieces[item.0 as usize];
                frame.sprite(picture, mid + hand(way, swing), tinted(tint));
            }
            Self::arm(arm, mid, way, swing, [1.0; 4], frame);
            self.picks(game, &station.filter(), mid, frame);
        }
    }

    /// The lights of a loader, which say what it takes.
    fn picks(&self, game: &Mine, filter: &Filter, mid: DVec2, frame: &mut Frame<'_>) {
        let picked = filter.picked(&game.items);
        let colors: Vec<_> = picked.map(|item| self.pieces[item.0 as usize].1).collect();
        if !colors.is_empty() {
            let dark = srgb_rgb(0x17, 0x14, 0x1f);
            frame.rect(mid - 1.5 * PIXEL, DVec2::splat(3.0 * PIXEL), dark, 0.0);
            Self::pips(&colors, mid, frame);
        }
    }

    /// How far the arm of a loader has swung, from 0 to 1.
    fn swing(station: &Station) -> f64 {
        let part = f64::from(station.done.min(SWING)) / f64::from(SWING);
        part * part * (3.0 - 2.0 * part)
    }

    fn arm(arm: SpriteId, mid: DVec2, way: Way, swing: f64, tint: [f32; 4], frame: &mut Frame<'_>) {
        let how = Sprite {
            turn: turned(way, swing),
            tint,
            ..Sprite::default()
        };
        frame.sprite(arm, mid + hand(way, swing) * 0.5, how);
    }

    /// What of it is in hand, where it would go.
    pub fn ghost(&self, game: &Mine, frame: &mut Frame<'_>) {
        let way = game.base.way;
        let held = KIT[game.held].1;
        if matches!(held, Held::Duct | Held::Machine(Machine::Hatch)) {
            self.ducts(game, THROUGH, frame);
        }
        let (spot, fits) = match held {
            Held::Machine(machine) => game.site(machine),
            Held::Duct => match game.duct_spot() {
                Some(spot) => spot,
                None => return,
            },
            Held::Platform => match game.platform_spot() {
                Some(spot) => spot,
                None => return,
            },
            _ => match game.belt_spot() {
                Some(spot) => spot,
                None => return,
            },
        };
        let tint = if fits { YES } else { NO };
        if Self::points_at(game, spot, fits) {
            return;
        }
        let mid = spot.center();
        match held {
            Held::Belt(grade) if !game.base.belts.has(spot) => {
                let track = self.track(grade);
                frame.sprite(track.belt[usize::from(way.upright())], mid, tinted(tint));
                // The way it runs shows in the dark as well.
                let arrow = Sprite {
                    lit: 0.0,
                    ..tinted([tint[0], tint[1], tint[2], 1.0])
                };
                frame.sprite(track.arrow[way as usize], mid, arrow);
            }
            Held::Splitter => {
                frame.sprite(self.splitter, mid, tinted(tint));
                if let Some(Copied::Splitter(sides)) = game.base.stamp(held) {
                    let sides = spelled_out(sides, &game.items);
                    self.marks(&sides, |_| true, mid, frame);
                }
            }
            Held::Platform if !game.has_platform(spot) => {
                self.platform(game, spot, tint, frame);
            }
            Held::Duct if !game.base.ducts.has(spot) => {
                let ducts = &game.base.ducts;
                let joins = |way: Way| {
                    let beside = way.after(spot);
                    ducts.has(beside) || opens(game, beside)
                };
                self.duct(spot, Way::ALL.map(joins), tint, frame);
            }
            Held::Machine(Machine::Hatch) => {
                frame.sprite(self.hatch, mid, tinted(tint));
                let line = match game.base.stamp(held) {
                    Some(Copied::Hatch(line)) => &**line,
                    _ => &[],
                };
                self.lights(game, line, game.would_join(spot).is_some(), mid, frame);
            }
            Held::Machine(machine) => {
                let [body, arm] = self.look(machine);
                frame.sprite(body, mid, tinted(tint));
                Self::arm(arm, mid, way, 0.0, tint, frame);
                self.lead(mid, way, frame);
                if let Some(Copied::Loader(filter)) = game.base.stamp(held) {
                    self.picks(game, filter, mid, frame);
                }
            }
            _ => {}
        }
    }

    /// Whether the one in hand is there already, or a loader that it doesn't pass.
    fn points_at(game: &Mine, spot: TilePos, fits: bool) -> bool {
        let held = KIT[game.held].1;
        let same = |station: &Station| match held {
            Held::Duct | Held::Platform => false,
            Held::Machine(machine) => {
                Held::Machine(station.machine).is_like(Held::Machine(machine))
            }
            _ => station.machine.is_loader() && !fits,
        };
        let mut stations = game.base.stations.iter();
        stations.any(|station| same(station) && station.at == spot)
    }

    /// Where a loader takes from and puts things.
    fn lead(&self, mid: DVec2, way: Way, frame: &mut Frame<'_>) {
        for side in [-1.0, 1.0] {
            let shining = Sprite {
                lit: 0.0,
                ..tinted([1.0, 1.0, 1.0, 0.9])
            };
            let at = mid + step(way) * side * (REACH + 0.1);
            frame.sprite(self.tracks[0].arrow[way as usize], at, shining);
        }
    }

    /// What the wrench would take, in red, or what would become better, in blue.
    pub fn draw_marks(game: &Mine, frame: &mut Frame<'_>) {
        let wrench = KIT[game.held].1 == Held::Wrench;
        let [fill, edge] = if wrench { OFF } else { BETTER };
        let tiles = game.marks.iter().flat_map(|&part| game.tiles_of(part));
        let tiles: BTreeSet<TilePos> = tiles.collect();
        let seen = seen(frame);
        for &pos in tiles.iter().filter(|&&pos| seen(pos)) {
            frame.rect(pos.center() - 0.5, DVec2::ONE, fill, 0.0);
            for way in Way::ALL {
                if tiles.contains(&way.after(pos)) {
                    continue;
                }
                let size = if way.upright() {
                    DVec2::new(1.0, PIXEL)
                } else {
                    DVec2::new(PIXEL, 1.0)
                };
                let mid = pos.center() + step(way) * (0.5 - PIXEL / 2.0);
                frame.rect(mid - size / 2.0, size, edge, 0.0);
            }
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
