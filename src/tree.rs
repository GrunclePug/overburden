//! The research station's window: a tree of topics that grows down through the
//! ground, and a card for the one that is picked.

use std::ops::Range;

use oxel_2d::{Art, ArtError, SpriteId};
use oxel_core::libm;
use oxel_inventory::ItemId;

use overburden::base::Order;
use overburden::game::{Act, Mine};
use overburden::research::{Branch, Standing, Topic};

use crate::hud::ease;
use crate::options::{short, tight};
use crate::panel::{CREAM, GOLD, Panel, RED, WHITE, ink, over};
use crate::stock::{Goods, label};
use crate::widgets::{DIM, Press, wrap, wrap_even};
use crate::windows::{Sight, Touch, count_of};

/// The most room it takes.
pub const SIZE: [i32; 2] = [720, 440];

/// How far down the window's parts begin, how far they are from its sides, and
/// from each other.
const TOP: i32 = 35;
const EDGE: i32 = 10;
const GAP: i32 = 8;
/// How narrow and how wide the card gets.
const CARD: [i32; 2] = [132, 158];
/// The strip with the sky, where the tree begins.
const SKY: i32 = 27;
/// The room at the left for what a row takes.
const SIDE: i32 = 28;
/// How wide and tall a topic's tile is, and its picture.
const TILE: i32 = 28;
const ICON: i32 = 20;
/// How short and how tall a row gets.
const ROW: [i32; 2] = [42, 64];
/// The farthest that two places in a row are apart, and the room at both ends.
const STEP: i32 = 42;
const RIM: i32 = 9;
/// The room for a list's scrollbar.
const BAR: i32 = 7;
/// How tall the card's head is, a line of its text and its button.
const HEAD: i32 = 36;
const LINE: i32 = 13;
const BUTTON: i32 = 23;
/// How far the card's text is from its sides, and the topic's name from the left.
const PAD: i32 = 6;
const NAME: i32 = TILE + 10;
/// How tall something that a topic takes is on the card.
const COST: i32 = 21;
/// And how close they get where there is less room.
const CLOSE: i32 = 18;
/// Where its text begins, and the gap between two columns of them.
const TEXT: i32 = 19;
const APART: i32 = 4;

/// Ticks after which a new topic's light runs down to the next one, and gets
/// there.
const FLOW: u32 = 14;
const THERE: u32 = 40;
/// Ticks after which that one is lit, and all is at rest again.
const LIT: u32 = 54;
const NEWS: u32 = 72;
/// Ticks the frame around the picked topic takes to get to another.
const MOVE: f32 = 7.0;

/// Enough of something.
const DONE: u32 = 0x9dff8a;
/// What can be studied now.
const CYAN: u32 = 0x6cecff;
/// Text that can wait, on the card.
const SOFT: u32 = 0xd3cad8;

/// Light, middle and dark shades of a tile's frame.
type Shades = [u32; 3];
const KNOWN: Shades = [0xfff3b0, GOLD, 0xc98a1e];
const READY: Shades = [0xd6fbff, CYAN, 0x2fa9cf];
const OPEN: Shades = [0xb4cbdd, 0x7b96b0, 0x4d637b];
const SHUT: Shades = [0x4f4a5a, 0x3a3644, 0x2b2833];
/// And of a root that has no light yet.
const BARK: Shades = [0x8a6a4c, 0x6b4e36, 0x1f1510];

/// Where the window's parts go.
#[derive(Clone, Debug, PartialEq)]
struct Layout {
    /// The ground with the tree in it.
    tree: [i32; 4],
    card: [i32; 4],
    /// The rows that show, and how tall they are.
    rows: Range<usize>,
    tall: i32,
    /// How many there are.
    all: usize,
    /// The middle of the first place in a row, and how far it is to the next.
    left: i32,
    step: i32,
}

impl Layout {
    /// For so many rows, of which `first` is at the top if there is no room for
    /// all of them, with places up to `last`.
    fn of([x, y, w, h]: [i32; 4], all: usize, last: u32, first: usize) -> Self {
        let (wide, tall) = (w - 2 * EDGE, h - TOP - EDGE);
        let card = (wide * 41 / 100).clamp(CARD[0], CARD[1]);
        let most = ((tall - SKY) / ROW[0]).max(1) as usize;
        let shown = most.min(all.max(1));
        let first = first.min(all.saturating_sub(shown));
        let bar = if all > shown { BAR } else { 0 };
        let tree = [x + EDGE, y + TOP, wide - card - GAP - bar, tall];
        let (last, room) = (last.max(1) as i32, tree[2] - SIDE - TILE - 2 * RIM);
        let step = (room / last).min(STEP);
        Self {
            tree,
            card: [x + w - EDGE - card, y + TOP, card, tall],
            rows: first..all.min(first + shown),
            tall: ((tall - SKY) / shown as i32).min(ROW[1]),
            all,
            left: tree[0] + SIDE + RIM + TILE / 2 + (room - last * step) / 2,
            step,
        }
    }

    /// Where the ground begins.
    fn ground(&self) -> i32 {
        self.tree[1] + SKY
    }

    /// The top of a row. Those that don't show are above or below the tree.
    fn row(&self, row: usize) -> i32 {
        self.ground() + (row as i32 - self.rows.start as i32) * self.tall
    }

    /// The middle of a topic's tile, from the left.
    fn middle(&self, topic: &Topic) -> i32 {
        self.left + topic.at as i32 * self.step
    }

    /// The top left corner of a topic's tile.
    fn tile(&self, topic: &Topic) -> [i32; 2] {
        // A little lower than the middle of its row, for the line above it.
        let top = self.row(topic.row) + (self.tall - TILE) / 2 + 2;
        [self.middle(topic) - TILE / 2, top]
    }

    fn shows(&self, topic: &Topic) -> bool {
        self.rows.contains(&topic.row)
    }

