//! What is always on the screen: the robot's state, its depth, its hold and
//! what it has at hand. It moves, but only follows the game.

use oxel_2d::glam::DVec2;
use oxel_2d::{Art, ArtError, Canvas, Hud, Input, Keys, SpriteId, View};
use oxel_core::libm;

use overburden::game::{Act, KIT, Mine, Noise};
use overburden::items::Item;
use overburden::world::HEIGHT;

use crate::options::Options;
use crate::panel::{CREAM, GOLD, Ground, LOOKS, Panel, RED, Row, Stuff, ground, rows_height};
use crate::scene::MineScene;

/// The least room the interface needs. It is a little under a ninth of a
/// 1080p screen, so that title bars and gaps between windows don't shrink it.
pub const LEAST: [u32; 2] = [560, 320];
/// Ticks a found piece takes to fly to its row.
const FLIGHT: u32 = 26;
/// Where they start, in tiles above the robot's middle.
const OVERHEAD: f64 = 2.6;
/// The most pieces in flight. The rest are counted at once.
const FLYING: usize = 12;
/// Ticks that what was found shows above the robot.
const FOUND: u32 = 60;
/// Ticks a row shines after getting more.
const GLOW: u32 = 34;
/// Ticks the dirt's number takes to run down.
const ROLL: u32 = 29;
/// Ticks a warning stays after its reason went away.
const LINGER: u32 = 50;
/// Ticks the name of what was taken in hand shows.
const NAMED: u32 = 110;
/// Ticks that news shows.
const NEWS: u32 = 240;
/// Ticks of climbing or flying after which the player knows how.
const LEARNT: u32 = 120;
/// The colour of a depth the robot hasn't reached.
const FAINT: u32 = 0xcdc4d2;
/// How tall each layer is on the depth strip.
const STRIP: [i32; 4] = [30, 54, 58, 60];

/// How an item's row is moving.
#[derive(Clone, Copy, Default)]
struct Line {
    /// The number that shows.
    shown: u64,
    /// How far it has unfolded, from 0 to 1.
    open: f32,
    /// Ticks since it got more.
    since: u32,
    /// The number it is running down from, and for how many ticks.
    roll: Option<(u64, u32)>,
}

/// A piece on its way to its row.
struct Flight {
    item: usize,
    from: DVec2,
    age: u32,
}

/// The interface.
pub struct Board {
    stuff: Stuff,
    icons: Vec<SpriteId>,
    colors: Vec<u32>,
    grounds: Vec<Ground>,
    kit: Vec<SpriteId>,
    face: SpriteId,
    bolt: SpriteId,
    coin: SpriteId,
    mini: SpriteId,
    options: Options,
    keys: Keys<MineScene>,
    lines: Vec<Line>,
    flights: Vec<Flight>,
    /// The item found last, how many of it in a row, and ticks since then.
    found: Option<(usize, u32, u32)>,
    tick: u32,
    /// Ticks since the thing in hand changed.
    held: (usize, u32),
    /// Ticks that the full hold is still worth a warning.
    full: u32,
    /// Ticks that the robot is still pleased with a find.
    glad: u32,
    /// Ticks that the robot climbed or flew, up to [`LEARNT`].
    moved: u32,
    /// The layers reached, and ticks since the last one.
    reached: (usize, u32),
    dug: bool,
}

/// From 0 to 1 along a line that starts and ends flat.
pub fn ease(part: f32) -> f32 {
    let part = part.clamp(0.0, 1.0);
    part * part * (3.0 - 2.0 * part)
}

/// An item's colour, by its tile's name.
pub fn color(name: &str) -> u32 {
    match name {
        "dirt" => 0xa8713f,
        "coal" => 0x454a5a,
        "copper" => 0xf08c46,
        "deepstone" => 0x6680b4,
        "iron" => 0xe6cbb6,
        "gold" => 0xffd040,
        "granite" => 0xa8647a,
        "crystal" => 0xc088ff,
        _ => 0x9aa3b2,
    }
}

