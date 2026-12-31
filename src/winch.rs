//! The winch's window: its shaft with the car in it, the stops it can be sent
//! to, and what it takes to go deeper.

use oxel_2d::{Canvas, SpriteId};
use oxel_core::libm;
use oxel_inventory::ItemId;
use oxel_tiles::Kind;

use overburden::base::{Order, Station};
use overburden::game::{Act, Mine};
use overburden::items::Length;
use overburden::lift::{Lift, Stop, Trip};
use overburden::world::SURFACE;

use crate::hud::ease;
use crate::options::short;
use crate::panel::{CREAM, GOLD, Panel, WHITE, ink, over};
use crate::stock::{Goods, label};
use crate::widgets::DIM;
use crate::windows::{FOOT, Half, Offer, Sight, Touch, Windows, put, take};

/// How far down the window's parts begin.
const TOP: i32 = 35;
/// How far the parts are from its sides, and from each other.
const EDGE: i32 = 9;
/// How wide the picture of the shaft is, and how much of it is sky.
const PICTURE: i32 = 28;
const SKY: i32 = 23;
/// How wide the shaft is in it.
const SHAFT: i32 = 10;
/// How wide the lines from the picture to the stops are.
const LEADERS: i32 = 12;
/// How wide a stop is, how tall, and the least gap below it.
const STOP: [i32; 2] = [120, 17];
const CLOSE: i32 = 3;
/// The room for the line about a shaft that ends too early.
const NOTE: i32 = 16;
/// How far down the card with the materials begins, and its first row.
const CARD: i32 = 16;
const FIRST: i32 = 20;
/// The most room a material gets, and how tall it is.
const EACH: i32 = 36;
const TALL: i32 = 22;
/// Ticks the bars take to fill when a length is done.
const FILL: u32 = 26;
/// Ticks the winch then takes to get longer.
const GROW: f32 = 58.0;
/// Ticks until what it takes for the length after that shows.
const NEXT: u32 = 100;
/// Ticks that a length is news.
const NEWS: u32 = 170;
/// Ticks a bar shines after getting more.
const GLOW: f32 = 34.0;
/// A bar that is full.
const DONE: u32 = 0x9dff8a;

/// What was put in of something, as its bar shows it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Fill {
    item: ItemId,
    need: u64,
    /// How many show, which runs after how many there are.
    shown: f32,
    /// Ticks since there were more.
    since: u32,
    have: u64,
}

impl Fill {
    fn new(item: ItemId, need: u64, have: u64) -> Self {
        Self {
            item,
            need,
            shown: have as f32,
            since: u32::MAX,
            have,
        }
    }

    /// Follows the count for a tick.
    fn follow(&mut self, have: u64) {
        self.since = self.since.saturating_add(1);
        if have > self.have {
            self.since = 0;
        }
        self.have = have;
        let gap = have as f32 - self.shown;
        // Fast at first, and never slower than a full bar in two seconds.
        let step = (gap.abs() * 0.16).max(self.need as f32 / 120.0);
        self.shown = if gap.abs() <= step {
            have as f32
        } else {
            self.shown + step * gap.signum()
        };
    }

    /// How much of the bar is full, from 0 to 1.
    fn share(&self) -> f32 {
        (self.shown / self.need.max(1) as f32).clamp(0.0, 1.0)
    }

    /// How brightly it still shines, from 0 to 1.
    fn glow(&self) -> f32 {
        (1.0 - self.since as f32 / GLOW).clamp(0.0, 1.0)
    }
}

/// How far a winch goes, as the window shows it: now, with its next length, and
/// how much of the ground the picture has room for. In tiles below its foot.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Reach {
    now: f32,
    next: Option<f32>,
    view: f32,
}

impl Reach {
    fn of(lengths: &[Length], length: usize) -> Self {
        let reach = |index: usize| lengths.get(index).map(|length| length.reach as f32);
        let now = reach(length).unwrap_or(0.0);
        let next = reach(length + 1);
        // A little more than the winch could reach.
        let view = next.unwrap_or(now) * 1.07 + 2.0;
        Self { now, next, view }
    }

    /// Between this and `to`.
    fn towards(self, to: Self, part: f32) -> Self {
        let mix = |a: f32, b: f32| a + (b - a) * part;
        Self {
            now: mix(self.now, to.now),
            next: to.next.map(|next| mix(self.next.unwrap_or(next), next)),
            view: mix(self.view, to.view),
        }
    }
}

/// The window, and what moves in it.
#[derive(Default)]
pub struct Winch {
    fills: Vec<Fill>,
    length: usize,
    /// The length before, and ticks since it got longer.
    grown: Option<(usize, u32)>,
    age: u32,
}

impl Winch {
    fn load(&mut self, game: &Mine, station: &Station) {
        let takes = game.next_length(station).map(|next| &next.takes);
        let fill = |&(item, need): &(ItemId, u64)| Fill::new(item, need, station.store.count(item));
        self.fills = takes.into_iter().flatten().map(fill).collect();
    }

    /// Shows a winch that was opened just now, with nothing on the move.
    pub fn open(&mut self, game: &Mine, station: &Station) {
        self.length = station.lift.map_or(0, |lift| lift.length);
        self.grown = None;
        self.age = 0;
        self.load(game, station);
    }