    /// The root that leads down to a topic from one above it or, without one, from
    /// the grass: every place on its way. It goes straight down and turns to the
    /// topic between the last two rows.
    fn root(&self, above: Option<&Topic>, topic: &Topic) -> Vec<[i32; 2]> {
        let [x, to] = [self.middle(topic), self.tile(topic)[1]];
        let Some(above) = above else {
            return (self.ground() + 3..to).map(|y| [x, y]).collect();
        };
        let (from, start) = (self.middle(above), self.tile(above)[1] + TILE);
        let turn = to - (self.tall - TILE);
        let mut way: Vec<_> = (start..turn).map(|y| [from, y]).collect();
        let (wide, high) = ((x - from) as f32, (to - turn) as f32);
        let steps = 2 * (to - turn).max((x - from).abs());
        for i in 0..steps {
            let part = i as f32 / steps as f32;
            let rest = 1.0 - part;
            // A curve that leaves and arrives straight down.
            let (near, far) = (3.0 * rest * rest * part, 3.0 * rest * part * part);
            let end = part * part * part;
            let across = wide * (far + end);
            let down = high * (near * 0.85 + far * 0.15 + end);
            let next = [from + across.round() as i32, turn + down.round() as i32];
            if way.last() != Some(&next) {
                way.push(next);
            }
        }
        way
    }

    /// Whether a place is in the ground that shows.
    fn holds(&self, y: i32) -> bool {
        let [_, top, _, h] = self.tree;
        (top..top + h).contains(&y)
    }
}

/// The tree, and what moves in it.
pub struct Tree {
    /// A picture for every topic, in the order of [`Mine::topics`].
    icons: Vec<SpriteId>,
    /// What stands on the ground above each branch.
    signs: [SpriteId; 4],
    eyes: SpriteId,
    /// Ticks since each topic is known, up to [`NEWS`].
    known: Vec<Option<u32>>,
    /// The topic picked before, the one picked now, and ticks since then.
    picked: (usize, usize, u32),
    age: u32,
}

impl Tree {
    pub fn new(art: &Art, game: &Mine) -> Result<Self, ArtError> {
        let icons = game.topics.iter();
        let icons = icons.map(|topic| art.sprite(&format!("topic_{}", topic.name)));
        let sign = |branch| match branch {
            Branch::Robot => art.sprite("robot_a"),
            Branch::Power => art.sprite("icon_post"),
            Branch::Machines => art.sprite("icon_rig"),
            Branch::Processing => art.sprite("furnace"),
        };
        let [robot, power, machines, processing] = Branch::ALL.map(sign);
        Ok(Self {
            icons: icons.collect::<Result<_, _>>()?,
            signs: [robot?, power?, machines?, processing?],
            eyes: art.sprite("eyes")?,
            known: Vec::new(),
            picked: (0, 0, u32::MAX),
            age: 0,
        })
    }

    /// Shows a station that was opened just now, with nothing on the move.
    pub fn open(&mut self, game: &Mine) {
        let known = game.studied.iter();
        self.known = known.map(|&known| known.then_some(NEWS)).collect();
        let picked = game.base.desk.map_or(0, |desk| desk.plan);
        self.picked = (picked, picked, u32::MAX);
        self.age = 0;
    }

    /// Follows the game while the window is open, once after every tick.
    pub fn tick(&mut self, game: &Mine) {
        self.age = self.age.saturating_add(1);
        for (since, &known) in self.known.iter_mut().zip(&game.studied) {
            *since = known.then(|| since.map_or(0, |ticks| (ticks + 1).min(NEWS)));
        }
        let now = game.base.desk.map_or(0, |desk| desk.plan);
        self.picked = match self.picked {
            (from, to, ticks) if to == now => (from, to, ticks.saturating_add(1)),
            (_, to, _) => (to, now, 0),
        };
    }

    /// From 0 to 1 and back, over and over.
    fn beat(&self) -> f32 {
        libm::sinf(self.age as f32 * 0.09) * 0.5 + 0.5
    }

    /// Ticks since a topic is known, if that is news.
    fn news(&self, topic: usize) -> Option<u32> {
        let since = self.known.get(topic).copied().flatten();
        since.filter(|&ticks| ticks < NEWS)
    }

    /// How far a topic's light has run down to the next one after `from` ticks
    /// and until `to`, from 0 to 1.
    fn run(&self, topic: Option<usize>, [from, to]: [u32; 2]) -> f32 {
        let Some(topic) = topic else {
            return 1.0;
        };
        let since = self.known.get(topic).copied().flatten();
        since.map_or(0.0, |ticks| {
            ease(ticks.saturating_sub(from) as f32 / (to - from) as f32)
        })
    }

    /// Draws the window. `first` is the row at the top if they don't all fit.
    /// Returns where the wheel moves them then, and how many don't show.
    pub fn draw(
        &self,
        panel: &mut Panel<'_>,
        sight: Sight<'_>,
        touch: &mut Touch,
        rect: [i32; 4],
        first: usize,
    ) -> Option<([i32; 4], usize)> {
        let game = sight.game;
        let all = game.topics.last().map_or(0, |topic| topic.row + 1);
        let last = game.topics.iter().map(|topic| topic.at).max();
        let layout = Layout::of(rect, all, last.unwrap_or(0), first);
        let [x, y, w, h] = layout.tree;
        panel.well(x, y, w, h, 0x0d0a12);
        self.ground(panel, sight, touch, &layout);
        self.roots(panel, game, &layout);
        for (i, topic) in game.topics.iter().enumerate() {
            if layout.shows(topic) {
                self.tile(panel, sight, touch, i, layout.tile(topic));
            }
        }
        self.frame(panel, game, &layout);
        for (i, topic) in game.topics.iter().enumerate() {
            if let Some(ticks) = self.news(i).filter(|_| layout.shows(topic)) {
                burst(panel, layout.tile(topic), ticks);
            }
        }
        panel.inset(x, y, w, h);
        self.card(panel, sight, touch, layout.card);
        let hidden = all - layout.rows.len();
        if hidden == 0 {
            return None;
        }
        let bar = [x + w + 3, y, h];
        panel.scrollbar(bar, layout.rows.start, layout.rows.len(), all);
        Some((layout.tree, hidden))
    }