/// How many of the layers a depth reaches.
fn reached(game: &Mine) -> usize {
    let above = |from: i32| game.deepest >= from;
    game.strata.iter().filter(|layer| above(layer.from)).count()
}

impl Board {
    pub fn new(art: &Art, game: &Mine) -> Result<Self, ArtError> {
        let icons = game.items.iter();
        let icons = icons.map(|(_, item)| art.sprite(&format!("item_{}", item.name)));
        let kit = ["pick", "drill", "laser", "torch", "furnace"];
        // What a saved game already holds is nothing new.
        let lines = game.items.iter().map(|(id, _)| {
            let have = game.hold.count(id);
            Line {
                shown: have,
                open: if have > 0 { 1.0 } else { 0.0 },
                since: GLOW,
                roll: None,
            }
        });
        Ok(Self {
            stuff: Stuff::new(art)?,
            icons: icons.collect::<Result<_, _>>()?,
            colors: game
                .items
                .iter()
                .map(|(_, item)| color(&item.name))
                .collect(),
            grounds: game
                .strata
                .iter()
                .map(|layer| ground(&game.tiles.get(layer.rock).name))
                .chain([ground("made")])
                .collect(),
            kit: kit
                .iter()
                .map(|name| art.sprite(&format!("icon_{name}")))
                .collect::<Result<_, _>>()?,
            face: art.sprite("face")?,
            bolt: art.sprite("bolt")?,
            coin: art.sprite("coin")?,
            mini: art.sprite("mini")?,
            options: Options::default(),
            keys: Keys::<MineScene>::new(),
            lines: lines.collect(),
            flights: Vec::new(),
            found: None,
            tick: 0,
            held: (game.held, NAMED),
            full: 0,
            glad: 0,
            moved: 0,
            reached: (reached(game), NEWS),
            dug: false,
        })
    }

    pub fn set_options(&mut self, options: &Options, keys: &Keys<MineScene>) {
        self.options = options.clone();
        self.keys.clone_from(keys);
    }

    /// The name of the first key for `act`, if it has any.
    fn key(&self, act: Act) -> Option<String> {
        self.keys.get(&act)?.first().map(Input::to_string)
    }

    /// Follows the game, once after every tick.
    pub fn tick(&mut self, game: &Mine) {
        self.tick = self.tick.wrapping_add(1);
        self.dug |= !game.hold.is_empty();
        self.held = match self.held {
            (held, ticks) if held == game.held => (held, ticks.saturating_add(1)),
            _ => (game.held, 0),
        };
        self.reached = match (self.reached, reached(game)) {
            ((before, ticks), now) if now == before => (now, ticks.saturating_add(1)),
            (_, now) => (now, 0),
        };
        self.full = if game.full {
            LINGER
        } else {
            self.full.saturating_sub(1)
        };
        self.glad = self.glad.saturating_sub(1);
        if game.stride.flying || game.stride.wall != 0 {
            self.moved = (self.moved + 1).min(LEARNT);
        }
        self.found = self
            .found
            .map(|(item, count, ticks)| (item, count, ticks + 1))
            .filter(|&(_, _, ticks)| ticks < FOUND);
        for event in &game.events {
            if event.noise == Noise::Dump {
                self.full = 0;
            }
            let Some((id, item)) = event.item.and_then(|id| Some((id, game.items.get(id)?))) else {
                continue;
            };
            // Rock comes in all the time, so only finds make a show of it.
            if event.noise != Noise::Collect || item.kind.rock {
                continue;
            }
            if item.kind.worth >= 50 {
                self.glad = 70;
            }
            let item = id.0 as usize;
            let before = match self.found {
                Some((last, count, _)) if last == item => count,
                _ => 0,
            };
            self.found = Some((item, before + 1, 0));
            if self.flights.len() < FLYING {
                self.flights.push(Flight {
                    item,
                    from: game.body.pos - DVec2::new(0.0, OVERHEAD),
                    age: 0,
                });
            }
        }
        for flight in &mut self.flights {
            flight.age += 1;
        }
        self.flights.retain(|flight| flight.age < FLIGHT);
        for (i, ((id, _), line)) in game.items.iter().zip(&mut self.lines).enumerate() {
            let have = game.hold.count(id);
            let flying = self.flights.iter().filter(|f| f.item == i).count();
            let to = have.saturating_sub(flying as u64);
            line.since = line.since.saturating_add(1);
            if to > line.shown {
                line.since = 0;
            }
            if to >= line.shown {
                line.shown = to;
                line.roll = None;
            } else {
                let (from, age) = line.roll.unwrap_or((line.shown, 0));
                let left = 1.0 - ease((age + 1) as f32 / ROLL as f32);
                let rolled = to + ((from - to) as f32 * left).round() as u64;
                line.shown = rolled.min(line.shown);
                line.roll = (rolled > to).then_some((from, age + 1));
            }
            let by = if have > 0 || line.shown > 0 {
                1.0 / 9.0
            } else {
                -1.0 / 16.0
            };
            line.open = (line.open + by).clamp(0.0, 1.0);
        }
    }