    /// Follows the winch, once after every tick.
    pub fn tick(&mut self, game: &Mine, station: &Station) {
        self.age = self.age.saturating_add(1);
        let length = station.lift.map_or(0, |lift| lift.length);
        if length != self.length {
            self.grown = Some((self.length, 0));
            self.length = length;
        } else if let Some((_, ticks)) = &mut self.grown {
            *ticks += 1;
            if *ticks == FILL {
                self.load(game, station);
            }
            self.grown = self.grown.filter(|&(_, ticks)| ticks < NEWS);
        }
        // What it took is gone from the store, but its bars fill up first.
        let filling = self.fills_up();
        for fill in &mut self.fills {
            let have = station.store.count(fill.item);
            fill.follow(if filling { fill.need } else { have });
        }
    }

    /// Whether the bars of the length before are still filling up.
    fn fills_up(&self) -> bool {
        self.grown.is_some_and(|(_, ticks)| ticks < FILL)
    }

    /// How far it reaches, on its way from one length to the next.
    fn reach(&self, game: &Mine) -> Reach {
        let to = Reach::of(&game.lengths, self.length);
        self.grown.map_or(to, |(before, ticks)| {
            let part = ease(ticks.saturating_sub(FILL) as f32 / GROW);
            Reach::of(&game.lengths, before).towards(to, part)
        })
    }

    /// From 0 to 1 and back, over and over.
    fn beat(&self) -> f32 {
        libm::sinf(self.age as f32 * 0.09) * 0.5 + 0.5
    }

    pub fn draw(
        &self,
        panel: &mut Panel<'_>,
        sight: Sight<'_>,
        touch: &mut Touch,
        icon: SpriteId,
        rect: [i32; 4],
    ) {
        let [x, y, w, h] = rect;
        let Sight {
            goods,
            game,
            station,
            desk,
        } = sight;
        let Some(lift) = station.lift else {
            return;
        };
        let blocked = game.blocked(station);
        let top = y + TOP;
        let tall = h - TOP - FOOT - 2 - if blocked { NOTE } else { 0 };
        let reach = self.reach(game);
        let picture = [x + EDGE + 1, top, PICTURE, tall];
        let stops = game.stops(station);
        self.stops(panel, sight, touch, (&stops, lift), picture, reach);
        self.shaft(panel, sight, lift, picture, reach);

        let left = picture[0] + PICTURE + LEADERS + STOP[0] + EDGE;
        let side = [left, top, x + w - EDGE - 1 - left, tall];
        self.header(panel, sight, [left, top], reach);
        self.card(panel, sight, touch, icon, side);

        if blocked {
            let text = ends(game, station);
            panel.text_mid(x + w / 2, y + h - FOOT - 11, &text, GOLD);
        }
        let last = game.next_length(station).is_none();
        if !last {
            let order = (!game.filling(desk.station).is_empty()).then_some(Order::PutAll);
            let text = ("Put it in", goods.key(Act::Use), Vec::new());
            Windows::button(panel, touch, rect, Half::Left, text, order);
        }
        let (text, order) = trip(game, desk.station);
        let key = goods.key(Act::Other);
        let half = if last { Half::Whole } else { Half::Right };
        Windows::button(panel, touch, rect, half, (text, key, Vec::new()), order);
    }