    /// The sky, and the ground of every row with what it takes.
    fn ground(&self, panel: &mut Panel<'_>, sight: Sight<'_>, touch: &mut Touch, layout: &Layout) {
        let Sight { goods, game, .. } = sight;
        let [x, y, w, h] = layout.tree;
        let ground = layout.ground();
        let layer = |row: usize| {
            let topic = game.topics.iter().find(|topic| topic.row == row);
            topic.map_or(0, |topic| topic.layer)
        };
        let bright = |layer: usize| match (reached(game, layer), layer) {
            (true, 0) => 0.72,
            (true, _) => 0.62,
            (false, _) => 0.26,
        };
        let mut layers: Vec<_> = (layout.rows.clone())
            .map(|row| {
                let layer = layer(row);
                (goods.grounds[layer], layout.tall, bright(layer))
            })
            .collect();
        // The last one goes on to the end.
        let rest = h - SKY - layout.tall * layers.len() as i32;
        if let Some(last) = layers.last_mut() {
            last.1 += rest;
        }
        let top = layout.rows.start == 0;
        if top {
            let sky = [0x4a8cde, 0x6ea6e4, 0x92c1ea, 0xb4d9f1];
            for (i, color) in (0..).zip(sky) {
                let (from, to) = (SKY * i / 4, SKY * (i + 1) / 4);
                panel.rect(x, y + from, w, to - from, color);
            }
            panel.layers([x, ground, w], &layers);
            panel.veil(x, ground, SIDE - 2, h - SKY, 0, 0.2);
            panel.turf(x, ground, w);
            self.signs(panel, game, touch, layout);
        } else {
            let above = layer(layout.rows.start - 1);
            layers.insert(0, (goods.grounds[above], SKY, bright(above)));
            panel.layers([x, y, w], &layers);
            panel.veil(x, y, SIDE - 2, h, 0, 0.2);
        }
        for row in layout.rows.clone() {
            let Some(topic) = game.topics.iter().find(|topic| topic.row == row) else {
                continue;
            };
            let Some(&(item, count)) = topic.takes.first() else {
                continue;
            };
            let seen = reached(game, topic.layer);
            let top = layout.row(row) + (layout.tall - 28) / 2 + 1;
            let light = if seen { 1.0 } else { 0.4 };
            panel.lit_sprite(goods.icon(item), x + (SIDE - 2 - 16) / 2, top, light);
            let color = if seen { CREAM } else { 0x7d7486 };
            let count = goods.number(count);
            panel.text_mid(x + SIDE / 2 - 1, top + 18, &count, color);
            if touch.hand.over([x, layout.row(row), SIDE, layout.tall]) {
                let name = label(game, item);
                let text = if seen {
                    format!("Everything here takes {}", count_of(&count, name))
                } else {
                    format!("{name} starts at {} m", game.strata[topic.layer].from)
                };
                touch.hint = Some((text, false));
            }
        }
    }

    /// What the branches are about, on the grass above them.
    fn signs(&self, panel: &mut Panel<'_>, game: &Mine, touch: &mut Touch, layout: &Layout) {
        let ground = layout.ground();
        for (branch, sign) in Branch::ALL.into_iter().zip(self.signs) {
            let mut first = game.topics.iter();
            let Some(first) = first.find(|topic| topic.row == 0 && topic.branch == branch) else {
                continue;
            };
            let middle = layout.middle(first);
            let [w, h] = match branch {
                Branch::Robot => [14, 20],
                Branch::Power | Branch::Machines => [16, 16],
                Branch::Processing => [24, 24],
            };
            let at = [middle - w / 2, ground + 2 - h];
            panel.veil(at[0], ground + 1, w, 2, 0, 0.3);
            panel.sprite(sign, at[0], at[1]);
            if branch == Branch::Robot {
                panel.sprite(self.eyes, at[0] + 4, at[1] + 6);
            }
            let near = [middle - TILE / 2, layout.tree[1], TILE, SKY];
            if touch.hand.over(near) {
                touch.hint = Some((branch.label().to_owned(), false));
            }
        }
    }

    /// The roots that lead down to the topics, lit once what is above them is
    /// known.
    fn roots(&self, panel: &mut Panel<'_>, game: &Mine, layout: &Layout) {
        let mut roots = Vec::new();
        for (index, topic) in game.topics.iter().enumerate() {
            let from = topic.after.iter().map(|&above| Some(above));
            for above in from.chain(topic.after.is_empty().then_some(None)) {
                let way = layout.root(above.map(|above| &game.topics[above]), topic);
                roots.push((index, self.run(above, [FLOW, THERE]), way));
            }
        }
        // One layer after the other, so that they grow together where they meet.
        for (.., way) in &roots {
            for &[x, y] in way.iter().filter(|at| layout.holds(at[1])) {
                panel.rect(x - 2, y - 1, 5, 3, BARK[2]);
            }
        }
        for (.., way) in &roots {
            for &[x, y] in way.iter().filter(|at| layout.holds(at[1])) {
                panel.rect(x - 1, y, 3, 1, BARK[1]);
                panel.rect(x - 1, y, 1, 1, BARK[0]);
            }
        }
        for (index, share, way) in &roots {
            let lit = (way.len() as f32 * share).round() as usize;
            hairs(panel, layout, way, *index, lit);
            for &[x, y] in way[..lit].iter().filter(|at| layout.holds(at[1])) {
                panel.rect(x - 1, y, 3, 1, KNOWN[1]);
                panel.rect(x - 1, y, 1, 1, KNOWN[0]);
            }
        }
        for (index, share, way) in &roots {
            let at = |part: f32| way.get((way.len() as f32 * part) as usize);
            if (0.01..0.99).contains(share) {
                // The light on its way.
                if let Some(&[x, y]) = at(*share).filter(|at| layout.holds(at[1])) {
                    panel.round([x - 4, y - 4, 9, 9], 3, over(0xfff3b0, 0.5));
                    panel.rect(x - 1, y - 2, 3, 5, WHITE);
                }
            } else if *share > 0.99 && game.can_study(*index) {
                // It keeps coming down to what can be studied.
                let part = (self.age % 84) as f32 / 40.0;
                if let Some(&[x, y]) = at(part).filter(|at| layout.holds(at[1])) {
                    panel.veil(x - 3, y - 2, 7, 5, CYAN, 0.5);
                    panel.rect(x - 1, y - 1, 3, 3, WHITE);
                }
            }
        }
    }