    pub fn draw(&self, game: &Mine, hud: &mut Hud<'_>) {
        let view = hud.view;
        let fit = Canvas::fit(view.size, LEAST);
        let canvas = hud.canvas(self.options.scale(fit));
        let look = &LOOKS[self.options.frame as usize];
        let mut panel = Panel::new(canvas, look, self.stuff);
        self.status(&mut panel, game);
        if self.options.strip {
            self.strip(&mut panel, game);
        }
        let places = self.hold(&mut panel, game);
        self.hotbar(&mut panel, game);
        self.news(&mut panel, game);
        self.finds(&mut panel, game, view, &places);
    }

    /// The robot, its battery and its money.
    fn status(&self, panel: &mut Panel<'_>, game: &Mine) {
        let (x, y) = (8, 8);
        panel.frame(x, y, 148, 48);
        panel.well(x + 8, y + 8, 34, 32, 0);
        let depth = game.depth();
        let layer = game.strata.iter().rposition(|layer| depth >= layer.from);
        let here = self.grounds[layer.unwrap_or(0)];
        panel.ground([x + 8, y + 8, 34, 32], here, 30, 0.42);
        self.face(panel, game, x + 11, y + 12);
        panel.inset(x + 8, y + 8, 34, 32);

        let low = game.low || game.power <= 0.25;
        let (bx, by) = (x + 61, y + 9);
        panel.sprite(self.bolt, x + 49, y + 10);
        let outline = panel.outline();
        panel.rect(bx - 2, by - 1, 79, 13, outline);
        panel.rect(bx - 1, by - 2, 77, 15, outline);
        panel.rect(bx + 77, by + 2, 3, 7, outline);
        panel.rect(bx + 77, by + 3, 2, 5, 0x8d8496);
        let cells = (game.power * 10.0).ceil() as i32;
        let (light, dark) = if low {
            (0xff6a55, 0xc43c33)
        } else {
            (0x6cecff, 0x2fa9cf)
        };
        for cell in 0..10 {
            let x = bx + (cell * 15 + 1) / 2;
            if cell < cells {
                panel.rect(x, by, 6, 6, light);
                panel.rect(x, by + 6, 6, 5, dark);
                panel.veil(x, by, 6, 1, 0xffffff, 0.6);
            } else {
                panel.rect(x, by, 6, 11, 0x2a2533);
                panel.veil(x, by, 6, 2, 0, 0.35);
            }
        }
        panel.sprite(self.coin, x + 48, y + 28);
        panel.text(x + 61, y + 28, &self.options.number(game.money), GOLD);
    }