    /// The ground with the shaft in it, and the car where it is.
    fn shaft(
        &self,
        panel: &mut Panel<'_>,
        sight: Sight<'_>,
        lift: Lift,
        [x, y, w, h]: [i32; 4],
        reach: Reach,
    ) {
        let Sight {
            goods,
            game,
            station,
            desk,
        } = sight;
        let ground = y + SKY;
        let end = y + h;
        let place = |to: f32| down(to, reach.view, ground, end);
        panel.well(x, y, w, h, 0x0d0a12);
        let foot = station.foot().y as f32 - SURFACE as f32;
        let out = outside(game, station);
        // The ground, layer by layer.
        for (i, layer) in game.strata.iter().enumerate() {
            let first = |from: i32| place(from as f32 - foot).clamp(ground, end);
            let from = if i == 0 { ground } else { first(layer.from) };
            let to = game.strata.get(i + 1).map_or(end, |next| first(next.from));
            if to <= from {
                continue;
            }
            panel.ground([x, from, w, to - from], goods.grounds[i], from, 0.72);
            if to < end {
                panel.veil(x, to - 1, w, 1, 0, 0.6);
            }
        }
        let layer = layer_at(game, foot);
        if out {
            let sky = [0x4a8cde, 0x6ea6e4, 0x92c1ea, 0xb4d9f1];
            for (i, color) in (0..).zip(sky) {
                let (from, to) = (SKY * i / 4, SKY * (i + 1) / 4);
                panel.rect(x, y + from, w, to - from, color);
            }
            panel.turf(x, ground, w);
        } else {
            // The room that it stands in.
            panel.ground([x, y, w, SKY], goods.grounds[layer], y, 0.72);
            panel.rect(x + 3, y + 3, w - 6, SKY - 3, 0x17131d);
        }
        let left = x + (w - SHAFT) / 2;
        let bottom = place(game.bottom(station) as f32);
        let bottom = bottom.min(place(reach.now));
        panel.rect(left, ground, SHAFT, bottom - ground, 0x100c16);
        panel.veil(left, ground, 1, bottom - ground, 0, 0.5);
        for rail in [left + 1, left + SHAFT - 2] {
            panel.rect(rail, ground, 1, bottom - ground, 0x4a4552);
        }
        // Where it could go on.
        let dashes = |panel: &mut Panel<'_>, from: i32, to: i32, color: u32, light: f32| {
            for at in (from + 1..to).step_by(4) {
                for side in [left, left + SHAFT - 1] {
                    panel.veil(side, at, 1, 2.min(to - at), color, light);
                }
            }
        };
        let goes = place(reach.now);
        dashes(panel, bottom, goes, GOLD, 0.8);
        if let Some(next) = reach.next {
            let next = place(next);
            dashes(panel, goes, next, WHITE, 0.42);
            panel.veil(x, next, w, 1, WHITE, 0.5);
            panel.veil(x, next + 1, w, 1, 0, 0.4);
        }
        panel.inset(x, y, w, h);
        // How far it goes, which shines while it is new.
        let news = self.news();
        if news > 0.0 {
            for i in 0..7 {
                let faint = news * 0.5 * (1.0 - i as f32 / 7.0);
                panel.veil(x, goes - i, w, 1, 0xfff3b0, faint);
            }
        }
        panel.rect(x, goes - 1, w, 3, 0x2a1a10);
        panel.rect(x, goes, w, 1, GOLD);
        for side in [x, x + w - 3] {
            panel.rect(side, goes - 1, 3, 3, GOLD);
            panel.rect(side, goes - 1, 3, 1, 0xfff3b0);
        }
        Self::frame(panel, [x, ground], w);
        let car = place(lift.y as f32);
        let top = car - 8;
        panel.rect(x + w / 2, ground - 13, 1, top - ground + 13, 0xb9b2c2);
        self.car(
            panel,
            [left, top],
            game.base.riding == Some(desk.station),
            lift,
        );
    }

    /// What the car hangs from.
    fn frame(panel: &mut Panel<'_>, [x, ground]: [i32; 2], w: i32) {
        const DARK: u32 = 0x1a1720;
        let (left, right) = (x + 6, x + w - 8);
        for leg in [left, right] {
            panel.rect(leg - 1, ground - 17, 4, 17, DARK);
            panel.rect(leg, ground - 16, 2, 16, 0x8d99ab);
            panel.rect(leg + 1, ground - 16, 1, 16, 0x4f586b);
        }
        panel.rect(left - 2, ground - 20, right - left + 6, 5, DARK);
        panel.rect(left - 1, ground - 19, right - left + 4, 3, 0xec8f37);
        panel.rect(left - 1, ground - 19, right - left + 4, 1, 0xffc46e);
        let middle = x + w / 2;
        panel.round([middle - 3, ground - 21, 7, 8], 2, ink(DARK));
        panel.round([middle - 2, ground - 20, 5, 6], 1, ink(0xc3ccd8));
        panel.rect(middle, ground - 18, 1, 2, DARK);
    }

    /// The car, with whoever is in it.
    fn car(&self, panel: &mut Panel<'_>, [x, y]: [i32; 2], rider: bool, lift: Lift) {
        panel.rect(x, y, SHAFT, 8, 0x1a1720);
        panel.rect(x + 1, y, SHAFT - 2, 1, 0xffc46e);
        panel.rect(x + 1, y + 1, SHAFT - 2, 6, 0xec8f37);
        panel.rect(x + 1, y + 7, SHAFT - 2, 1, 0x7a3a12);
        let inside = if rider { 0x0d2a36 } else { 0x2b2023 };
        panel.rect(x + 2, y + 2, SHAFT - 4, 4, inside);
        if rider {
            for eye in [x + 3, x + 6] {
                panel.rect(eye, y + 3, 1, 2, 0x6cecff);
            }
        }
        if lift.vel != 0.0 {
            // It trails some light.
            let up = if lift.vel > 0.0 { -1 } else { 1 };
            let edge = if up < 0 { y - 1 } else { y + 8 };
            for i in 0..4 {
                let faint = 0.5 - i as f32 * 0.12;
                panel.veil(x + 2, edge + i * up, SHAFT - 4, 1, 0xffc46e, faint);
            }
        }
    }

    /// Where the car can stop, each on the ground it is in.
    fn stops(
        &self,
        panel: &mut Panel<'_>,
        sight: Sight<'_>,
        touch: &mut Touch,
        (stops, lift): (&[Stop], Lift),
        [px, y, pw, h]: [i32; 4],
        reach: Reach,
    ) {
        let Sight { goods, game, .. } = sight;
        let (station, desk) = (sight.station, sight.desk);
        let [w, tall] = STOP;
        let x = px + pw + LEADERS;
        let ground = y + SKY;
        let foot = station.foot().y as f32 - SURFACE as f32;
        let riding = game.base.riding == Some(desk.station);
        let marks: Vec<i32> = stops
            .iter()
            .map(|stop| down(stop.to as f32, reach.view, ground, y + h))
            .collect();
        let tops = spread(&marks, [y, y + h], tall, CLOSE);
        let bends = stops.len() as i32;
        for (i, ((stop, &mark), &top)) in (0..).zip(stops.iter().zip(&marks).zip(&tops)) {
            let here = lift.to.is_none() && (lift.y - f64::from(stop.to)).abs() < 0.5;
            let bound = lift.to == Some(f64::from(stop.to));
            let rect = [x, top, w, tall];
            let near = touch.take_up(rect, go(game, station, *stop, (here, riding)));
            let layer = stop.layer.unwrap_or_else(|| {
                let deep = foot + stop.to as f32;
                layer_at(game, deep)
            });
            let bright = if stop.open { 0.62 } else { 0.24 };
            panel.well(x, top, w, tall, 0x100d16);
            panel.ground(rect, goods.grounds[layer], top, bright);
            let sky = i == 0 && outside(game, station);
            if sky {
                panel.turf(x, top, w);
            }
            if near {
                panel.veil(x, top, w, tall, WHITE, 0.16);
            }
            panel.inset(x, top, w, tall);
            if here || bound {
                let light = if here { 1.0 } else { self.beat() };
                panel.veil(x, top, w, tall, WHITE, 0.2 * light);
                panel.veil(x, top, 2, tall, GOLD, 0.3 + 0.7 * light);
            }
            // The line to its place in the picture.
            let middle = top + tall / 2;
            let across = if middle >= mark { bends - 1 - i } else { i };
            let bend = px + pw + 3 + (2 * across).min(LEADERS - 6);
            let color = match (here, stop.open) {
                (true, _) => GOLD,
                (false, true) => 0x8d8496,
                (false, false) => 0x4a4552,
            };
            let from = px + pw + 1;
            panel.rect(from, mark, bend - from, 1, color);
            let (above, below) = (mark.min(middle), mark.max(middle));
            panel.rect(bend, above, 1, below - above + 1, color);
            panel.rect(bend, middle, x - 1 - bend, 1, color);

            let (name, number) = match (stop.open, here || near) {
                (true, true) => (WHITE, GOLD),
                (true, false) => (CREAM, GOLD),
                (false, _) => (0x7d7486, 0x7d7486),
            };
            let line = top + (tall - 8) / 2;
            let text = stop_name(game, station, stop);
            panel.text(x + 7, line, &text, name);
            let deep = if sky { 0 } else { stop.depth };
            panel.text_to(x + w - 6, line, &format!("{deep} m"), number);
        }
    }

    /// How brightly a new length still shines, from 0 to 1.
    fn news(&self) -> f32 {
        self.grown.map_or(0.0, |(_, ticks)| {
            let late = ticks.saturating_sub(NEXT) as f32;
            if ticks < FILL {
                0.0
            } else {
                1.0 - ease(late / (NEWS - NEXT) as f32)
            }
        })
    }

    /// How far it goes.
    fn header(&self, panel: &mut Panel<'_>, sight: Sight<'_>, [x, y]: [i32; 2], reach: Reach) {
        let Sight { game, station, .. } = sight;
        let depth = game.depth_below(station, reach.now.round() as u32);
        let text = "Goes down to";
        let at = x + panel.canvas().width(text) + 5;
        panel.text(x, y, text, CREAM);
        let number = format!("{depth} m");
        panel.text(at, y, &number, GOLD);
        let news = self.news();
        if news > 0.0 {
            panel.faint_text(at, y, &number, WHITE, news * self.beat());
        }
    }

    /// What the next length takes.
    fn card(
        &self,
        panel: &mut Panel<'_>,
        sight: Sight<'_>,
        touch: &mut Touch,
        icon: SpriteId,
        [x, y, w, h]: [i32; 4],
    ) {
        let game = sight.game;
        let (y, h) = (y + CARD, h - CARD);
        panel.well(x, y, w, h, 0x191520);
        panel.inset(x, y, w, h);
        // One light for every length there is.
        let all = game.lengths.len();
        let shown = if self.fills_up() {
            self.length.saturating_sub(1)
        } else {
            self.length
        };
        for i in 0..all {
            let at = x + w - 6 - (all - i) as i32 * 6;
            let color = if i <= shown { GOLD } else { 0x3d3948 };
            panel.rect(at, y + 6, 5, 7, 0x0d0a12);
            panel.rect(at + 1, y + 7, 3, 5, color);
        }
        let since = self.grown.map(|(_, ticks)| ticks);
        if let Some(ticks) = since.filter(|&ticks| (FILL..NEXT).contains(&ticks)) {
            self.longer(panel, game, [x, y, w, h], ticks);
        } else if self.length + 1 >= all && !self.fills_up() {
            self.whole(panel, icon, [x, y, w, h]);
        } else {
            self.materials(panel, sight, touch, [x, y, w, h]);
        }
    }

    /// The moment when it gets longer.
    fn longer(&self, panel: &mut Panel<'_>, game: &Mine, [x, y, w, h]: [i32; 4], ticks: u32) {
        let age = (ticks - FILL) as f32;
        let (Some((before, _)), Some(now)) = (self.grown, game.lengths.get(self.length)) else {
            return;
        };
        let Some(before) = game.lengths.get(before) else {
            return;
        };
        shine(panel, [x, y, w, h], age / 22.0);
        // The words pop up and settle.
        let pop = 1.0 - ease(age / 14.0);
        let (middle, line) = (x + w / 2, y + h / 2 - 5 + (pop * 10.0).round() as i32);
        let text = format!("{} m deeper", now.reach - before.reach);
        panel.text_mid(middle, line - 6, &text, GOLD);
        let more = "and a little faster";
        if now.speed > before.speed && age > 12.0 {
            panel.text_mid(middle, line + 10, more, CREAM);
        }
        let half = panel.canvas().width(more) / 2;
        glints(panel, [middle, line + 2], half + 9, age / 14.0);
    }

    /// What there is to say once every length is in.
    fn whole(&self, panel: &mut Panel<'_>, icon: SpriteId, [x, y, w, h]: [i32; 4]) {
        let (middle, top) = (x + w / 2, y + (h - 60) / 2 + 3);
        let side = 24;
        let left = middle - side / 2;
        panel.round([left - 3, top - 3, side + 6, side + 6], 4, over(GOLD, 0.3));
        panel.round([left - 2, top - 2, side + 4, side + 4], 3, ink(0x1b100d));
        panel.round([left - 1, top - 1, side + 2, side + 2], 2, ink(GOLD));
        panel.rect(left, top, side, side, 0x3a3040);
        panel.inset(left, top, side, side);
        panel.sprite(icon, left + 4, top + 4);
        glints(panel, [middle, top + 12], 34, self.age as f32 / 40.0);
        panel.text_mid(middle, top + 34, "It goes all", GOLD);
        panel.text_mid(middle, top + 48, "the way down", GOLD);
    }

    fn materials(
        &self,
        panel: &mut Panel<'_>,
        sight: Sight<'_>,
        touch: &mut Touch,
        [x, y, w, h]: [i32; 4],
    ) {
        let Sight {
            goods,
            game,
            station,
            ..
        } = sight;
        // Those of the length before are there until their bars are full.
        let ahead = if self.fills_up() { 0 } else { 1 };
        let Some(next) = game.lengths.get(self.length + ahead) else {
            return;
        };
        let deep = game.depth_below(station, next.reach);
        panel.text(x + 7, y + 6, &format!("Next: {deep} m"), CREAM);
        let room = h - FIRST;
        let count = self.fills.len().max(1) as i32;
        let each = (room / count).min(EACH);
        let first = y + FIRST + (room - each * count) / 2 + (each - TALL) / 2 - 1;
        let sizes = self.fills.iter().map(|fill| {
            let name = panel.canvas().width(label(game, fill.item));
            (name, number(panel.canvas(), goods, fill.need))
        });
        let (names, numbers): (Vec<i32>, Vec<i32>) = sizes.unzip();
        // Where a name takes the room of its number, all numbers go beside the
        // bars, which are as wide as the widest leaves them.
        let mut both = names.iter().zip(&numbers);
        let tight = both.any(|(name, number)| TALL + 5 + name + 4 + number > w - 12);
        let beside = numbers.iter().max().copied().filter(|_| tight);
        for (i, fill) in (0..).zip(&self.fills) {
            let top = first + i * each;
            let rect = [x, top - 2, w, TALL + 4];
            if !self.fills_up() {
                let offer = give_or_take(game, goods, station, fill.item);
                if touch.take_up(rect, offer) {
                    panel.veil(rect[0], rect[1], rect[2], rect[3], WHITE, 0.07);
                }
            }
            self.material(panel, sight, fill, [x + 6, top, w - 12], beside);
        }
    }

    /// One material: how much of it there is, how much of that is in, and what
    /// the hold and storage could add.
    fn material(
        &self,
        panel: &mut Panel<'_>,
        sight: Sight<'_>,
        fill: &Fill,
        [x, y, w]: [i32; 3],
        beside: Option<i32>,
    ) {
        let Sight { goods, game, .. } = sight;
        let more = game.supply(fill.item);
        let adds = more.min(fill.need.saturating_sub(fill.have));
        panel.well(x, y, TALL, TALL, 0x15111c);
        if let Some(item) = game.items.get(fill.item) {
            let ground = goods.ground(&item.kind);
            panel.ground([x, y, TALL, TALL], ground, x, 0.62);
        }
        panel.inset(x, y, TALL, TALL);
        panel.sprite(goods.icon(fill.item), x + 3, y + 3);
        let left = x + TALL + 5;
        let line = y + 1;
        panel.text(left, line, label(game, fill.item), CREAM);
        let need = format!("/{}", goods.number(fill.need));
        // While the bars of the last length fill up, all of it is there.
        let shown = if self.fills_up() {
            fill.need
        } else {
            fill.have + more
        };
        let (have, after) = if shown >= fill.need {
            (DONE, DONE)
        } else {
            (CREAM, DIM)
        };
        let line = if beside.is_some() { y + 14 } else { line };
        panel.text_to(x + w, line, &need, after);
        let at = x + w - panel.canvas().width(&need);
        panel.text_to(at, line, &short(shown), have);
        let end = x + w - beside.map_or(0, |number| number + 6);
        let bar = [left, y + 15, end - left, 7];
        let color = goods.color(fill.item);
        let glow = fill.glow();
        self.fill_bar(panel, bar, fill, (color, adds, glow));
    }

    fn fill_bar(
        &self,
        panel: &mut Panel<'_>,
        [x, y, w, h]: [i32; 4],
        fill: &Fill,
        (color, adds, glow): (u32, u64, f32),
    ) {
        panel.well(x, y, w, h, 0x0d0a12);
        let wide = |share: f32| (w as f32 * share.clamp(0.0, 1.0)).round() as i32;
        let have = wide(fill.share());
        let could = wide((fill.shown + adds as f32) / fill.need as f32);
        if could > have {
            let light = 0.22 + 0.3 * self.beat();
            panel.veil(x + have, y, could - have, h, color, light);
            panel.veil(x + could - 1, y, 1, h, color, light + 0.4);
        }
        panel.rect(x, y, have, h, color);
        panel.veil(x, y, have, 2, WHITE, 0.32);
        panel.veil(x, y + h - 2, have, 2, 0, 0.24);
        if glow > 0.0 {
            panel.veil(x, y, have, h, WHITE, glow * 0.5);
            panel.veil(x + have - 2, y, 2, h, WHITE, glow);
        }
        // A cell for each, if they are wide enough to tell apart.
        if fill.need > 1 && w / fill.need as i32 >= 4 {
            for i in 1..fill.need as i32 {
                panel.rect(x + w * i / fill.need as i32, y, 1, h, 0x0d0a12);
            }
        }
        panel.veil(x, y, w, 1, 0, 0.3);
    }
}