    /// A topic.
    fn tile(
        &self,
        panel: &mut Panel<'_>,
        sight: Sight<'_>,
        touch: &mut Touch,
        index: usize,
        [x, y]: [i32; 2],
    ) {
        let Sight {
            goods, game, desk, ..
        } = sight;
        let topic = &game.topics[index];
        let rect = [x - 2, y - 2, TILE + 4, TILE + 4];
        let near = if desk.plan == index {
            touch.hand.over(rect)
        } else {
            touch.press(rect, Order::Pick(index))
        };
        if near {
            touch.hint = Some((topic.label.clone(), false));
        }
        // It opens when the light from above gets there.
        let above = topic.after.iter();
        let woken = above
            .clone()
            .map(|&above| self.run(Some(above), [THERE, LIT]));
        let woken = woken.fold(1.0, f32::min);
        self.plaque(panel, game, index, [x, y], woken);
        let flash = self
            .news(index)
            .map_or(0.0, |ticks| 1.0 - ticks as f32 / 16.0);
        let fresh = above.filter_map(|&above| self.news(above)).min();
        let wake = fresh.filter(|&ticks| ticks >= THERE);
        let wake = wake.map_or(0.0, |ticks| 1.0 - (ticks - THERE) as f32 / 18.0);
        // Some players would rather not have flashes.
        let strong = if goods.options.jolts { 1.0 } else { 0.25 };
        let light = (flash.max(wake * 0.6) * strong).max(if near { 0.16 } else { 0.0 });
        if light > 0.0 {
            panel.veil(x + 1, y + 1, TILE - 2, TILE - 2, WHITE, light);
        }
        if self
            .known
            .get(index)
            .copied()
            .flatten()
            .is_some_and(|t| t >= 8)
        {
            tick(panel, [x + TILE - 8, y + TILE - 8], 1);
        }
    }

    /// A topic's picture in its frame. `woken` is how far it has opened, from
    /// 0 to 1.
    fn plaque(
        &self,
        panel: &mut Panel<'_>,
        game: &Mine,
        index: usize,
        [x, y]: [i32; 2],
        woken: f32,
    ) {
        let ready = game.can_study(index);
        let (shades, hole, light) = match game.standing(index) {
            Standing::Known => (KNOWN, 0x4a3a30, 1.0),
            Standing::Open if woken > 0.5 && ready => (READY, 0x1d3a48, 1.0),
            Standing::Open if woken > 0.5 => (OPEN, 0x232634, 0.8),
            _ => (SHUT, 0x15111c, 0.26),
        };
        if ready && woken > 0.5 {
            let glow = 0.2 + 0.4 * self.beat();
            let side = TILE + 4;
            panel.round([x - 2, y - 2, side, side], 4, over(CYAN, glow));
        }
        panel.round([x - 1, y, TILE + 2, TILE + 2], 3, over(0, 0.4));
        let [bright, mid, dark] = shades;
        let outline = panel.outline();
        panel.round([x, y, TILE, TILE], 2, ink(outline));
        panel.round([x + 1, y + 1, TILE - 2, TILE - 2], 1, ink(mid));
        panel.rect(x + 2, y + 1, TILE - 4, 1, bright);
        panel.rect(x + 1, y + 2, 1, TILE - 4, bright);
        panel.rect(x + 2, y + TILE - 2, TILE - 4, 1, dark);
        panel.rect(x + TILE - 2, y + 2, 1, TILE - 4, dark);
        let (at, side) = ([x + 3, y + 3], TILE - 6);
        panel.rect(at[0], at[1], side, side, hole);
        panel.inset(at[0], at[1], side, side);
        let to = (TILE - ICON) / 2;
        panel.lit_sprite(self.icons[index], x + to, y + to, light);
    }

    /// The frame around the picked topic. It glides from one to the next.
    fn frame(&self, panel: &mut Panel<'_>, game: &Mine, layout: &Layout) {
        let (from, to, ticks) = self.picked;
        let (Some(from), Some(to)) = (game.topics.get(from), game.topics.get(to)) else {
            return;
        };
        if !layout.shows(to) {
            return;
        }
        let part = ease((ticks.saturating_add(1)) as f32 / MOVE);
        let part = if layout.shows(from) { part } else { 1.0 };
        let (from, to) = (layout.tile(from), layout.tile(to));
        let along = |i: usize| from[i] + ((to[i] - from[i]) as f32 * part).round() as i32;
        let far = 3 + (self.beat() * 1.4) as i32;
        let (x, y, side) = (along(0) - far, along(1) - far, TILE + 2 * far);
        const LONG: i32 = 8;
        for (grow, color) in [(1, 0x17111a), (0, WHITE)] {
            for (left, top) in [(true, true), (false, true), (true, false), (false, false)] {
                let across = if left { x } else { x + side - LONG };
                let down = if top { y } else { y + side - 2 };
                let around = |x, y, w, h| [x - grow, y - grow, w + 2 * grow, h + 2 * grow];
                let [a, b, c, d] = around(across, down, LONG, 2);
                panel.rect(a, b, c, d, color);
                let across = if left { x } else { x + side - 2 };
                let down = if top { y } else { y + side - LONG };
                let [a, b, c, d] = around(across, down, 2, LONG);
                panel.rect(a, b, c, d, color);
            }
        }
    }