    fn face(&self, panel: &mut Panel<'_>, game: &Mine, x: i32, y: i32) {
        panel.sprite(self.face, x, y);
        let look = game.aim.offset().normalize_or_zero();
        let side = (look.x * 1.4).round() as i32;
        let up = (look.y * 1.4).round() as i32;
        for eye in [x + 9 + side, x + 16 + side] {
            if game.low || game.power <= 0.25 {
                panel.rect(eye, y + 15, 4, 2, 0xff8a6a);
            } else if self.glad > 0 {
                panel.rect(eye + 1, y + 13, 2, 1, 0x6cecff);
                panel.rect(eye, y + 14, 1, 2, 0x6cecff);
                panel.rect(eye + 3, y + 14, 1, 2, 0x6cecff);
            } else if self.tick % 210 < 7 {
                panel.rect(eye, y + 15, 4, 1, 0x6cecff);
            } else {
                panel.rect(eye, y + 12 + up, 4, 6, 0x6cecff);
                panel.rect(eye, y + 12 + up, 2, 2, 0xf4fbff);
            }
        }
    }

    /// The robot's depth, as a cut through the ground.
    fn strip(&self, panel: &mut Panel<'_>, game: &Mine) {
        let depth = game.depth();
        let tall = |i: usize| STRIP.get(i).copied().unwrap_or(STRIP[3]);
        // The last layer ends where the world does.
        let last = i32::from(HEIGHT) - 60;
        let end = |i: usize| game.strata.get(i + 1).map_or(last, |next| next.from);
        let sum: i32 = (0..game.strata.len()).map(tall).sum();
        let (x, y, w) = (8, 64, 28);
        panel.frame(x, y, w, sum + 16);
        let (x, y) = (x + 8, y + 8);
        panel.well(x, y, 12, sum, 0);
        // The place on the strip of a depth.
        let place = |depth: i32| {
            let mut top = y;
            for (i, layer) in game.strata.iter().enumerate() {
                if depth < end(i) || i + 1 == game.strata.len() {
                    let into = (depth.min(end(i)) - layer.from) * tall(i);
                    return top + into / (end(i) - layer.from).max(1);
                }
                top += tall(i);
            }
            top
        };
        for (i, layer) in game.strata.iter().enumerate() {
            let top = place(layer.from);
            let seen = game.deepest >= layer.from;
            let bright = if seen { 0.85 } else { 0.34 };
            panel.ground([x, top, 12, tall(i)], self.grounds[i], top, bright);
            panel.veil(x, top + tall(i) - 1, 12, 1, 0, 0.5);
        }
        panel.turf(x, y, 12);
        let (here, bottom) = (place(depth), place(game.deepest));
        panel.veil(x + 4, y + 1, 4, bottom - y - 1, 0x0d0a12, 0.95);
        panel.inset(x, y, 12, sum);
        let mut next = true;
        for layer in &game.strata[1..] {
            let top = place(layer.from);
            let seen = game.deepest >= layer.from;
            let [light, dark] = if seen {
                [0x9dff8a, 0x3fae4a]
            } else {
                [0x6a6472, 0x3c3844]
            };
            let outline = panel.outline();
            panel.rect(x + 14, top - 2, 5, 5, outline);
            panel.rect(x + 15, top - 1, 3, 3, dark);
            panel.rect(x + 15, top - 1, 2, 2, light);
            // The next stop, unless the robot's own depth is in its way.
            if !seen && next {
                next = false;
                if top - here > 18 {
                    panel.text(x + 26, top - 4, &format!("{} m", layer.from), FAINT);
                }
            }
        }
        panel.sprite(self.mini, x + 1, here - 3);
        panel.pointer_tag(x + 25, here, &format!("{depth} m"));
    }

