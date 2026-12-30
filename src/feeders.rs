//! The windows of auto drills and charging posts.

use oxel_2d::{Art, ArtError, SpriteId};
use oxel_core::libm;
use oxel_inventory::ItemId;
use oxel_inventory::container::Stack;
use oxel_tiles::{Kind, Shape, TilePos};

use overburden::base::{BURN, Machine, Order, Station};
use overburden::game::{Act, Mine};
use overburden::rig::{Bore, TANK};

use crate::hud;
use crate::panel::{CREAM, GOLD, Panel, RED, WHITE, over};
use crate::stock::{Line, label};
use crate::widgets::{Cells, DIM};
use crate::windows::{FIRE, Half, Sight, Touch, Windows, give, span, take};

/// The size that an auto drill's window wants.
pub const RIG: [i32; 2] = [330, 202];
/// And that of a charging post.
pub const POST: [i32; 2] = [290, 156];

/// How many ticks a piece of coal lasts an auto drill.
const LASTS: u32 = 20 * 60;
/// How many ticks' worth of coal a charging post burns in one.
const HUNGRY: u32 = 3;
/// How far down the windows' parts begin, and how far they are from the sides.
const TOP: i32 = 34;
const EDGE: i32 = 10;
/// How wide and tall the picture of the ground is.
const PICTURE: i32 = 109;
/// How wide and tall a slot is, and how tall the line that says how it goes.
const SLOT: i32 = 34;
const SCREEN: i32 = 17;
/// The dark of a tunnel, and the sky.
const TUNNEL: u32 = 0x14101a;
const SKY: u32 = 0x5f9ae0;
/// All is well.
const FINE: u32 = 0x9dff8a;
/// What flows from a post.
const CURRENT: u32 = 0x6cecff;

/// What a tile is in the picture of the ground.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Spot {
    Sky,
    Open,
    /// The rock of a layer.
    Rock(usize),
    /// Ore in a layer, and whether the drill could dig it up.
    Ore(usize, Kind, bool),
}

impl Spot {
    fn of(game: &Mine, pos: TilePos) -> Self {
        let Some(cell) = game.grid.get(pos) else {
            return Self::Open;
        };
        let kind = cell.front;
        for (i, layer) in game.strata.iter().enumerate() {
            if layer.ores.contains(&kind) {
                let soft = game.tiles.get(kind).tier <= game.perks.rig.tier;
                return Self::Ore(i, kind, soft && !game.holds_up(pos));
            } else if layer.rock == kind {
                return Self::Rock(i);
            }
        }
        if game.tiles.get(kind).shape == Shape::Solid {
            Self::Rock(0)
        } else if cell.back == Kind::AIR {
            Self::Sky
        } else {
            Self::Open
        }
    }

    /// The layer that it is part of, if it is ground.
    fn layer(self) -> Option<usize> {
        match self {
            Self::Rock(layer) | Self::Ore(layer, _, _) => Some(layer),
            Self::Sky | Self::Open => None,
        }
    }
}

/// The part of `rect` that is in `window`.
fn clip([x, y, w, h]: [i32; 4], [left, top, wide, tall]: [i32; 4]) -> [i32; 4] {
    let (from, to) = (x.max(left), (x + w).min(left + wide));
    let (first, last) = (y.max(top), (y + h).min(top + tall));
    [from, first, (to - from).max(0), (last - first).max(0)]
}

/// How long the coal in an auto drill or a charging post lasts, in ticks.
fn lasts(station: &Station) -> u64 {
    let coal = station.store.get(TANK).map_or(0, |stack| stack.count);
    let (each, by) = burns(station.machine);
    let left = u64::from(station.heat) + coal * u64::from(each);
    left.div_ceil(u64::from(by))
}

/// The heat in a piece of coal, and how much of it is gone each tick.
fn burns(machine: Machine) -> (u32, u32) {
    match machine {
        Machine::Post => (BURN, HUNGRY),
        _ => (LASTS, 1),
    }
}

