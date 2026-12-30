//! The windows of auto drills and charging posts.

use oxel_2d::{Art, ArtError, SpriteId};
use oxel_core::libm;
use oxel_inventory::ItemId;
use oxel_inventory::container::Stack;
use oxel_tiles::Kind;

use overburden::base::{BURN, Machine, Order, Station};
use overburden::game::{Act, Mine};
use overburden::node::Node;
use overburden::research::Gift;
use overburden::rig::{Bore, HUNGRY, KEEP, LASTS, STASH, TANK};

use crate::panel::{CREAM, GOLD, Panel, RED, WHITE, over};
use crate::stock::{Line, label, short};
use crate::widgets::{Cells, DIM, wrap};
use crate::windows::{FIRE, Half, Sight, Touch, Windows, give, span, take};

/// The size that an auto drill's window wants.
pub const RIG: [i32; 2] = [308, 180];
/// And that of a charging post.
pub const POST: [i32; 2] = [290, 156];

/// How far down the windows' parts begin, and how far they are from the sides.
const TOP: i32 = 34;
const EDGE: i32 = 10;
/// How wide and tall a slot is, how tall the line that says how it goes, and
/// how tall the place for what an auto drill brings up.
const SLOT: i32 = 34;
const SCREEN: i32 = 17;
const PILE: i32 = 41;
/// All is well.
const FINE: u32 = 0x9dff8a;
/// What flows from a post.
const CURRENT: u32 = 0x6cecff;

/// The cave that a drill stands in, tile by tile: rock, ore and air.
const CAVE: [&str; 13] = [
    "###########",
    "####...####",
    "##.......##",
    "#.........#",
    "#.........#",
    "#..........",
    "...........",
    "...........",
    "#oo#####oo#",
    "##oo###oo##",
    "###ooo#o###",
    "###########",
    "###########",
];
/// How large a tile of it is, how large all of it, and where its floor is.
const TILE: i32 = 8;
const PICTURE: [i32; 2] = [88, 104];
const FLOOR: i32 = 64;
/// How far a node's picture sticks out of its tiles.
const RIM: i32 = 2;

/// The item that a kind of ore gives.
pub fn piece(game: &Mine, ore: Kind) -> Option<ItemId> {
    let mut items = game.items.iter();
    items.find_map(|(id, item)| (item.kind.tile == Some(ore)).then_some(id))
}

/// The name of a node's ore, without the word.
pub fn metal(game: &Mine, node: &Node) -> String {
    piece(game, node.ore).map_or_else(String::new, |item| short(label(game, item)))
}

/// Whether auto drills are good enough for some ore.
pub fn soft(game: &Mine, ore: Kind) -> bool {
    game.perks.rig.speed(game.tiles.get(ore)) > 0.0
}

/// The topic that makes auto drills good enough for some ore.
fn better(game: &Mine, ore: Kind) -> Option<&str> {
    let need = game.tiles.get(ore).tier;
    let mut topics = game.topics.iter().zip(&game.studied);
    topics.find_map(|(topic, &known)| match topic.gives {
        Gift::Rigs { tier, .. } if tier >= need && !known => Some(&*topic.label),
        _ => None,
    })
}

/// How an auto drill goes on if nobody looks after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ahead {
    /// It is full after so many ticks.
    Full(u64),
    /// Its coal is gone after so many more pieces.
    Cold(u64),
}

impl Ahead {
    fn of(game: &Mine, station: &Station) -> Option<Self> {
        let (item, ticks) = game.yields(station)?;
        let (ticks, done) = (u64::from(ticks), u64::from(station.done));
        let slots = station.store.slots();
        let room = |slot: usize| {
            let there = slots[slot].stack.map_or(0, |stack| stack.count);
            slots[slot].most.unwrap_or(0).saturating_sub(there)
        };
        let need = |pieces: u64| (pieces * ticks + 1).saturating_sub(done);
        if feeds(station, item) {
            // The fire takes some of it, once there is little coal left.
            let lasts = u64::from(LASTS);
            let there = slots[TANK].stack.map_or(0, |stack| stack.count);
            let all = need((room(STASH) + KEEP).saturating_sub(there));
            let fed = (lasts > ticks).then(|| all * lasts / (lasts - ticks));
            return fed.map(|fed| Self::Full(fed.max(need(room(STASH)))));
        }
        let (need, coal) = (need(room(STASH)), lasts(station));
        Some(if need <= coal {
            Self::Full(need)
        } else {
            Self::Cold((done + coal).saturating_sub(1) / ticks)
        })
    }