/// How wide the most is that a material's number gets.
fn number(canvas: &Canvas<'_>, goods: &Goods, need: u64) -> i32 {
    let need = goods.number(need);
    canvas.width(&format!("9,999/{need}"))
}

/// A band of light that goes over something as `part` goes from 0 to 1.
fn shine(panel: &mut Panel<'_>, [x, y, w, h]: [i32; 4], part: f32) {
    const WIDE: i32 = 26;
    if !(0.0..1.0).contains(&part) {
        return;
    }
    let lean = h / 2;
    let at = x - WIDE - lean + (part * (w + WIDE + lean) as f32) as i32;
    for down in (0..h).step_by(2) {
        let left = at + (h - down) / 2;
        for (inset, light) in [(0, 0.16), (5, 0.2), (9, 0.34)] {
            let from = (left + inset).max(x);
            let to = (left + WIDE - inset).min(x + w);
            panel.veil(from, y + down, to - from, 2.min(h - down), WHITE, light);
        }
    }
}

/// Small stars around a place, up to `far` to its sides. They come and go as
/// `age` goes on.
fn glints(panel: &mut Panel<'_>, [x, y]: [i32; 2], far: i32, age: f32) {
    const PLACES: [(f32, i32, f32); 6] = [
        (-1.0, -7, 0.0),
        (0.9, 9, 0.5),
        (-0.6, 14, 1.1),
        (1.0, -10, 1.6),
        (-0.9, 5, 2.3),
        (0.5, -16, 2.9),
    ];
    for (across, down, late) in PLACES {
        let part = (age - late) % 3.4;
        if !(0.0..1.0).contains(&part) {
            continue;
        }
        let long = (libm::sinf(std::f32::consts::PI * part) * 3.0).round() as i32;
        let (x, y) = (x + (across * far as f32) as i32, y + down);
        panel.rect(x - long, y, 2 * long + 1, 1, 0xfff3b0);
        panel.rect(x, y - long, 1, 2 * long + 1, 0xfff3b0);
        panel.rect(x, y, 1, 1, WHITE);
    }
}