/// What an auto drill says about itself.
fn mood(state: Bore) -> (&'static str, u32) {
    match state {
        Bore::Digging => ("Digging", FIRE),
        Bore::Cold => ("Needs coal", RED),
        Bore::Full => ("Full, empty it", RED),
        Bore::Done => ("Nothing left here", GOLD),
    }
}

/// What a charging post says about itself.
fn hum(game: &Mine, station: &Station) -> (&'static str, u32) {
    if station.works() {
        ("Charging the robot", CURRENT)
    } else if lasts(station) == 0 {
        ("Needs coal", RED)
    } else if game.power >= 0.995 {
        ("Ready, the battery is full", FINE)
    } else {
        ("Ready", FINE)
    }
}

/// What the windows are drawn with.
pub struct Feeders {
    rig: SpriteId,
    post: SpriteId,
    bolt: SpriteId,
}

impl Feeders {
    pub fn new(art: &Art) -> Result<Self, ArtError> {
        Ok(Self {
            rig: art.sprite("icon_rig")?,
            post: art.sprite("icon_post")?,
            bolt: art.sprite("bolt")?,
        })
    }

    /// The picture of an auto drill or a charging post.
    pub fn icon(&self, machine: Machine) -> SpriteId {
        match machine {
            Machine::Post => self.post,
            _ => self.rig,
        }
    }

    /// The auto drill's window. `lines` is how what is in it moves, and `age`
    /// how many ticks it has been open.
    pub fn rig(
        &self,
        panel: &mut Panel<'_>,
        sight: Sight<'_>,
        touch: &mut Touch,
        rect: [i32; 4],
        (lines, age): (&[Line], u32),
    ) {
        let [x, y, w, _] = rect;
        let Sight {
            goods,
            game,
            station,
            ..
        } = sight;
        let state = game.bore(station);
        self.ground(panel, sight, touch, [x + EDGE, y + TOP], (state, age));

        let left = x + EDGE + PICTURE + EDGE;
        let end = x + w - EDGE;
        let (text, color) = mood(state);
        let goal = station.goal.filter(|_| state == Bore::Digging);
        let cut = goal.map(|goal| {
            let mut cuts = game.digs.iter(&game.grid, &game.tiles);
            cuts.find(|cut| cut.0 == goal).map_or(0.0, |cut| cut.1)
        });
        let line = [left, y + TOP, end - left, SCREEN];
        screen(panel, line, (text, color), cut.map(|cut| cut as f32), age);
        if let Some(name) = goal.and_then(|goal| ore(game, goal)) {
            panel.text_to(end - 6, y + TOP + 3, name, CREAM);
        }

        let top = y + TOP + SCREEN + 5;
        coal(panel, sight, touch, [left, top]);
        let ticks = lasts(station);
        if ticks > 0 {
            let color = if ticks < 60 * 60 { GOLD } else { CREAM };
            panel.text_to(end, top + 5, "Lasts", DIM);
            panel.text_to(end, top + 20, &span(ticks), color);
        } else {
            panel.text_to(end, top + 12, "It burns coal", DIM);
        }

        let row = y + TOP + PICTURE - SLOT;
        panel.text(left, row - 14, "Dug up", DIM);
        let price = |stack: &Stack| game.worth(stack.item) * stack.count;
        let bins = station.store.slots().iter().skip(TANK + 1);
        let worth: u64 = bins
            .clone()
            .filter_map(|slot| slot.stack.as_ref().map(price))
            .sum();
        if worth > 0 {
            let sum = goods.number(worth);
            let number = panel.canvas().width(&sum);
            panel.text_to(end, row - 14, &sum, GOLD);
            panel.sprite(goods.coin, end - number - 12, row - 14);
        }
        let count = bins.len().max(1) as i32;
        // They end where the line above does.
        let from = |i: i32| left + i * (end - left + 6) / count;
        for (i, slot) in (0..).zip(bins) {
            let place = [from(i), row, from(i + 1) - from(i) - 6, SLOT];
            let what = slot.stack.as_ref().map(|stack| (stack.item, stack.count));
            bin(panel, sight, touch, place, (what, slot.most), lines);
        }
        self.left(
            panel,
            sight,
            touch,
            [x + EDGE + 1, y + TOP + PICTURE + 10],
            state,
        );

        let order = game
            .hold
            .stacks()
            .any(|stack| fits(game, station, stack.item));
        let order = order.then_some(Order::PutAll);
        let text = ("Put in coal", goods.key(Act::Use), None);
        Windows::button(panel, touch, rect, Half::Left, text, order);
        let mut dug = station.store.slots().iter().skip(TANK + 1);
        let order = dug.any(|slot| {
            let one = slot.stack.as_ref().map(|stack| Stack::new(stack.item, 1));
            one.is_some_and(|one| game.hold.room(&game.items, &one) > 0)
        });
        let order = order.then_some(Order::TakeAll);
        let text = ("Take it all", goods.key(Act::Other), None);
        Windows::button(panel, touch, rect, Half::Right, text, order);
    }