    fn text(self) -> String {
        match self {
            Self::Full(ticks) => format!("Full in {}", about(ticks)),
            Self::Cold(0) => "Coal runs out".to_owned(),
            Self::Cold(pieces) => format!("Coal for {pieces}"),
        }
    }
}

/// Whether what an auto drill brings up keeps it going.
fn feeds(station: &Station, item: ItemId) -> bool {
    station.store.slots()[TANK].rule.takes(item)
}

/// How long ticks are, in few letters.
fn about(ticks: u64) -> String {
    const MINUTE: u64 = 60 * 60;
    if ticks < 2 * MINUTE {
        format!("{} s", ticks.div_ceil(60))
    } else {
        format!("{} min", ticks.div_ceil(MINUTE))
    }
}

/// How many pieces a minute that is, if each takes so many ticks.
fn rate(ticks: u32) -> String {
    let tenths = (36_000 + ticks / 2) / ticks.max(1);
    if tenths < 100 {
        format!("{}.{} a minute", tenths / 10, tenths % 10)
    } else {
        format!("{} a minute", (tenths + 5) / 10)
    }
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
        Bore::Hard => ("Too hard for it", RED),
    }
}

/// What there is to say about an auto drill's coal, in two lines.
fn coal_note(station: &Station, item: ItemId, state: Bore) -> [(String, u32); 2] {
    let ticks = lasts(station);
    let (first, second) = if state == Bore::Hard {
        (("", DIM), ("It burns coal", DIM))
    } else if feeds(station, item) && state == Bore::Cold {
        (("A first piece", CREAM), ("gets it going", CREAM))
    } else if feeds(station, item) {
        (("Feeds itself", FINE), ("from the node", DIM))
    } else {
        let (text, ticks, color) = match ticks {
            0 => ("A piece lasts", u64::from(LASTS), CREAM),
            _ if ticks < 60 * 60 => ("Lasts", ticks, GOLD),
            _ => ("Lasts", ticks, CREAM),
        };
        return [(text.to_owned(), DIM), (about(ticks), color)];
    };
    [first, second].map(|(text, color)| (text.to_owned(), color))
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
    icon: SpriteId,
    post: SpriteId,
    bolt: SpriteId,
    rig: SpriteId,
    wheel: [SpriteId; 4],
    auger: [SpriteId; 4],
    /// The nodes, by their ore.
    nodes: Vec<(Kind, SpriteId)>,
}

impl Feeders {
    pub fn new(art: &Art, game: &Mine) -> Result<Self, ArtError> {
        let mut nodes = Vec::new();
        for &ore in game.strata.iter().flat_map(|layer| &layer.ores) {
            let name = format!("node_{}", game.tiles.get(ore).name);
            nodes.push((ore, art.sprite(&name)?));
        }
        Ok(Self {
            icon: art.sprite("icon_rig")?,
            post: art.sprite("icon_post")?,
            bolt: art.sprite("bolt")?,
            rig: art.sprite("rig")?,
            wheel: [
                art.sprite("rig_wheel_0")?,
                art.sprite("rig_wheel_1")?,
                art.sprite("rig_wheel_2")?,
                art.sprite("rig_wheel_3")?,
            ],
            auger: [
                art.sprite("rig_auger_0")?,
                art.sprite("rig_auger_1")?,
                art.sprite("rig_auger_2")?,
                art.sprite("rig_auger_3")?,
            ],
            nodes,
        })
    }