    /// The picked topic: what it is, what it takes, and the button.
    fn card(
        &self,
        panel: &mut Panel<'_>,
        sight: Sight<'_>,
        touch: &mut Touch,
        [x, y, w, h]: [i32; 4],
    ) {
        let Sight {
            goods, game, desk, ..
        } = sight;
        let Some(topic) = game.topics.get(desk.plan) else {
            return;
        };
        let index = desk.plan;
        let standing = game.standing(index);
        panel.well(x, y, w, h, 0x191520);
        let seen = reached(game, topic.layer);
        let bright = if seen { 0.62 } else { 0.3 };
        panel.ground([x, y, w, HEAD], goods.grounds[topic.layer], y, bright);
        panel.rect(x, y + HEAD, w, 1, 0x0d0a12);
        panel.veil(x, y + HEAD + 1, w, 2, 0, 0.3);
        panel.inset(x, y, w, h);
        self.plaque(panel, game, index, [x + 4, y + 4], 1.0);
        let (left, wide) = (x + NAME, w - NAME - 4);
        let name = wrap(panel.canvas(), &topic.label, wide);
        let mut lines = name.iter().map(|line| (&**line, CREAM)).collect::<Vec<_>>();
        if let [_] = lines[..] {
            // There is room for what it is about.
            lines.push((topic.branch.label(), 0xd9c7ae));
        }
        for (i, (line, color)) in (0..).zip(lines) {
            panel.text(left, y + 6 + i * LINE, line, color);
        }

        let wide = |line: &str| panel.canvas().width(line);
        let about = wrap_even(wide, &topic.about, w - 2 * PAD);
        let mut top = y + HEAD + 7;
        for line in &about {
            panel.text(x + PAD, top, line, SOFT);
            top += LINE;
        }
        let button = y + h - BUTTON - 5;
        let place = [x + 5, button, w - 10];
        if standing == Standing::Known {
            self.done(panel, index, [x, top, w, button - top]);
            panel.press(place, "Known", None, &[], Press::Off, false);
        } else {
            let (note, color) = note(game, goods, index);
            let note = wrap_even(|line| panel.canvas().width(line), &note, w - 2 * PAD);
            // In the middle of the room for two lines.
            let first = button - 5 - LINE - LINE * note.len() as i32 / 2;
            let rect = [x + 1, button - 8 - 2 * LINE, w - 2, 2 * LINE + 6];
            let near = match standing {
                Standing::After(other) => touch.press(rect, Order::Pick(other)),
                _ => false,
            };
            if near {
                panel.veil(rect[0], rect[1], rect[2], rect[3], WHITE, 0.08);
            }
            for (i, line) in (0..).zip(&note) {
                panel.text_mid(x + w / 2, first + i * LINE, line, color);
            }
            costs(panel, sight, touch, topic, room([x, y, w, h], about.len()));
            let order = Order::Study(index);
            let ready = game.can_study(index);
            let near = ready && touch.press([place[0], place[1], place[2], BUTTON], order);
            let press = if ready { Press::Main } else { Press::Off };
            let key = goods.key(Act::Use);
            panel.press(place, "Study", key.as_deref(), &[], press, near);
        }
        let fresh = self.news(index).filter(|&ticks| ticks < 20);
        if let Some(ticks) = fresh.filter(|_| goods.options.jolts) {
            let light = 0.8 - ticks as f32 / 25.0;
            panel.veil(x, y, w, HEAD, 0xfff3b0, light);
        }
    }

    /// The card's lower part for a topic that is known.
    fn done(&self, panel: &mut Panel<'_>, index: usize, [x, y, w, h]: [i32; 4]) {
        const HALF: i32 = 16;
        let (middle, line) = (x + w / 2, y + h / 2);
        let since = self.known.get(index).copied().flatten().unwrap_or(NEWS);
        let around = |by: i32| {
            let side = 2 * (HALF + by);
            [middle - HALF - by, line - HALF - by, side, side]
        };
        let glow = 0.22 + 0.16 * self.beat();
        panel.round(around(4), 5, over(GOLD, glow));
        let outline = panel.outline();
        panel.round(around(2), 4, ink(outline));
        panel.round(around(1), 3, ink(GOLD));
        panel.rect(
            middle - HALF + 2,
            line - HALF - 1,
            2 * HALF - 4,
            1,
            KNOWN[0],
        );
        panel.rect(middle - HALF + 2, line + HALF, 2 * HALF - 4, 1, KNOWN[2]);
        panel.round(around(-1), 2, ink(0x3a3040));
        // The tick lands from above.
        let drop = ((1.0 - ease(since as f32 / 12.0)) * -12.0).round() as i32;
        tick(panel, [middle - 11, line - 9 + drop], 3);
        glints(panel, [middle, line], 27, self.age);
    }
}

/// The fine roots beside a root of which this much is lit. They keep clear of
/// its ends.
fn hairs(panel: &mut Panel<'_>, layout: &Layout, way: &[[i32; 2]], index: usize, lit: usize) {
    const EACH: usize = 13;
    for i in (6 + index * 5 % EACH..way.len().saturating_sub(7)).step_by(EACH) {
        let [x, y] = way[i];
        // Only where it goes straight down.
        if way[i - 4][0] != x || way[i + 4][0] != x || !layout.holds(y + 4) || !layout.holds(y) {
            continue;
        }
        let out = if (i / EACH + index).is_multiple_of(2) {
            1
        } else {
            -1
        };
        let color = if i < lit { KNOWN[2] } else { BARK[1] };
        let long = 2 + (i * 7 + index) as i32 % 3;
        for (far, dark) in (0..=long)
            .map(|far| (far, true))
            .chain((0..long).map(|far| (far, false)))
        {
            let at = [x + out * (2 + far), y + far * 3 / 4];
            if dark {
                panel.rect(at[0], at[1] + 1, 1, 1, BARK[2]);
            } else {
                panel.rect(at[0], at[1], 1, 1, color);
            }
        }
    }
}

/// Whether the robot has been as deep as a layer.
fn reached(game: &Mine, layer: usize) -> bool {
    game.deepest >= game.strata[layer].from
}

/// The room on a card for what its topic takes: between so many lines about it
/// and a note of two lines.
fn room([x, y, w, h]: [i32; 4], lines: usize) -> [i32; 4] {
    let top = HEAD + 7 + LINE * lines as i32;
    let end = h - BUTTON - 10 - 2 * LINE;
    [x + PAD, y + top, w - 2 * PAD, end - top]
}