    /// What is still in the ground, in a line below the picture of it.
    fn left(
        &self,
        panel: &mut Panel<'_>,
        sight: Sight<'_>,
        touch: &mut Touch,
        [x, y]: [i32; 2],
        state: Bore,
    ) {
        let Sight {
            goods,
            game,
            station,
            ..
        } = sight;
        if state == Bore::Done {
            let text = "Pack it up and move it to more ore";
            panel.text(x, y, text, CREAM);
            return;
        }
        let text = "Still in reach";
        panel.text(x, y, text, DIM);
        let mut at = x + panel.canvas().width(text) + 10;
        for (item, count) in game.ores_near(station) {
            let number = goods.number(count);
            let wide = 19 + panel.canvas().width(&number);
            panel.sprite(goods.icon(item), at, y - 4);
            panel.text(at + 19, y, &number, CREAM);
            if touch.hand.over([at, y - 4, wide, 17]) {
                touch.hint = Some((label(game, item).to_owned(), false));
            }
            at += wide + 10;
        }
    }

    /// The ground that an auto drill reaches, with the ore that is in it.
    fn ground(
        &self,
        panel: &mut Panel<'_>,
        sight: Sight<'_>,
        touch: &mut Touch,
        [x, y]: [i32; 2],
        (state, age): (Bore, u32),
    ) {
        let Sight {
            goods,
            game,
            station,
            ..
        } = sight;
        let window = [x, y, PICTURE, PICTURE];
        panel.well(x, y, PICTURE, PICTURE, TUNNEL);
        let reach = game.perks.reach;
        let each = (PICTURE / (2 * reach.ceil() as i32 + 1)).max(2);
        let (cx, cy) = (x + PICTURE / 2, y + PICTURE / 2);
        let middle = TilePos::at(station.mouth());
        let far = PICTURE / 2 / each + 1;
        // Where a tile so far from the middle is.
        let place = |tx: i32, ty: i32| [cx + tx * each - each / 2, cy + ty * each - each / 2];
        let look = |tx: i32, ty: i32| Spot::of(game, middle.offset(tx, ty));
        for ty in -far..=far {
            let row: Vec<Spot> = (-far..=far).map(|tx| look(tx, ty)).collect();
            let mut at = -far;
            for run in row.chunk_by(|a, b| a.layer() == b.layer() && a.layer().is_some() || a == b)
            {
                let [left, top] = place(at, ty);
                let rect = clip([left, top, each * run.len() as i32, each], window);
                at += run.len() as i32;
                match run[0] {
                    Spot::Sky => panel.rect(rect[0], rect[1], rect[2], rect[3], SKY),
                    Spot::Open => {}
                    Spot::Rock(layer) | Spot::Ore(layer, _, _) => {
                        panel.ground(rect, goods.grounds[layer], rect[1], 0.62);
                    }
                }
            }
            for (tx, spot) in (-far..).zip(row) {
                let [left, top] = place(tx, ty);
                let solid = spot.layer().is_some();
                let above = look(tx, ty - 1).layer().is_some();
                if let Spot::Ore(_, kind, _) = spot {
                    let same = |dx: i32, dy: i32| match look(tx + dx, ty + dy) {
                        Spot::Ore(_, other, _) => other == kind,
                        _ => false,
                    };
                    let edges = [same(0, -1), same(-1, 0), same(0, 1), same(1, 0)];
                    let rect = clip([left, top, each, each], window);
                    vein(panel, rect, color(game, kind), edges);
                }
                if solid != above {
                    let [left, top, w, h] = clip([left, top, each, 1], window);
                    let (light, alpha) = if solid { (WHITE, 0.3) } else { (0, 0.5) };
                    panel.veil(left, top, w, h, light, alpha);
                }
            }
        }
        self.circle(
            panel,
            [cx, cy],
            (reach + 0.5) * f64::from(each),
            (state, age),
        );
        if let Some(goal) = station.goal.filter(|_| state != Bore::Done) {
            let [left, top] = place(goal.x - middle.x, goal.y - middle.y);
            let live = state == Bore::Digging;
            aim(panel, [cx, cy], [left, top, each], live, age);
        }
        // It stands on the ground above the middle.
        let foot = cy - each / 2;
        panel.sprite(self.rig, cx - 8, foot - 15);
        panel.inset(x, y, PICTURE, PICTURE);
        if touch.hand.over(window) {
            let [hx, hy] = touch.hand.at;
            let tile = |to: i32, from: i32| (to - from + each / 2).div_euclid(each);
            let pos = middle.offset(tile(hx, cx), tile(hy, cy));
            touch.hint = told(game, station, pos);
        }
    }