    /// Everything the robot carries. Returns where each item's icon is.
    fn hold(&self, panel: &mut Panel<'_>, game: &Mine) -> Vec<Option<[i32; 2]>> {
        let wide = if self.options.names { 172 } else { 126 };
        let (x, y) = (panel.canvas().size()[0] - wide - 8, 8);
        let mut kg = 0;
        let mut parts = Vec::new();
        let mut rows = Vec::new();
        let mut shown = Vec::new();
        let dump = self.key(Act::Dump);
        for (i, ((_, item), line)) in game.items.iter().zip(&self.lines).enumerate() {
            kg += item.weight * line.shown;
            parts.push((self.colors[i], item.weight * line.shown));
            if line.open <= 0.0 {
                continue;
            }
            shown.push(i);
            let glow = 1.0 - line.since as f32 / GLOW as f32;
            let dirt = i == 0;
            const HOP: [i32; 7] = [2, 3, 4, 3, 2, 1, 0];
            let hop = HOP.get(line.since as usize / 2).copied().unwrap_or(0);
            rows.push(Row {
                icon: self.icons[i],
                name: self.options.names.then(|| item.kind.label.clone()),
                count: self.options.number(line.shown),
                color: self.colors[i],
                ground: self.grounds[item.kind.layer.unwrap_or(self.grounds.len() - 1)],
                open: line.open,
                glow: glow.max(0.0) * if item.kind.rock { 0.45 } else { 1.0 },
                hop: if item.kind.rock { 0 } else { hop },
                key: dump.clone().filter(|_| dirt).map(|key| (key, "dump")),
                picked: dirt && (line.roll.is_some() || self.full > 0),
            });
        }
        let most = rows.iter().map(|row| row.open).fold(0.0, f32::max);
        let list = rows_height(&rows);
        panel.frame(x, y, wide, 43 + list + (most * 7.0).round() as i32);
        if self.options.names {
            panel.text(x + 12, y + 11, "Hold", CREAM);
        }
        let capacity = game.capacity();
        let full = self.full > 0 || kg >= capacity;
        let color = if full { RED } else { CREAM };
        let number = |kg| self.options.number(kg);
        let weight = format!("{} / {} kg", number(kg), number(capacity));
        panel.text_to(x + wide - 12, y + 11, &weight, color);
        panel.bar(x + 10, y + 26, wide - 20, &parts, capacity, full);
        let mut places = vec![None; game.items.len()];
        if !rows.is_empty() {
            let at = panel.rows(x + 7, y + 41, wide - 14, &rows);
            for (item, at) in shown.into_iter().zip(at) {
                places[item] = Some(at);
            }
        }
        places
    }

    /// What the robot has at hand, along the bottom.
    fn hotbar(&self, panel: &mut Panel<'_>, game: &Mine) {
        const STEP: i32 = 30;
        const TOOLS: usize = 3;
        let [width, height] = panel.canvas().size();
        let wide = self.kit.len() as i32 * STEP - 4 + 7 + 18;
        let (x, y) = ((width - wide) / 2, height - 49);
        panel.frame(x, y, wide, 44);
        let mut at = x + 9;
        for (i, &icon) in self.kit.iter().enumerate() {
            if i == TOOLS {
                let outline = panel.outline();
                panel.rect(at - 1, y + 9, 1, 26, outline);
                panel.veil(at, y + 9, 1, 26, 0xffffff, 0.1);
                at += 7;
            }
            let (held, ticks) = self.held;
            let hop = i32::from(held == i && (1..6).contains(&ticks));
            panel.slot(at, y + 9, icon, i + 1, game.held == i, hop);
            if game.held == i && ticks < NAMED && self.full == 0 && !game.low {
                panel.tag(at + 13, y - 19, KIT[i].0);
            }
            at += STEP;
        }
        if self.full > 0 {
            let dirt = self.lines.first().is_some_and(|line| line.shown > 0);
            let text = match self.key(Act::Dump).filter(|_| dirt) {
                Some(key) => format!("Hold is full. Press {key} to dump the dirt."),
                None => "Hold is full.".to_owned(),
            };
            panel.warning(width / 2, y - 30, &text);
        } else if game.low {
            let text = "Battery is empty. Slow until it has charged a cell.";
            panel.warning(width / 2, y - 30, text);
        } else if self.held.1 < NAMED {
            // The name of what it just took is in the way of a tip.
        } else if self.options.tips
            && self.moved < LEARNT
            && game.depth() > 5
            && let Some(tip) = self.way_up()
        {
            panel.text_mid(width / 2, y - 16, &tip, CREAM);
        } else if self.options.tips
            && !self.dug
            && self.tick < 1800
            && let Some(tip) = self.first_steps()
        {
            panel.text_mid(width / 2, y - 16, &tip, CREAM);
        }
    }