/// What a topic takes, in one column or in two if that is too tall.
fn costs(
    panel: &mut Panel<'_>,
    sight: Sight<'_>,
    touch: &mut Touch,
    topic: &Topic,
    [x, y, w, h]: [i32; 4],
) {
    let Sight { goods, game, .. } = sight;
    let items = topic.takes.iter().map(|&(item, need)| (Some(item), need));
    let coins = (topic.coins > 0).then_some((None, topic.coins));
    let all: Vec<_> = items.chain(coins).collect();
    let long = |&(item, need): &(ItemId, u64)| {
        let need = goods.number(need);
        let wide = |text: &str| panel.canvas().width(text);
        named(wide, label(game, item), &need)
    };
    let long = topic.takes.iter().map(long).max().unwrap_or(0);
    let across = columns(all.len(), h, long <= w);
    let down = all.len().div_ceil(across) as i32;
    // They end at the same place whatever the topic, so that they don't jump.
    let each = (h / down.max(1)).clamp(CLOSE, COST);
    let spare = h - down * each;
    let first = y + spare - (spare / 2).clamp(0, 4);
    let wide = (w - APART * (across as i32 - 1)) / across as i32;
    for (i, (item, need)) in all.into_iter().enumerate() {
        let left = x + (i % across) as i32 * (wide + APART);
        let top = first + (i / across) as i32 * each;
        cost(panel, sight, [left, top, wide], (item, need), across == 1);
        if touch.hand.over([left, top - 2, wide, each]) {
            let (text, enough) = match item {
                Some(item) => {
                    let (with, all) = (game.hold.count(item), game.supply(item));
                    let [here, there] = [with, all - with].map(|count| goods.number(count));
                    let name = label(game, item);
                    let text = format!("{name}: {here} with you, {there} in storage");
                    (text, all >= need)
                }
                None => {
                    let text = format!("You have {} coins", goods.number(game.money));
                    (text, game.money >= need)
                }
            };
            touch.hint = Some((text, !enough));
        }
    }
}

/// How many columns so many costs need to fit into a height. There is only one
/// if their names fit.
fn columns(costs: usize, tall: i32, names: bool) -> usize {
    if names && costs as i32 * CLOSE <= tall {
        1
    } else {
        2
    }
}

/// How wide a cost with its name gets, however many there are.
fn named(wide: impl Fn(&str) -> i32, name: &str, need: &str) -> i32 {
    TEXT + wide(name) + 6 + wide(&format!("999/{need}"))
}

/// One thing that a topic takes, and how much of it there is. `None` stands for
/// coins.
fn cost(
    panel: &mut Panel<'_>,
    sight: Sight<'_>,
    [x, y, w]: [i32; 3],
    (item, need): (Option<ItemId>, u64),
    named: bool,
) {
    let Sight { goods, game, .. } = sight;
    let have = item.map_or(game.money, |item| game.supply(item));
    // Without a name it stands closer to the picture.
    let left = x + if named { TEXT } else { TEXT - 2 };
    let number = format!("/{}", goods.number(need));
    let (name, color) = match item {
        Some(item) => {
            panel.sprite(goods.icon(item), x, y - 1);
            (label(game, item), goods.color(item))
        }
        None => {
            panel.sprite(goods.coin, x + 4, y + 2);
            ("Coins", GOLD)
        }
    };
    if named {
        panel.text(left, y + 1, name, CREAM);
    }
    // Numbers end at the right, or follow the picture where there is no name.
    let (enough, after) = if have >= need {
        (DONE, DONE)
    } else {
        (RED, DIM)
    };
    let wide = |panel: &Panel<'_>, text: &str| panel.canvas().width(text);
    let room = w - 6 - (left - x) - wide(panel, &number);
    let room = room - if named { wide(panel, name) } else { -6 };
    let shown = short(have);
    let shown = if wide(panel, &shown) > room {
        tight(have)
    } else {
        shown
    };
    let (first, second) = (wide(panel, &shown), wide(panel, &number));
    let at = if named { x + w - first - second } else { left };
    panel.text(at, y + 1, &shown, enough);
    panel.text(at + first, y + 1, &number, after);
    let bar = x + w - left;
    let share = (have as f64 / need.max(1) as f64).min(1.0);
    let full = (f64::from(bar) * share).round() as i32;
    panel.well(left, y + 14, bar, 3, 0x0d0a12);
    panel.rect(left, y + 14, full, 3, color);
    panel.veil(left, y + 14, full, 1, WHITE, 0.35);
}

/// What to say about a topic that isn't known.
fn note(game: &Mine, goods: &Goods, index: usize) -> (String, u32) {
    let topic = &game.topics[index];
    if let Standing::After(other) = game.standing(index) {
        return (format!("Needs {} first", game.topics[other].label), GOLD);
    }
    let short = topic.takes.iter().find_map(|&(item, need)| {
        let more = need.saturating_sub(game.supply(item));
        (more > 0).then_some((item, more))
    });
    if let Some((item, more)) = short {
        let more = format!("{} more", goods.number(more));
        (format!("Needs {}", count_of(&more, label(game, item))), RED)
    } else if game.money < topic.coins {
        let more = goods.number(topic.coins - game.money);
        (format!("Needs {more} more coins"), RED)
    } else {
        ("It uses the hold and storage".to_owned(), DIM)
    }
}

/// A tick with its top left corner at a place, so many pixels to each of its
/// own.
fn tick(panel: &mut Panel<'_>, [x, y]: [i32; 2], size: i32) {
    /// How far down it is from one column to the next.
    const DOWN: [i32; 7] = [2, 3, 4, 3, 2, 1, 0];
    for (grow, tall, color) in [(1, 2, 0x14240f), (0, 2, 0x4cb84e), (0, 1, DONE)] {
        for (across, down) in (0..).zip(DOWN) {
            let at = [x + across * size - grow, y + down * size - grow];
            let side = [size + 2 * grow, tall * size + 2 * grow];
            panel.rect(at[0], at[1], side[0], side[1], color);
        }
    }
}