    /// How far it reaches. What is outside of that is dark.
    fn circle(
        &self,
        panel: &mut Panel<'_>,
        [cx, cy]: [i32; 2],
        reach: f64,
        (state, age): (Bore, u32),
    ) {
        let half = PICTURE / 2;
        for down in -half..=half {
            let chord = reach * reach - f64::from(down * down);
            let wide = libm::sqrt(chord.max(0.0)).round() as i32;
            let out = half - wide.min(half);
            if out > 0 {
                panel.veil(cx - half, cy + down, out, 1, 0, 0.62);
                panel.veil(cx + half + 1 - out, cy + down, out, 1, 0, 0.62);
            }
        }
        const DOTS: u32 = 120;
        let (color, light, turn) = match state {
            Bore::Digging => (0xffc46e, 0.75, age / 5),
            _ => (0xb9b2c2, 0.4, 0),
        };
        for i in (0..DOTS).filter(|i| (i + turn) % 6 < 3) {
            let angle = std::f64::consts::TAU * f64::from(i) / f64::from(DOTS);
            let across = (libm::cos(angle) * reach).round() as i32;
            let down = (libm::sin(angle) * reach).round() as i32;
            if across.abs() <= half && down.abs() <= half {
                panel.veil(cx + across, cy + down, 1, 1, color, light);
            }
        }
    }

    /// The charging post's window, `age` ticks after it was opened.
    pub fn post(
        &self,
        panel: &mut Panel<'_>,
        sight: Sight<'_>,
        touch: &mut Touch,
        rect: [i32; 4],
        age: u32,
    ) {
        let [x, y, w, _] = rect;
        let Sight {
            goods,
            game,
            station,
            ..
        } = sight;
        let live = station.works();
        let (text, color) = hum(game, station);
        let line = [x + EDGE, y + TOP, w - 2 * EDGE, SCREEN];
        screen(panel, line, (text, color), None, age);
        let ticks = lasts(station);
        if ticks > 0 {
            let color = if ticks < 20 * 60 { GOLD } else { CREAM };
            let text = format!("{} left", span(ticks));
            panel.text_to(x + w - EDGE - 6, y + TOP + 3, &text, color);
        }

        let top = y + TOP + SCREEN + 8;
        coal(panel, sight, touch, [x + EDGE + 1, top]);
        // The battery is as far from the right as the coal is from the left.
        let bar = x + w - EDGE - 105;
        let (from, to) = (x + EDGE + 78, bar - 12);
        cable(panel, [from, to, top + SLOT / 2], live, age);
        panel.sprite(self.bolt, bar - 2, top + 4);
        panel.text(bar + 9, top + 5, "Battery", CREAM);
        let full = (game.power * 100.0).floor() as u64;
        panel.text_to(x + w - EDGE - 1, top + 5, &format!("{full}%"), GOLD);
        let beat = live.then_some(age);
        panel.battery([bar, top + 20], [8, 11], Cells::of(game, beat));

        let text = "Charges the robot while it is near";
        panel.text_mid(x + w / 2, top + SLOT + 11, text, DIM);
        let order = game
            .hold
            .stacks()
            .any(|stack| fits(game, station, stack.item));
        let order = order.then_some(Order::PutAll);
        let text = ("Put in coal", goods.key(Act::Use), None);
        Windows::button(panel, touch, rect, Half::Both, text, order);
    }
}