    /// The picture of an auto drill or a charging post.
    pub fn icon(&self, machine: Machine) -> SpriteId {
        match machine {
            Machine::Post => self.post,
            _ => self.icon,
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
        let Some(node) = game.node_under(station) else {
            return;
        };
        let Some(item) = piece(game, node.ore) else {
            return;
        };
        let state = game.bore(station);
        let picture = [x + EDGE, y + TOP];
        let glow = lines.get(item.0 as usize).map_or(0.0, Line::glow);
        self.cave(panel, sight, (picture, node.ore), (state, age, glow));
        let [wide, tall] = PICTURE;
        if touch.hand.over([picture[0], picture[1], wide, tall]) {
            let text = format!("{} never runs out here", metal(game, node));
            touch.hint = Some((text, false));
        }

        let left = x + EDGE + wide + EDGE;
        let end = x + w - EDGE;
        let (text, color) = mood(state);
        let digs = game.yields(station).filter(|_| state == Bore::Digging);
        let done = digs.map(|(_, ticks)| station.done as f32 / ticks as f32);
        let line = [left, y + TOP, end - left, SCREEN];
        screen(panel, line, (text, color), done, age);
        if let Some((_, ticks)) = digs {
            panel.text_to(end - 6, y + TOP + 3, &rate(ticks), CREAM);
        }

        let place = [left, y + TOP + SCREEN + 6, end - left, PILE];
        if state == Bore::Hard {
            hard(panel, place, better(game, node.ore));
        } else {
            pile(panel, sight, touch, place, (item, state, glow));
        }

        let top = y + TOP + tall - SLOT;
        coal(panel, sight, touch, [left, top]);
        let [(first, light), (second, color)] = coal_note(station, item, state);
        panel.text_to(end, top + 5, &first, light);
        panel.text_to(end, top + 20, &second, color);

        let order = game
            .hold
            .stacks()
            .any(|stack| fits(game, station, stack.item));
        let order = order.then_some(Order::PutAll);
        let text = ("Put in coal", goods.key(Act::Use), None);
        Windows::button(panel, touch, rect, Half::Left, text, order);
        let some = station.store.get(STASH).is_some_and(|stack| {
            let one = Stack::new(stack.item, 1);
            game.hold.room(&game.items, &one) > 0
        });
        let order = some.then_some(Order::TakeAll);
        let text = ("Take it all", goods.key(Act::Other), None);
        Windows::button(panel, touch, rect, Half::Right, text, order);
    }

    /// The drill on its node. `glow` is how fresh the last piece is, from 0 to
    /// 1.
    fn cave(
        &self,
        panel: &mut Panel<'_>,
        sight: Sight<'_>,
        ([x, y], ore): ([i32; 2], Kind),
        (state, age, glow): (Bore, u32, f32),
    ) {
        let Sight { goods, game, .. } = sight;
        let mut strata = game.strata.iter();
        let layer = strata.position(|layer| layer.ores.contains(&ore));
        let rock = goods.grounds[layer.unwrap_or(0)];
        let [w, h] = PICTURE;
        let (middle, floor) = (x + w / 2, y + FLOOR);
        let digs = state == Bore::Digging;
        let (_, color) = mood(state);
        // The wall behind, in the light of the drill.
        panel.well(x, y, w, h, 0);
        panel.ground([x, y, w, h], rock, x, 0.3);
        let light = if digs { 0.13 } else { 0.08 };
        for size in 0..7 {
            let (wide, tall) = (84 - 10 * size, 68 - 8 * size);
            let at = [middle - wide / 2, floor - 16 - tall / 2, wide, tall];
            panel.round(at, 5, over(color, light));
        }
        let speck = piece(game, ore).map_or(WHITE, |item| goods.color(item));
        for (row, tiles) in (0..).zip(CAVE) {
            let top = y + row * TILE;
            let solid = |at: usize, row: i32| {
                let line = CAVE.get(row.max(0) as usize).copied().unwrap_or("");
                line.as_bytes().get(at) != Some(&b'.')
            };
            for (at, tile) in tiles.bytes().enumerate().filter(|&(_, tile)| tile != b'.') {
                let left = x + at as i32 * TILE;
                panel.ground([left, top, TILE, TILE], rock, top, 0.66);
                if tile == b'o' {
                    ore_in(panel, [left, top], speck, at as i32 + row);
                }
                if row > 0 && !solid(at, row - 1) {
                    panel.veil(left, top, TILE, 1, WHITE, 0.35);
                }
                if !solid(at, row + 1) {
                    panel.veil(left, top + TILE - 1, TILE, 1, 0, 0.5);
                }
            }
        }

        let left = middle - 12;
        let top = floor - 32;
        if let Some(&(_, node)) = self.nodes.iter().find(|(kind, _)| *kind == ore) {
            panel.sprite(node, left - RIM, floor - RIM);
        }
        let turn = |each: u32| if digs { (age / each % 4) as usize } else { 0 };
        panel.sprite(self.auger[turn(3)], left + 8, top + 20);
        panel.sprite(self.rig, left, top);
        panel.sprite(self.wheel[turn(4)], left + 3, top + 11);
        panel.rect(left + 12, top + 4, 4, 4, 0x1c1a28);
        let beat = digs && age / 20 % 2 == 1;
        panel.rect(left + 13, top + 5, 2, 2, color);
        if beat {
            panel.veil(left + 13, top + 5, 2, 2, 0, 0.5);
        }
        if digs {
            // The fire flickers, and there is smoke and dust.
            let high = 2 + (age / 5 % 3 % 2) as i32;
            panel.rect(left + 14, top + 11, 6, 4, 0xa14a1c);
            panel.rect(left + 14, top + 15 - high, 6, high, FIRE);
            panel.rect(left + 15, top + 14, 4, 1, 0xfff3b0);
            for puff in 0..3 {
                let part = ((age + puff * 20) % 60) as i32;
                let size = 2 + part / 20;
                let at = [left + 17 + part / 12, top - part / 3, size, size];
                panel.round(at, 1, over(0xb9b2c2, 0.4 * (1.0 - part as f32 / 60.0)));
            }
            for grain in 0..4_u32 {
                let part = ((age + grain * 7) % 28) as i32;
                let side = if grain % 2 == 0 { 1 } else { -1 };
                let far = 4 + part * (2 + grain as i32 / 2) / 6;
                let up = part * (28 - part) / 24;
                let fade = 1.0 - part as f32 / 28.0;
                panel.veil(middle + side * far, floor - 1 - up, 2, 2, speck, fade);
            }
        }
        if glow > 0.0 && digs {
            let up = ((1.0 - glow) * 9.0).round() as i32;
            let half = panel.canvas().width("+1") / 2;
            panel.faint_text(middle - half, top - 11 - up, "+1", CREAM, glow * 2.0);
        }

        // Its ore has no end.
        panel.veil(x, y + h - SCREEN, w, SCREEN, 0, 0.55);
        let wide = panel.canvas().width("Endless") + 16;
        let from = middle - wide / 2;
        panel.endless(from, y + h - 11, GOLD);
        panel.text(from + 16, y + h - 13, "Endless", CREAM);
        panel.inset(x, y, w, h);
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

/// Bits of ore in a tile of rock.
fn ore_in(panel: &mut Panel<'_>, [x, y]: [i32; 2], color: u32, kind: i32) {
    let bits = if kind % 2 == 0 {
        [[1, 1, 3], [5, 3, 2], [2, 5, 2]]
    } else {
        [[4, 0, 2], [1, 3, 2], [4, 5, 3]]
    };
    for [across, down, wide] in bits {
        let (x, y) = (x + across, y + down);
        panel.rect(x, y, wide, 2, color);
        panel.veil(x, y, wide, 1, WHITE, 0.35);
        panel.veil(x, y + 2, wide, 1, 0, 0.5);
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

/// What was brought up, in a place that fills up from the left.
fn pile(
    panel: &mut Panel<'_>,
    sight: Sight<'_>,
    touch: &mut Touch,
    rect: [i32; 4],
    (item, state, glow): (ItemId, Bore, f32),
) {
    let Sight {
        goods,
        game,
        station,
        ..
    } = sight;
    let [x, y, w, h] = rect;
    let slot = &station.store.slots()[STASH];
    let count = slot.stack.map_or(0, |stack| stack.count);
    let most = slot.most.unwrap_or(count).max(1);
    panel.well(x, y, w, h, 0x15111c);
    let full = (w as f32 * (count as f32 / most as f32).min(1.0)).ceil() as i32;
    if let Some(item) = game.items.get(item) {
        let ground = goods.ground(&item.kind);
        panel.ground(rect, ground, x, 0.22);
        panel.ground([x, y, full, h], ground, x, 0.55);
    }
    if count > 0 {
        panel.veil(x + full - 1, y, 1, h, WHITE, 0.5);
        panel.veil(x, y, full, h, goods.color(item), glow * 0.5);
        if touch.take_up(rect, take(game, goods, station, item)) {
            panel.veil(x, y, w, h, WHITE, 0.15);
        }
    }
    panel.inset(x, y, w, h);
    let stuffed = state == Bore::Full;
    if stuffed {
        for [x, y, w, h] in [
            [x, y, w, 1],
            [x, y + h - 1, w, 1],
            [x, y, 1, h],
            [x + w - 1, y, 1, h],
        ] {
            panel.rect(x, y, w, h, RED);
        }
    }
    let bright = if count > 0 { 1.0 } else { 0.4 };
    panel.lit_sprite(goods.icon(item), x + 7, y + 12, bright);
    let (end, first, second) = (x + w - 7, y + 8, y + 23);
    let name = if count > 0 { CREAM } else { DIM };
    panel.text(x + 30, first, label(game, item), name);
    let sum = format!("{} of {}", goods.number(count), goods.number(most));
    let color = match count {
        _ if stuffed => RED,
        0 => DIM,
        _ => GOLD,
    };
    panel.text(x + 30, second, &sum, color);
    let worth = game.worth(item) * count;
    if worth > 0 {
        let sum = goods.number(worth);
        let number = panel.canvas().width(&sum);
        panel.text_to(end, first, &sum, GOLD);
        panel.sprite(goods.coin, end - number - 12, first);
    }
    if state == Bore::Digging
        && let Some(ahead) = Ahead::of(game, station)
    {
        panel.text_to(end, second, &ahead.text(), CREAM);
    }
}

/// What it takes to dig here at all.
fn hard(panel: &mut Panel<'_>, [x, y, w, h]: [i32; 4], topic: Option<&str>) {
    panel.well(x, y, w, h, 0x15111c);
    panel.veil(x, y, w, h, RED, 0.1);
    panel.inset(x, y, w, h);
    panel.lock(x + 11, y + 15, [0xb9c4d0, 0x7d889a, 0x4a5162]);
    let text = match topic {
        Some(topic) => format!("Study {topic} at the research station"),
        None => "It takes a better drill".to_owned(),
    };
    let lines = wrap(panel.canvas(), &text, w - 38);
    let top = y + (h - 14 * lines.len() as i32) / 2 + 2;
    for (row, line) in (0..).zip(&lines) {
        panel.text(x + 31, top + 14 * row, line, CREAM);
    }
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

    /// A game with a machine right by the robot, and so much coal in it. An auto
    /// drill stands on this ore.
    fn game(machine: Machine, ore: &str, coal: u64) -> SimRunner<Mine> {
        let mut runner = SimRunner::<Mine>::new(7).unwrap();
        let game = &mut runner.game;
        game.base.landing = 0;
        game.power = 0.1;
        let ore = game.tiles.find(ore);
        let node = game.nodes.iter().find(|node| Some(node.ore) == ore);
        let at = node.unwrap().seat();
        let mut station = Station::new(machine, at, &game.items, &game.recipes);
        let coal = Stack::new(game.items.find("coal").unwrap(), coal);
        station.store.put(&game.items, coal).unwrap();
        game.body.pos = station.middle() + DVec2::new(-2.0, 0.0);
        game.base.stations.push(station);
        runner
    }

    /// Leaves room for so many more in an auto drill.
    fn fill(game: &mut Mine, item: ItemId, room: u64) {
        let slots = game.base.stations[1].store.slots();
        let most = slots[STASH].most.unwrap();
        let tank = slots[TANK].most.unwrap() - game.base.stations[1].store.count(item);
        let tank = if game.items.find("coal") == Some(item) {
            tank
        } else {
            0
        };
        let stack = Stack::new(item, most + tank - room);
        let store = &mut game.base.stations[1].store;
        store.make(&game.items, stack).unwrap();
        // Coal went into the tank first.
        store.take_from(TANK, tank);
    }

    #[test]
    fn coal_lasts_as_long_as_the_windows_say() {
        for machine in [Machine::Rig, Machine::Post] {
            let mut runner = game(machine, "copper", 2);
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
    fn a_drill_goes_on_as_its_window_says() {
        for (ore, coal, room) in [
            ("copper", 9, 3),
            ("copper", 1, 90),
            ("iron", 2, 90),
            ("coal", 50, 6),
            ("coal", 2, 90),
        ] {
            let mut runner = game(Machine::Rig, ore, coal);
            let item = runner.game.items.find(ore).unwrap();
            fill(&mut runner.game, item, room);
            for _ in 0..70 {
                runner.step(&InputFrame::default()).unwrap();
            }
            let now = |game: &Mine| {
                let station = &game.base.stations[1];
                (game.bore(station), station.store.count(item))
            };
            let (_, before) = now(&runner.game);
            let ahead = Ahead::of(&runner.game, &runner.game.base.stations[1]);
            let mut ticks = 0;
            while now(&runner.game).0 == Bore::Digging {
                runner.step(&InputFrame::default()).unwrap();
                ticks += 1;
            }
            let (state, after) = now(&runner.game);
            match ahead.unwrap() {
                Ahead::Full(all) => {
                    assert_eq!(state, Bore::Full, "{ore}");
                    let off = all.abs_diff(ticks);
                    assert!(off <= 1 || ore == "coal" && off < 300, "{ore}: {off}");
                }
                Ahead::Cold(pieces) => {
                    assert_eq!((state, after - before), (Bore::Cold, pieces), "{ore}");
                }
            }
        }
    }

    #[test]
    fn a_drill_that_is_too_weak_names_what_helps() {
        let mut runner = game(Machine::Rig, "crystal", 2);
        let game = &mut runner.game;
        let [crystal, iron] = ["crystal", "iron"].map(|ore| game.tiles.find(ore).unwrap());
        assert!(soft(game, iron) && !soft(game, crystal));
        assert_eq!(game.bore(&game.base.stations[1]), Bore::Hard);
        let topic = better(game, crystal).unwrap().to_owned();
        let index = game.topics.iter().position(|t| t.label == topic).unwrap();
        assert!(matches!(game.topics[index].gives, Gift::Rigs { .. }));
        game.studied[index] = true;
        assert_eq!(better(game, crystal), None);
    }

    #[test]
    fn times_and_rates_read_well() {
        for (ticks, text) in [
            (59 * 60, "59 s"),
            (99 * 60, "99 s"),
            (170 * 60, "3 min"),
            (185 * 60, "4 min"),
            (45 * 3600, "45 min"),
        ] {
            assert_eq!(about(ticks), text);
        }
        for (ticks, text) in [
            (818, "4.4 a minute"),
            (240, "15 a minute"),
            (3600, "1.0 a minute"),
        ] {
            assert_eq!(rate(ticks), text);
        }
    }
}