/// What a tile throws out when its topic becomes known.
fn burst(panel: &mut Panel<'_>, [x, y]: [i32; 2], ticks: u32) {
    const WAYS: [(f32, f32, f32); 12] = [
        (0.0, -1.0, 1.0),
        (0.6, -0.9, 0.8),
        (1.0, -0.4, 1.0),
        (1.0, 0.2, 0.7),
        (0.8, 0.8, 0.95),
        (0.3, 1.0, 0.75),
        (-0.3, 0.9, 1.0),
        (-0.8, 0.8, 0.7),
        (-1.0, 0.3, 0.95),
        (-1.0, -0.3, 0.75),
        (-0.7, -0.8, 1.0),
        (-0.3, -1.0, 0.7),
    ];
    let part = ticks as f32 / 26.0;
    if part >= 1.0 {
        return;
    }
    let out = 1.0 - (1.0 - part) * (1.0 - part);
    let far = (out * 10.0).round() as i32;
    let side = TILE + 2 * far;
    let light = (1.0 - part) * 0.9;
    for [a, b, c, d] in [
        [x - far + 2, y - far, side - 4, 2],
        [x - far + 2, y + TILE + far - 2, side - 4, 2],
        [x - far, y - far + 2, 2, side - 4],
        [x + TILE + far - 2, y - far + 2, 2, side - 4],
    ] {
        panel.veil(a, b, c, d, 0xfff3b0, light);
    }
    let middle = [x + TILE / 2, y + TILE / 2];
    for (i, (across, down, fast)) in (0..).zip(WAYS) {
        let far = 13.0 + out * 26.0 * fast;
        let at = |middle: i32, way: f32| middle + (way * far).round() as i32;
        // They fall a little on their way.
        let fall = (part * part * 8.0) as i32;
        let side = 3 - (part * 3.0) as i32;
        let color = if i % 3 == 0 { WHITE } else { GOLD };
        let (x, y) = (at(middle[0], across), at(middle[1], down) + fall);
        panel.veil(x, y, side, side, color, (1.0 - part) * 2.0);
    }
}