/// Whether there is room for one more of an item in a station.
fn fits(game: &Mine, station: &Station, item: ItemId) -> bool {
    station.store.room(&game.items, &Stack::new(item, 1)) > 0
}

/// The colour of some ore.
fn color(game: &Mine, kind: Kind) -> u32 {
    hud::color(&game.tiles.get(kind).name)
}

/// The name of what is dug up here.
fn ore(game: &Mine, pos: TilePos) -> Option<&str> {
    let kind = game.grid.get(pos)?.front;
    let mut items = game.items.iter();
    let item = items.find(|(_, item)| item.kind.tile == Some(kind));
    item.map(|(_, item)| &*item.kind.label)
}

/// What there is to say about a tile in reach of an auto drill, and whether it
/// is bad news.
fn told(game: &Mine, station: &Station, pos: TilePos) -> Option<(String, bool)> {
    let Spot::Ore(_, _, soft) = Spot::of(game, pos) else {
        return None;
    };
    let name = ore(game, pos)?;
    Some(
        if pos.center().distance(station.mouth()) > game.perks.reach {
            (format!("{name}, too far away"), true)
        } else if !soft {
            (format!("{name}, out of its reach"), true)
        } else {
            (name.to_owned(), false)
        },
    )
}

/// A tile of ore. `same` is whether the vein goes on above, to the left, below
/// and to the right.
fn vein(panel: &mut Panel<'_>, [x, y, w, h]: [i32; 4], color: u32, same: [bool; 4]) {
    panel.rect(x, y, w, h, color);
    let [above, left, below, right] = same;
    if !left {
        panel.veil(x, y, 1, h, WHITE, 0.25);
    }
    if !right {
        panel.veil(x + w - 1, y, 1, h, 0, 0.3);
    }
    if !below {
        panel.veil(x, y + h - 1, w, 1, 0, 0.45);
    }
    if !above {
        panel.veil(x, y, w, 1, WHITE, 0.45);
    }
}

/// The tile that an auto drill digs at, and the way there from its mouth.
fn aim(panel: &mut Panel<'_>, [cx, cy]: [i32; 2], [x, y, each]: [i32; 3], live: bool, age: u32) {
    let (color, light) = if live {
        (0xfff3b0, 0.9)
    } else {
        (0xb9b2c2, 0.5)
    };
    let to = [x + each / 2, y + each / 2];
    let steps = (to[0] - cx).abs().max((to[1] - cy).abs());
    let turn = if live { age as i32 / 3 } else { 0 };
    for i in (0..steps).filter(|i| (i - turn).rem_euclid(4) < 2) {
        let at = |from: i32, to: i32| from + ((to - from) * i + steps / 2).div_euclid(steps);
        panel.veil(at(cx, to[0]), at(cy, to[1]), 1, 1, color, light);
    }
    // Four corners that close in on it.
    let out = if live {
        1 + i32::from(age % 30 < 15)
    } else {
        1
    };
    let (left, top, side) = (x - out, y - out, each + 2 * out);
    for (at, down) in [(0, 0), (side - 1, 0), (0, side - 1), (side - 1, side - 1)] {
        let (px, py) = (left + at, top + down);
        let (dx, dy) = (if at == 0 { 0 } else { -1 }, if down == 0 { 0 } else { -1 });
        panel.veil(px + dx, py, 2, 1, color, light);
        panel.veil(px, py + dy, 1, 2, color, light);
    }
}