/// How far down the picture something is that is `to` tiles below the foot,
/// between the ground and the end of the picture, which has room for `view`.
fn down(to: f32, view: f32, ground: i32, end: i32) -> i32 {
    let share = to / view.max(1.0);
    let at = ground + (share * (end - ground) as f32).round() as i32;
    at.min(end - 1)
}

/// Where rows go so that each is as near to its mark as it can be: `tall` each,
/// `gap` apart, in order and between two edges.
fn spread(marks: &[i32], [from, to]: [i32; 2], tall: i32, gap: i32) -> Vec<i32> {
    let step = tall + gap;
    let mut least = from;
    let mut tops: Vec<i32> = marks
        .iter()
        .map(|mark| {
            let top = (mark - tall / 2).max(least);
            least = top + step;
            top
        })
        .collect();
    let mut most = to - tall;
    for top in tops.iter_mut().rev() {
        *top = (*top).min(most);
        most = *top - step;
    }
    tops
}

/// Whether a winch stands under the sky.
fn outside(game: &Mine, station: &Station) -> bool {
    let [w, _] = station.machine.size();
    let sky = |x| {
        let cell = game.grid.get(station.at.offset(x, 0));
        cell.is_some_and(|cell| cell.back == Kind::AIR)
    };
    (0..w).any(sky)
}