    /// How to get out of a hole.
    fn way_up(&self) -> Option<String> {
        let jump = self.key(Act::Jump)?;
        Some(format!(
            "Drive into a wall to climb it, or keep {jump} held to fly"
        ))
    }

    /// How to get going, unless the keys for it are gone.
    fn first_steps(&self) -> Option<String> {
        let [left, right, jump, dig] = [
            self.key(Act::Left)?,
            self.key(Act::Right)?,
            self.key(Act::Jump)?,
            self.key(Act::Dig)?,
        ];
        let hold = if self.options.click { "click" } else { "hold" };
        Some(format!(
            "{left} and {right} to move, {jump} to jump, {hold} {dig} to dig"
        ))
    }

    /// A new layer, the first time the robot gets there.
    fn news(&self, panel: &mut Panel<'_>, game: &Mine) {
        let (layers, ticks) = self.reached;
        if ticks >= NEWS || layers < 2 {
            return;
        }
        let layer = layers - 1;
        let first = |item: &Item| item.layer == Some(layer);
        let Some((_, item)) = game.items.iter().find(|(_, item)| first(&item.kind)) else {
            return;
        };
        // Down from the top edge, and up again.
        let near = ticks.min(NEWS - ticks) as f32 / 18.0;
        let y = -40 + (54.0 * ease(near)).round() as i32;
        let middle = panel.canvas().size()[0] / 2;
        let depth = format!("{} m", game.strata[layer].from);
        panel.news(middle, y, self.grounds[layer], &item.kind.label, &depth);
    }

    /// Pieces on their way to the hold.
    fn finds(&self, panel: &mut Panel<'_>, game: &Mine, view: View, places: &[Option<[i32; 2]>]) {
        for flight in &self.flights {
            let Some(to) = places[flight.item] else {
                continue;
            };
            let from = panel.canvas().at(view.to_screen(flight.from));
            let from = [from[0] - 8, from[1] - 8];
            let part = flight.age as f32 / FLIGHT as f32;
            let way = part * ease(part);
            let along = |i: usize| from[i] as f32 + (to[i] - from[i]) as f32 * way;
            let arc = libm::sinf(std::f32::consts::PI * way) * 34.0;
            let (x, y) = (along(0).round() as i32, (along(1) - arc).round() as i32);
            panel.sprite(self.icons[flight.item], x, y);
        }
        if let Some((item, count, ticks)) = self.found
            && self.options.pickups
        {
            let head = game.body.pos - DVec2::new(0.0, OVERHEAD);
            let [x, y] = panel.canvas().at(view.to_screen(head));
            let label = game
                .items
                .iter()
                .nth(item)
                .map(|(_, item)| &*item.kind.label);
            let text = format!("+{count} {}", label.unwrap_or_default());
            let x = x - panel.canvas().width(&text) / 2;
            // It pops up, and drifts off when nothing follows.
            let rise = 4.0 * ease(ticks as f32 / 8.0) + 8.0 * ease((ticks as f32 - 30.0) / 30.0);
            panel.text(x, y - rise as i32, &text, 0xffffff);
        }
    }
}