/// A dark line that says how it goes, with a light. `done` fills it up from
/// the left.
fn screen(
    panel: &mut Panel<'_>,
    [x, y, w, h]: [i32; 4],
    (text, color): (&str, u32),
    done: Option<f32>,
    age: u32,
) {
    panel.well(x, y, w, h, 0x100d16);
    panel.veil(x, y, w, h, color, 0.14);
    if let Some(done) = done {
        let full = (w as f32 * done.clamp(0.0, 1.0)).round() as i32;
        panel.veil(x, y, full, h, color, 0.3);
        panel.veil(x + full - 1, y, 1, h, color, 0.8);
    }
    panel.inset(x, y, w, h);
    let beat = libm::sinf(age as f32 * 0.09) * 0.5 + 0.5;
    panel.round([x + 5, y + 4, 9, 9], 3, over(color, 0.2 + 0.25 * beat));
    panel.rect(x + 7, y + 6, 5, 5, color);
    panel.veil(x + 7, y + 6, 4, 1, WHITE, 0.55);
    panel.text(x + 19, y + 3, text, color);
}

/// The slot for coal, with what is left of the piece that burns now.
fn coal(panel: &mut Panel<'_>, sight: Sight<'_>, touch: &mut Touch, [x, y]: [i32; 2]) {
    let Sight {
        goods,
        game,
        station,
        ..
    } = sight;
    let Some(coal) = game.items.find("coal") else {
        return;
    };
    let count = station.store.get(TANK).map_or(0, |stack| stack.count);
    let place = [x, y, SLOT, SLOT];
    panel.well(x, y, SLOT, SLOT, 0x15111c);
    if count > 0
        && let Some(item) = game.items.get(coal)
    {
        panel.ground(place, goods.ground(&item.kind), x, 0.62);
    }
    let offer = if count > 0 {
        Some(take(game, goods, station, coal))
    } else {
        give(game, goods, coal)
    };
    if offer.is_some_and(|offer| touch.take_up(place, offer)) {
        panel.veil(x, y, SLOT, SLOT, WHITE, 0.2);
    }
    panel.inset(x, y, SLOT, SLOT);
    let light = if count > 0 { 1.0 } else { 0.25 };
    panel.lit_sprite(goods.icon(coal), x + 7, y + 9, light);
    let each = burns(station.machine).0;
    let fire = (26.0 * station.heat as f32 / each as f32).ceil() as i32;
    panel.rect(x + 28, y + 3, 4, 28, 0x0d0a12);
    panel.rect(x + 29, y + 30 - fire, 2, fire, FIRE);
    let (name, number) = if count > 0 {
        (CREAM, GOLD)
    } else {
        (DIM, 0x7d7486)
    };
    panel.text(x + SLOT + 6, y + 5, "Coal", name);
    panel.text(x + SLOT + 6, y + 20, &goods.number(count), number);
}

/// A slot that fills up from below with what was dug up.
fn bin(
    panel: &mut Panel<'_>,
    sight: Sight<'_>,
    touch: &mut Touch,
    rect: [i32; 4],
    (what, most): (Option<(ItemId, u64)>, Option<u64>),
    lines: &[Line],
) {
    let Sight {
        goods,
        game,
        station,
        ..
    } = sight;
    let [x, y, w, h] = rect;
    panel.well(x, y, w, h, 0x15111c);
    let Some((item, count)) = what else {
        panel.inset(x, y, w, h);
        panel.rect(x + w / 2 - 3, y + h / 2, 6, 1, 0x3d3948);
        if touch.hand.over(rect) {
            let most = goods.number(most.unwrap_or(0));
            let text = format!("Room for {most} of one kind of ore");
            touch.hint = Some((text, false));
        }
        return;
    };
    let share = count as f32 / most.unwrap_or(count).max(1) as f32;
    let tall = (h as f32 * share.min(1.0)).ceil() as i32;
    if let Some(item) = game.items.get(item) {
        let ground = goods.ground(&item.kind);
        panel.ground([x, y, w, h], ground, x, 0.2);
        panel.ground([x, y + h - tall, w, tall], ground, x, 0.72);
        panel.veil(x, y + h - tall, w, 1, WHITE, 0.4);
    }
    let glow = lines.get(item.0 as usize).map_or(0.0, Line::glow);
    if glow > 0.0 {
        panel.veil(x, y, w, h, goods.color(item), glow * 0.6);
    }
    if touch.take_up(rect, take(game, goods, station, item)) {
        panel.veil(x, y, w, h, WHITE, 0.2);
    }
    panel.inset(x, y, w, h);
    panel.sprite(goods.icon(item), x + (w - 16) / 2, y + 3);
    let full = Some(count) >= most;
    if full {
        for edge in [
            [x, y, w, 1],
            [x, y + h - 1, w, 1],
            [x, y, 1, h],
            [x + w - 1, y, 1, h],
        ] {
            panel.rect(edge[0], edge[1], edge[2], edge[3], RED);
        }
    }
    let color = if full { RED } else { CREAM };
    panel.text_mid(x + w / 2, y + 21, &goods.number(count), color);
}