/// The layer that is so many tiles below the grass.
fn layer_at(game: &Mine, depth: f32) -> usize {
    let mut layers = game.strata.iter();
    let at = layers.rposition(|layer| depth >= layer.from as f32);
    at.unwrap_or(0)
}

/// What a stop is called.
fn stop_name(game: &Mine, station: &Station, stop: &Stop) -> String {
    let Some(layer) = stop.layer else {
        let name = match stop.to {
            0 if outside(game, station) => "Surface",
            0 => "Top",
            _ => "Bottom",
        };
        return name.to_owned();
    };
    let rock = |item: &overburden::items::Item| item.rock && item.layer == Some(layer);
    let mut items = game.items.iter();
    let item = items.find(|(_, item)| rock(&item.kind));
    item.map_or_else(String::new, |(_, item)| item.kind.label.clone())
}

/// What a click on a stop does, if the car is `here` or the robot `riding`.
fn go(game: &Mine, station: &Station, stop: Stop, (here, riding): (bool, bool)) -> Offer {
    let reach = |length: Option<&Length>| length.map_or(0, |length| length.reach);
    if stop.open {
        return if here {
            Err("The car is here".to_owned())
        } else if riding {
            Ok((Order::Go(stop.to), "Go there".to_owned()))
        } else {
            Ok((Order::Go(stop.to), "Send the car there".to_owned()))
        };
    }
    Err(if stop.to <= reach(game.length(station)) {
        "Dig the shaft deeper".to_owned()
    } else {
        "Needs a longer winch".to_owned()
    })
}