/// Small stars around a place, up to `far` from it. They come and go.
fn glints(panel: &mut Panel<'_>, [x, y]: [i32; 2], far: i32, age: u32) {
    const PLACES: [(f32, f32, u32); 5] = [
        (-1.0, -0.5, 0),
        (0.8, -0.8, 34),
        (0.95, 0.5, 70),
        (-0.8, 0.7, 104),
        (0.0, -1.0, 136),
    ];
    for (across, down, late) in PLACES {
        let part = ((age + 170 - late) % 170) as f32 / 40.0;
        if part >= 1.0 {
            continue;
        }
        let long = (libm::sinf(std::f32::consts::PI * part) * 3.0).round() as i32;
        let at = |middle: i32, way: f32| middle + (way * far as f32).round() as i32;
        let (x, y) = (at(x, across), at(y, down));
        panel.rect(x - long, y, 2 * long + 1, 1, 0xfff3b0);
        panel.rect(x, y - long, 1, 2 * long + 1, 0xfff3b0);
        panel.rect(x, y, 1, 1, WHITE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use overburden::base::{Desk, Machine, Page, Station};
    use overburden::world;
    use oxel_core::SimRunner;
    use oxel_inventory::container::Stack;
    use serde::Deserialize;

    /// The window on the smallest canvas, on common ones and with room to spare.
    const SIZES: [[i32; 2]; 4] = [[544, 304], [624, 334], [624, 344], SIZE];

    fn game() -> Mine {
        let mut game = SimRunner::<Mine>::new(7).unwrap().game;
        game.base.landing = 0;
        game.base.stations.truncate(1);
        game.hold = oxel_inventory::container::Container::loose(Some(500));
        let at = game.base.stations[0].at.offset(12, 3);
        let lab = Station::new(Machine::Lab, at, &game.items, &game.recipes);
        game.base.stations.push(lab);
        game.base.desk = Some(Desk {
            station: 1,
            page: Page::Sell,
            plan: 0,
        });
        game
    }

    fn art() -> Art {
        let sheet = include_str!("../assets/sheet.ron");
        Art::from_ron(sheet, &world::tiles().unwrap()).unwrap()
    }

    #[derive(Deserialize)]
    struct Font {
        glyphs: Vec<Glyph>,
    }

    #[derive(Deserialize)]
    struct Glyph {
        ch: char,
        rows: String,
        #[serde(default)]
        advance: Option<i32>,
    }

    impl Font {
        fn new() -> Self {
            ron::from_str(include_str!("../assets/font.ron")).unwrap()
        }

        /// How wide a text is, as the canvas has it.
        fn width(&self, text: &str) -> i32 {
            let wide = |ch| {
                let glyph = self.glyphs.iter().find(|glyph| glyph.ch == ch).unwrap();
                let rows = glyph.rows.lines().map(|row| row.trim().len() as i32);
                glyph.advance.unwrap_or(rows.max().unwrap() + 1)
            };
            text.chars().map(wide).sum()
        }
    }

    #[test]
    fn every_text_fits_on_the_card() {
        let mut game = game();
        let goods = Goods::new(&art(), &game).unwrap();
        let font = Font::new();
        assert_eq!(font.width("Esc"), 22);
        let wide = |line: &str| font.width(line);
        for [w, h] in SIZES {
            let layout = Layout::of([0, 0, w, h], 6, 9, 0);
            let card = layout.card;
            let inner = card[2] - 2 * PAD;
            let fits = |text: &str, width: i32, most: usize| {
                let lines = wrap_even(wide, text, width);
                let widest = lines.iter().map(|line| wide(line)).max().unwrap();
                assert!(lines.len() <= most, "{w}x{h}: {lines:?}");
                assert!(widest <= width, "{w}x{h}: {lines:?}");
                lines.len()
            };
            for i in 0..game.topics.len() {
                let topic = &game.topics[i];
                fits(&topic.label, card[2] - NAME - 4, 2);
                let lines = fits(&topic.about, inner, 6);
                let [_, _, wide_room, tall] = room(card, lines);
                let count = topic.takes.len() + usize::from(topic.coins > 0);
                let long = |&(item, need): &(ItemId, u64)| {
                    named(wide, label(&game, item), &goods.number(need))
                };
                let long = topic.takes.iter().map(long).max().unwrap();
                let across = columns(count, tall, long <= wide_room);
                let down = count.div_ceil(across) as i32;
                assert!(down * CLOSE <= tall, "{w}x{h}: {} in {tall}", topic.label);
                let each = (wide_room - APART * (across as i32 - 1)) / across as i32;
                for &(item, need) in &topic.takes {
                    let need = goods.number(need);
                    // Without names it may use the gap, but not touch the next.
                    let (long, most) = if across == 1 {
                        (named(wide, label(&game, item), &need) - 6, each)
                    } else {
                        let long = wide(&format!("{}/{need}", tight(99_999)));
                        (TEXT - 2 + long, each + APART - 1)
                    };
                    let title = &topic.label;
                    assert!(long <= most, "{w}x{h}: {title} takes {long} of {most}");
                }
                // They show where there is room for them.
                assert!(across == 1 || w < 600, "{w}x{h}: {}", topic.label);
                assert!(TEXT + wide(&goods.number(topic.coins)) <= each);
                fits(&note(&game, &goods, i).0, inner, 2);
            }
            // What is lacking shows once the topics before are known.
            game.studied.fill(true);
            for i in 0..game.topics.len() {
                game.studied[i] = false;
                fits(&note(&game, &goods, i).0, inner, 2);
                let store = &mut game.base.stations[0].store;
                let before = store.clone();
                for &(item, need) in &game.topics[i].takes {
                    store.put(&game.items, Stack::new(item, need)).unwrap();
                }
                let (text, color) = note(&game, &goods, i);
                assert!(text.ends_with("more coins") && color == RED, "{text}");
                fits(&text, inner, 2);
                game.money = game.topics[i].coins;
                assert!(game.can_study(i));
                fits(&note(&game, &goods, i).0, inner, 2);
                game.money = 0;
                game.base.stations[0].store = before;
                game.studied[i] = true;
            }
            game.studied.fill(false);
        }
    }

    #[test]
    fn tiles_stay_apart_and_in_the_ground() {
        let game = game();
        let last = game.topics.iter().map(|topic| topic.at).max().unwrap();
        for [w, h] in SIZES {
            // As many rows as there are, and more than fit.
            for (all, first) in [(6, 0), (12, 0), (12, 2), (12, 40)] {
                let layout = Layout::of([10, 20, w, h], all, last, first);
                let at = format!("{w}x{h}: {layout:?}");
                let [x, y, wide, tall] = layout.tree;
                assert!(x + wide + GAP <= layout.card[0], "{at}");
                assert!(layout.card[0] + layout.card[2] <= 10 + w - EDGE, "{at}");
                assert!(layout.rows.len() >= 5 && layout.rows.end <= all, "{at}");
                assert!(w < 600 || layout.rows.len() >= 6, "{at}");
                assert!(first < all || layout.rows.end == all, "{at}");
                // Two in a row are at least two places apart.
                assert!(2 * layout.step >= TILE + 16, "{at}");
                let mut topic = game.topics[0].clone();
                for row in layout.rows.clone() {
                    topic.row = row;
                    for place in 0..=last {
                        topic.at = place;
                        let [across, down] = layout.tile(&topic);
                        // There is room for the frame around the picked one.
                        assert!(across - 5 >= x + SIDE, "{at}");
                        assert!(across + TILE + 5 <= x + wide, "{at}");
                        assert!(down - 5 >= layout.ground(), "{at}");
                        assert!(down + TILE + 5 <= y + tall, "{at}");
                    }
                }
                assert!(layout.tall >= TILE + 14, "no room for roots: {at}");
            }
        }
    }

    #[test]
    fn roots_go_from_the_grass_through_every_topic() {
        let game = game();
        for (size, first) in [([624, 344], 0), ([544, 304], 0), ([544, 304], 1)] {
            let layout = Layout::of([0, 0, size[0], size[1]], 6, 9, first);
            for topic in &game.topics {
                let [left, top] = layout.tile(topic);
                let end = |way: &[[i32; 2]]| {
                    let [x, y] = way[way.len() - 1];
                    assert!((x - left - TILE / 2).abs() <= 1 && (top - 2..=top).contains(&y));
                };
                if topic.after.is_empty() && first == 0 {
                    let way = layout.root(None, topic);
                    assert_eq!(way[0], [left + TILE / 2, layout.ground() + 3]);
                    end(&way);
                }
                for above in topic.after.iter().map(|&above| &game.topics[above]) {
                    let way = layout.root(Some(above), topic);
                    let [x, y] = layout.tile(above);
                    assert_eq!(way[0], [x + TILE / 2, y + TILE]);
                    end(&way);
                    // It has no gaps and never goes up.
                    for step in way.windows(2) {
                        let [x, y] = [step[1][0] - step[0][0], step[1][1] - step[0][1]];
                        assert!(x.abs() <= 2 && (0..=1).contains(&y), "{}", topic.name);
                    }
                }
            }
        }
    }

    #[test]
    fn a_new_topic_lights_the_next_one_after_its_line() {
        let mut game = game();
        let mut tree = Tree::new(&art(), &game).unwrap();
        tree.open(&game);
        let next = (0..game.topics.len())
            .find(|&i| game.topics[i].after == [0])
            .unwrap();
        let shares = |tree: &Tree| {
            let after = Some(0);
            [
                tree.run(after, [FLOW, THERE]),
                tree.run(after, [THERE, LIT]),
            ]
        };
        assert_eq!(tree.run(None, [FLOW, THERE]), 1.0, "from the grass");
        assert_eq!((shares(&tree), tree.news(0)), ([0.0; 2], None));
        game.studied[0] = true;
        let mut last = [0.0; 2];
        for ticks in 0..NEWS {
            tree.tick(&game);
            assert_eq!(tree.news(0), Some(ticks));
            let now = shares(&tree);
            assert!(now[0] >= last[0] && now[1] >= last[1], "{ticks}");
            assert!(now[1] == 0.0 || now[0] == 1.0, "the line comes first");
            last = now;
        }
        tree.tick(&game);
        assert_eq!((shares(&tree), tree.news(0)), ([1.0; 2], None));
        assert_eq!(game.standing(next), Standing::Open);
        // What is known already is nothing new.
        tree.open(&game);
        assert_eq!((shares(&tree), tree.news(0)), ([1.0; 2], None));
    }
}