/// The cable from the coal to the battery, with what flows in it.
fn cable(panel: &mut Panel<'_>, [from, to, y]: [i32; 3], live: bool, age: u32) {
    let outline = panel.outline();
    panel.rect(from, y - 2, to - from, 5, outline);
    panel.rect(
        from,
        y - 1,
        to - from,
        3,
        if live { 0x14505e } else { 0x2a2533 },
    );
    for end in [from - 2, to - 2] {
        panel.rect(end, y - 4, 4, 9, outline);
        panel.rect(end + 1, y - 3, 2, 7, 0x8d8496);
        panel.rect(end + 1, y - 3, 1, 7, 0xb9c4d0);
    }
    if !live {
        return;
    }
    let (first, last) = (from + 2, to - 2);
    for x in first..last {
        let part = (x - age as i32 / 2).rem_euclid(14);
        let light = [0.95, 0.75, 0.5, 0.3, 0.15];
        // The head of each pulse is on its right.
        if let Some(light) = light.get((13 - part) as usize) {
            panel.veil(x, y - 1, 1, 3, CURRENT, *light);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxel_core::{InputFrame, SimRunner};
    use oxel_tiles::glam::DVec2;

    /// A game with a machine and two pieces of coal in it, right by the robot.
    fn game(machine: Machine) -> SimRunner<Mine> {
        let mut runner = SimRunner::<Mine>::new(7).unwrap();
        let game = &mut runner.game;
        game.base.landing = 0;
        game.power = 0.1;
        let at = game.base.stations[0].at.offset(20, 0);
        let mut station = Station::new(machine, at, &game.items, &game.recipes);
        let coal = Stack::new(game.items.find("coal").unwrap(), 2);
        station.store.put(&game.items, coal).unwrap();
        game.body.pos = station.middle() + DVec2::new(-2.0, 0.0);
        let copper = game.tiles.find("copper").unwrap();
        for y in 0..4 {
            game.grid
                .set_front(TilePos::at(station.mouth()).offset(-3, y), copper);
        }
        game.base.stations.push(station);
        runner
    }

    #[test]
    fn coal_lasts_as_long_as_the_windows_say() {
        for machine in [Machine::Rig, Machine::Post] {
            let mut runner = game(machine);
            let before = lasts(&runner.game.base.stations[1]);
            for tick in 1..=90 {
                runner.step(&InputFrame::default()).unwrap();
                let station = &runner.game.base.stations[1];
                assert!(station.works(), "{machine:?} {tick}");
                assert_eq!(lasts(station), before - tick, "{machine:?}");
            }
        }
    }

    #[test]
    fn the_picture_tells_what_is_in_reach() {
        let runner = game(Machine::Rig);
        let game = &runner.game;
        let station = &game.base.stations[1];
        let mouth = TilePos::at(station.mouth());
        let copper = told(game, station, mouth.offset(-3, 1));
        assert_eq!(copper, Some(("Copper ore".to_owned(), false)));
        assert_eq!(told(game, station, mouth.offset(1, 0)), None);
        let found: u64 = game.ores_near(station).iter().map(|ore| ore.1).sum();
        let around = (-12..=12).flat_map(|y| (-12..=12).map(move |x| mouth.offset(x, y)));
        let told = around.filter(|&pos| told(game, station, pos).is_some_and(|told| !told.1));
        assert_eq!(told.count() as u64, found);
    }
}