/// What a click on a material does: put it in, or take it back if there is
/// nothing to add.
fn give_or_take(game: &Mine, goods: &Goods, station: &Station, item: ItemId) -> Offer {
    let index = game.base.desk.map_or(0, |desk| desk.station);
    match put(game, goods, index, item) {
        Ok(offer) => Ok(offer),
        _ if station.store.count(item) > 0 => take(game, goods, station, item),
        _ => Err("You have none".to_owned()),
    }
}

/// What the other button says and does.
fn trip(game: &Mine, index: usize) -> (&'static str, Option<Order>) {
    let lift = game.base.stations.get(index).and_then(|s| s.lift);
    let to = lift.and_then(|lift| lift.to);
    let trip = game
        .trip(index)
        .filter(|trip| to != Some(f64::from(trip.to())));
    let text = match trip {
        Some(Trip::Here(_)) => "Call the car",
        Some(Trip::Up) => "Go up",
        Some(Trip::Down(_)) => "Go down",
        None if to.is_some() => "On its way",
        None if game.base.riding == Some(index) => "Dig a shaft",
        None => "The car is here",
    };
    (text, trip.map(|trip| Order::Go(trip.to())))
}

/// What to say about a shaft that ends before the winch does.
fn ends(game: &Mine, station: &Station) -> String {
    let bottom = game.bottom(station);
    if bottom == 0 {
        return "There is no shaft yet. Dig one under the winch.".to_owned();
    }
    let deep = game.depth_below(station, bottom);
    format!("The shaft ends at {deep} m. Dig on to go deeper.")
}

#[cfg(test)]
mod tests {
    use oxel_inventory::container::Stack;

    use super::*;
    use overburden::base::{Desk, Page};
    use overburden::world;
    use oxel_2d::Art;
    use oxel_core::SimRunner;
    use oxel_tiles::TilePos;

    /// A game with a winch over a shaft that is `deep` tiles deep, and the
    /// robot beside it with that window open.
    fn game(deep: i32) -> Mine {
        let mut game = SimRunner::<Mine>::new(7).unwrap().game;
        game.base.landing = 0;
        game.hold = oxel_inventory::container::Container::loose(Some(5000));
        game.base.stations.truncate(1);
        let at = game.base.stations[0].at.offset(12, 2);
        for x in 0..4 {
            for y in 0..5 {
                game.grid.set_front(at.offset(x, y), Kind::AIR);
            }
        }
        dig(&mut game, at, deep);
        game.base.stations.push(Station::winch(at, &game.lengths));
        game.base.desk = Some(Desk {
            station: 1,
            page: Page::Sell,
            plan: 0,
        });
        game
    }

    fn dig(game: &mut Mine, at: TilePos, deep: i32) {
        let stone = game.tiles.find("stone").unwrap();
        for y in 0..430 {
            let kind = if y < deep { Kind::AIR } else { stone };
            for x in 1..3 {
                game.grid.set_front(at.offset(x, 5 + y), kind);
            }
        }
    }

    fn goods(game: &Mine) -> Goods {
        let sheet = include_str!("../assets/sheet.ron");
        let art = Art::from_ron(sheet, &world::tiles().unwrap()).unwrap();
        Goods::new(&art, game).unwrap()
    }

    /// Makes the winch as long as it gets with this index.
    fn stretch(game: &mut Mine, length: usize) {
        let at = game.base.stations[1].at;
        let mut station = Station::winch(at, &game.lengths[length..]);
        station.lift.as_mut().unwrap().length = length;
        game.base.stations[1] = station;
    }

    #[test]
    fn stops_stay_in_order_and_in_the_window() {
        for (marks, edges, want) in [
            (vec![50, 100], [0, 200], vec![42, 92]),
            (vec![50, 52, 54], [0, 200], vec![42, 62, 82]),
            (vec![0, 100, 199, 199], [0, 200], vec![0, 92, 163, 183]),
        ] {
            assert_eq!(spread(&marks, edges, 17, 3), want);
        }
        // The least room there is, with every length and shaft.
        let tall = 200 - TOP - FOOT - 2 - NOTE;
        let mut game = game(0);
        for deep in [0, 20, 60, 200, 420] {
            let at = game.base.stations[1].at;
            dig(&mut game, at, deep);
            for length in 0..game.lengths.len() {
                stretch(&mut game, length);
                let stops = game.stops(&game.base.stations[1]);
                let view = Reach::of(&game.lengths, length).view;
                let marks = stops.iter();
                let marks: Vec<i32> = marks
                    .map(|stop| down(stop.to as f32, view, SKY, tall))
                    .collect();
                let tops = spread(&marks, [0, tall], STOP[1], CLOSE);
                let at = format!("{deep} {length} {tops:?}");
                assert!(tops[0] >= 0, "{at}");
                assert!(tops.is_sorted_by(|a, b| b - a >= STOP[1] + CLOSE), "{at}");
                assert!(tops.iter().all(|top| top + STOP[1] <= tall), "{at}");
            }
        }
    }

    #[test]
    fn a_bar_runs_after_what_is_in() {
        let mut fill = Fill::new(ItemId(0), 40, 10);
        assert_eq!((fill.share(), fill.glow()), (0.25, 0.0), "at rest at first");
        let mut last = fill.shown;
        for _ in 0..60 {
            fill.follow(40);
            assert!((last..=40.0).contains(&fill.shown));
            last = fill.shown;
        }
        assert_eq!(fill.share(), 1.0);
        fill.follow(4);
        assert!((4.0..40.0).contains(&fill.shown), "and back");
        fill.follow(5);
        assert_eq!(fill.glow(), 1.0);
    }

    #[test]
    fn a_new_length_fills_its_bars_before_it_shows() {
        let mut game = game(60);
        let mut window = Winch::default();
        window.open(&game, &game.base.stations[1]);
        let takes = |game: &Mine, length: usize| game.lengths[length].takes.clone();
        let shows = |window: &Winch| -> Vec<(ItemId, u64)> {
            let fills = window.fills.iter();
            fills.map(|fill| (fill.item, fill.need)).collect()
        };
        assert_eq!(shows(&window), takes(&game, 1));
        let before = window.reach(&game);
        stretch(&mut game, 1);
        for _ in 0..FILL {
            window.tick(&game, &game.base.stations[1]);
            assert_eq!(shows(&window), takes(&game, 1), "what it took");
            assert_eq!(window.reach(&game), before);
        }
        assert!(window.fills.iter().all(|fill| fill.share() == 1.0));
        window.tick(&game, &game.base.stations[1]);
        assert_eq!(shows(&window), takes(&game, 2));
        let mut last = before.now;
        for _ in 0..NEWS {
            window.tick(&game, &game.base.stations[1]);
            let now = window.reach(&game).now;
            assert!(now >= last, "it only goes down");
            last = now;
        }
        assert_eq!(window.reach(&game), Reach::of(&game.lengths, 1));
        assert_eq!((window.grown, window.news()), (None, 0.0));
    }

    #[test]
    fn stops_say_where_they_are_and_what_they_lack() {
        let mut game = game(30);
        game.base.riding = None;
        let station = &game.base.stations[1];
        let stops = game.stops(station);
        let named = |stop: &Stop| {
            let offer = go(&game, station, *stop, (stop.to == 0, false));
            let text = offer.map_or_else(|text| text, |(_, text)| text);
            (stop_name(&game, station, stop), text)
        };
        let named: Vec<(String, String)> = stops.iter().map(named).collect();
        let named: Vec<(&str, &str)> = named.iter().map(|(a, b)| (&**a, &**b)).collect();
        let [here, send] = ["The car is here", "Send the car there"];
        let longer = "Needs a longer winch";
        assert_eq!(
            named,
            [
                ("Surface", here),
                ("Stone", send),
                ("Bottom", send),
                ("Deepstone", longer),
                ("Granite", longer),
            ]
        );
        let at = station.at;
        dig(&mut game, at, 5);
        let station = &game.base.stations[1];
        let deep = game.depth_below(station, 5);
        let text = format!("The shaft ends at {deep} m. Dig on to go deeper.");
        assert_eq!(ends(&game, station), text);
        let stone = game.stops(station)[2];
        let offer = go(&game, station, stone, (false, true));
        assert_eq!(offer, Err("Dig the shaft deeper".to_owned()));
        // Far down there is no surface.
        let cave = Station::winch(at.offset(0, 90), &game.lengths);
        let top = game.stops(&cave)[0];
        assert_eq!(stop_name(&game, &cave, &top), "Top");
    }

    #[test]
    fn a_material_goes_in_and_comes_back() {
        let mut game = game(30);
        let goods = goods(&game);
        let brick = game.items.find("brick").unwrap();
        let order = |game: &Mine| {
            let station = &game.base.stations[1];
            give_or_take(game, &goods, station, brick).map(|(order, _)| order)
        };
        assert_eq!(order(&game), Err("You have none".to_owned()));
        game.hold.put(&game.items, Stack::new(brick, 13)).unwrap();
        assert_eq!(order(&game), Ok(Order::Put(brick)));
        let store = &mut game.base.stations[1].store;
        game.hold.move_to(&game.items, store, brick, u64::MAX);
        assert_eq!(order(&game), Ok(Order::Take(brick, 10)), "there is no room");
    }

    #[test]
    fn the_other_button_follows_the_car() {
        let mut game = game(30);
        let foot = game.base.stations[1].foot();
        game.body.pos.y = foot.y - game.body.half.y;
        assert_eq!(trip(&game, 1), ("The car is here", None));
        game.base.stations[1].lift.as_mut().unwrap().y = 20.0;
        assert_eq!(trip(&game, 1), ("Call the car", Some(Order::Go(0))));
        game.base.stations[1].lift.as_mut().unwrap().to = Some(0.0);
        assert_eq!(trip(&game, 1), ("On its way", None));
        game.base.riding = Some(1);
        assert_eq!(trip(&game, 1), ("On its way", None));
        game.base.stations[1].lift.as_mut().unwrap().to = None;
        assert_eq!(trip(&game, 1), ("Go up", Some(Order::Go(0))));
        game.base.stations[1].lift.as_mut().unwrap().y = 0.0;
        assert_eq!(trip(&game, 1), ("Go down", Some(Order::Go(30))));
        let at = game.base.stations[1].at;
        dig(&mut game, at, 0);
        assert_eq!(trip(&game, 1), ("Dig a shaft", None));
    }
}
