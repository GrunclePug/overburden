//! What is wrong in the mine, for the player: in words, and as warnings around the
//! edges of the screen that lead there.

use oxel_2d::glam::DVec2;
use oxel_2d::{SpriteId, View};
use oxel_core::libm;
use oxel_inventory::ItemId;
use oxel_tiles::TilePos;

use overburden::base::{Machine, Order, Station};
use overburden::flow::MINUTE;
use overburden::game::{Act, Held, KIT, Mine};
use overburden::trouble::{Report, Trouble};
use overburden::world::SURFACE;

use crate::graph;
use crate::hud::ease;
use crate::panel::{CREAM, GOLD, Panel, RED, WHITE, ink, over};
use crate::stock::{Goods, label, short};
use crate::widgets::DIM;
use crate::windows::Touch;

/// The lights on machines: one that works, one that waits and one that needs the
/// player.
pub const WORKS: u32 = 0x62d85a;
pub const WAITS: u32 = 0xffc832;
pub const NEEDS: u32 = RED;
/// Ticks that a new warning says what it is.
const SAYS: u32 = 9 * 60;
/// Ticks that a warning takes to come up.
const COMES: f32 = 12.0;
/// The most plates beside the hotbar.
const MOST: usize = 3;
/// How big such a plate is, and how far apart they are.
const PLATE: i32 = 30;
const STEP: i32 = PLATE + 4;
/// A warning at the edge of the screen.
const EDGE: [i32; 2] = [40, 22];
/// How close two troubles have to be for one arrow to lead to both, in tiles.
const TOGETHER: f64 = 24.0;
/// The room that the interface takes at each side: left, top, right and bottom.
const SIDES: [i32; 4] = [86, 66, 14, 66];

/// Trouble of the same kind, wherever it is.
#[derive(Clone, Debug)]
pub struct Alert {
    /// Each case of it, the worst first.
    pub reports: Vec<Report>,
    /// What it is about.
    pub icon: SpriteId,
    /// What is missing or in the way, if that is an item.
    pub lacks: Option<ItemId>,
    pub text: String,
    /// What isn't made because of it, and how much a minute.
    pub cost: Option<(ItemId, f64)>,
}

impl Alert {
    /// The worst case of it.
    pub fn first(&self) -> &Report {
        &self.reports[0]
    }

    pub fn is_loud(&self) -> bool {
        self.first().urgent && !self.first().muted
    }

    pub fn color(&self) -> u32 {
        let first = self.first();
        match (first.muted, first.urgent) {
            (true, _) => 0x6a6472,
            (_, true) => NEEDS,
            _ => WAITS,
        }
    }
}

/// The place in [`KIT`] of a machine.
fn kit(machine: Machine) -> usize {
    let held = Held::Machine(machine);
    KIT.iter().position(|kit| kit.1 == held).unwrap_or(0)
}

/// How deep what a report is about is: the ground a machine stands on, or a conveyor.
pub fn depth(game: &Mine, report: &Report) -> i32 {
    let station = report.station.and_then(|i| game.base.stations.get(i));
    let y = station.map_or(report.at.y, |station| station.foot().y as i32);
    (y - SURFACE).max(0)
}

/// What a machine is called.
pub fn name(game: &Mine, station: &Station) -> String {
    let node = game.node_under(station);
    let ore = node.and_then(|_| game.would_make(station));
    match (station.machine, ore) {
        (Machine::Rig, Some((item, _))) => format!("{} drill", short(label(game, item))),
        (machine, _) => machine.label().to_owned(),
    }
}

/// `count` of something with `one` as its name, at the start of a sentence.
fn some(one: &str, count: usize) -> String {
    if count > 1 {
        format!("{count} {}s", one.to_lowercase())
    } else {
        one.to_owned()
    }
}

/// Says what is wrong.
fn say(game: &Mine, reports: &[Report]) -> String {
    let (first, count) = (&reports[0], reports.len());
    let deep = depth(game, first);
    if let Trouble::Stuck(item) = first.what {
        let name = label(game, item);
        return match count {
            1 if deep > 0 => format!("{name} is stuck at {deep} m"),
            1 => format!("{name} is stuck on a conveyor"),
            _ => format!("{name} is stuck in {count} places"),
        };
    }
    if first.what == Trouble::Low {
        let minutes = game.coal_lasts().unwrap_or(0.0);
        return if minutes < 1.0 {
            "Storage is out of coal".to_owned()
        } else {
            format!("Coal runs out in {} min", minutes as u64)
        };
    }
    let station = first.station.map(|i| &game.base.stations[i]);
    let who = match station {
        Some(station) if station.machine == Machine::Rig => {
            let name = some(&name(game, station), count);
            if count == 1 {
                format!("{name} at {deep} m")
            } else {
                name
            }
        }
        Some(station) => {
            let name = station.machine.label();
            if count == 1 {
                format!("A {}", name.to_lowercase())
            } else {
                some(name, count)
            }
        }
        None => String::new(),
    };
    let (is, has, gets) = if count == 1 {
        ("is", "has", "gets")
    } else {
        ("are", "have", "get")
    };
    match first.what {
        Trouble::Cold => format!("{who} {has} no coal"),
        Trouble::Full => format!("{who} {is} full"),
        Trouble::Hard => format!("{who} {is} too weak"),
        _ => format!("{who} {gets} no ore"),
    }
}

/// Everything that is wrong, the worst first.
pub fn all(game: &Mine, goods: &Goods) -> Vec<Alert> {
    let mut groups: Vec<Vec<Report>> = Vec::new();
    for report in game.reports() {
        let same = |group: &&mut Vec<Report>| game.alike(&group[0], &report);
        match groups.iter_mut().find(same) {
            Some(group) => group.push(report),
            None => groups.push(vec![report]),
        }
    }
    let coal = game.items.find("coal");
    let alerts = groups.into_iter().map(|reports| {
        let first = &reports[0];
        let station = first.station.map(|i| &game.base.stations[i]);
        let icon = match (first.what, station) {
            (Trouble::Stuck(item), _) => goods.icon(item),
            (Trouble::Low, _) => coal.map_or(goods.coin, |coal| goods.icon(coal)),
            (_, Some(station)) => goods.kit[kit(station.machine)],
            _ => goods.coin,
        };
        let lacks = match first.what {
            Trouble::Cold | Trouble::Low => coal,
            Trouble::Stuck(item) => Some(item),
            _ => None,
        };
        let sum = |sum: f64, report: &Report| sum + report.cost.map_or(0.0, |cost| cost.1);
        let cost = first
            .cost
            .map(|(item, _)| (item, reports.iter().fold(0.0, sum)));
        Alert {
            icon,
            lacks,
            text: say(game, &reports),
            cost,
            reports,
        }
    });
    alerts.collect()
}

/// The middle of what a report is about, in tiles.
pub fn place(game: &Mine, report: &Report) -> DVec2 {
    let station = report.station.and_then(|i| game.base.stations.get(i));
    station.map_or_else(|| report.at.center(), Station::middle)
}

/// A sign with an exclamation mark, 9 wide and 11 tall, around `x`.
pub fn alarm(panel: &mut Panel<'_>, x: i32, y: i32, color: u32) {
    panel.round([x - 4, y - 1, 9, 11], 2, ink(0x120c12));
    panel.round([x - 3, y, 7, 9], 2, ink(color));
    let dark = 0x2a1014;
    panel.rect(x, y + 2, 1, 3, dark);
    panel.rect(x, y + 6, 1, 1, dark);
}

/// A small light on a machine.
pub fn light(panel: &mut Panel<'_>, x: i32, y: i32, color: u32) {
    panel.rect(x - 1, y - 1, 5, 5, 0x120c12);
    panel.rect(x, y, 3, 3, color);
    panel.veil(x, y, 1, 1, WHITE, 0.7);
}

/// What tells two kinds of trouble apart as time goes on.
type Kind = (Option<Machine>, Option<ItemId>, Trouble);

fn kind(game: &Mine, alert: &Alert) -> Kind {
    let first = alert.first();
    let machine = first.station.map(|i| game.base.stations[i].machine);
    (machine, alert.cost.map(|cost| cost.0), first.what)
}

/// Where the warnings go.
pub struct Room {
    /// The hotbar.
    pub bar: [i32; 4],
    /// What it says above it: from where to where, and the top of that.
    pub said: Vec<[i32; 3]>,
    /// Where the hold begins, and how far down it goes.
    pub hold: [i32; 2],
    /// How far they are out of the way, from 0 to 1.
    pub away: f32,
}

/// The warnings on the screen.
#[derive(Default)]
pub struct Alerts {
    all: Vec<Alert>,
    /// Which kinds of trouble there are, how many cases of each, and ticks since that
    /// got worse.
    ages: Vec<(Kind, usize, u32)>,
    tick: u32,
}

impl Alerts {
    /// Follows the game, once after every tick.
    pub fn tick(&mut self, game: &Mine, goods: &Goods) {
        self.tick = self.tick.wrapping_add(1);
        for (_, _, age) in &mut self.ages {
            *age = age.saturating_add(1);
        }
        // Reports are made anew every 20 ticks, and as often as an order changes them.
        self.all = all(game, goods);
        let ages = self
            .all
            .iter()
            .filter(|alert| alert.is_loud())
            .map(|alert| {
                let (kind, count) = (kind(game, alert), alert.reports.len());
                let before = self.ages.iter().find(|age| age.0 == kind);
                let age = before.filter(|age| count <= age.1).map_or(0, |age| age.2);
                (kind, count, age)
            });
        self.ages = ages.collect();
    }

    pub fn all(&self) -> &[Alert] {
        &self.all
    }

    /// The warnings that the player should see, and ticks since each came up.
    fn loud(&self) -> impl Iterator<Item = (&Alert, u32)> {
        let loud = self.all.iter().filter(|alert| alert.is_loud());
        loud.zip(self.ages.iter().map(|age| age.2))
    }

    /// How deep the trouble is.
    pub fn depths(&self, game: &Mine) -> impl Iterator<Item = i32> {
        let reports = self.loud().flat_map(|(alert, _)| &alert.reports);
        let far = reports.filter(|report| report.what != Trouble::Low);
        far.map(|report| depth(game, report))
    }

    /// Draws what a machine lacks over each one that stopped. `prompt` is the room
    /// that a key over one takes.
    pub fn over(
        &self,
        panel: &mut Panel<'_>,
        goods: &Goods,
        game: &Mine,
        view: View,
        prompt: Option<[i32; 4]>,
    ) {
        for (alert, age) in self.loud() {
            for report in &alert.reports {
                if report.what == Trouble::Low {
                    continue;
                }
                let station = report.station.and_then(|i| game.base.stations.get(i));
                let top = station.map_or(report.at.center(), |station| {
                    DVec2::new(station.middle().x, f64::from(station.at.y))
                });
                let [x, y] = panel.canvas().at(view.to_screen(top));
                let part = ease((age + 1) as f32 / COMES);
                let sway = libm::sinf(self.tick as f32 * 0.06) * 1.5;
                let mut y = y - 4 + sway.round() as i32 + ((1.0 - part) * 6.0) as i32;
                if let Some([left, over, wide, tall]) = prompt
                    && (left - 14..left + wide + 14).contains(&x)
                    && (over - 2..over + tall + 34).contains(&y)
                {
                    y = over - 4;
                }
                let icon = alert.lacks.map_or(alert.icon, |item| goods.icon(item));
                let without = alert.lacks.is_some() && report.what == Trouble::Cold;
                bubble(panel, icon, [x, y], without);
            }
        }
    }

    /// Draws the warnings beside the hotbar and at the edges of the screen. Returns
    /// the one that the player clicked on.
    pub fn draw(
        &self,
        panel: &mut Panel<'_>,
        goods: &Goods,
        game: &Mine,
        touch: &mut Touch,
        view: View,
        room: Room,
    ) -> Option<TilePos> {
        self.edges(panel, goods, game, view, &room);
        let [width, _] = panel.canvas().size();
        let [bx, by, bw, _] = room.bar;
        let count = self.loud().count();
        let shown = count.min(MOST) as i32;
        let wide = shown * STEP;
        // To the right of the hotbar, unless the hold is there or it has no room.
        let end = if room.hold[1] > by - 34 {
            room.hold[0]
        } else {
            width - 6
        };
        let right = bx + bw + 6 + wide <= end;
        let slide = (room.away * 80.0).round() as i32;
        let mut picked = None;
        let mut says: Option<(u32, &Alert, i32, i32)> = None;
        for (i, (alert, age)) in (0..).zip(self.loud()).take(MOST) {
            let x = if right {
                bx + bw + 6 + i * STEP
            } else {
                bx - 6 - PLATE - i * STEP
            };
            let part = ease((age + 1) as f32 / COMES);
            let y = by + 7 + slide + ((1.0 - part) * 30.0).round() as i32;
            let rect = [x, y, PLATE, PLATE];
            let near = touch.press(rect, Order::Overview);
            if near && touch.hand.clicked {
                picked = Some(alert.first().at);
            }
            touch.claims.push(rect);
            panel.plate(rect);
            // It glows while it is new.
            let beat = libm::sinf(self.tick as f32 * 0.12) * 0.5 + 0.5;
            let bright = if near { 1.0 } else { 0.0 };
            let glow = if age < SAYS { beat * 0.3 } else { 0.0 };
            panel.veil(x + 2, y + 2, 26, 26, RED, glow.max(bright * 0.25));
            panel.rect(x + 3, y + 3, 24, 1, RED);
            panel.sprite(alert.icon, x + 5, y + 8);
            alarm(panel, x + 25, y + 3, RED);
            let cases = alert.reports.len();
            if cases > 1 {
                panel.text_to(x + PLATE - 4, y + 19, &cases.to_string(), CREAM);
            }
            // The one under the mouse says what it is, or else the newest.
            let rank = if near { 0 } else { age + 1 };
            if (near || age < SAYS) && says.is_none_or(|(before, ..)| rank < before) {
                says = Some((rank, alert, x, y));
            }
        }
        if count > MOST {
            let more = format!("+{}", count - MOST);
            let y = by + 18 + slide;
            if right {
                panel.text(bx + bw + 8 + wide, y, &more, CREAM);
            } else {
                panel.text_to(bx - 8 - wide, y, &more, CREAM);
            }
        }
        if let Some((_, alert, x, y)) = says {
            self.tag(panel, goods, alert, [x + PLATE / 2, y, end], &room.said);
        }
        picked
    }

    /// Says what one of them is about, above it, before `end` and clear of what else is
    /// `said` there.
    fn tag(
        &self,
        panel: &mut Panel<'_>,
        goods: &Goods,
        alert: &Alert,
        [x, y, end]: [i32; 3],
        said: &[[i32; 3]],
    ) {
        let key = goods.key(Act::Overview);
        let cap = key.as_ref().map_or(0, |key| panel.canvas().width(key) + 14);
        let cost = alert.cost.map(|(item, rate)| (item, lost(goods, rate)));
        let more = cost.as_ref().map_or(0, |(_, text)| {
            panel.canvas().width(text) + 20 + panel.canvas().width("a minute") + 10
        });
        let w = (panel.canvas().width(&alert.text) + cap).max(more) + 16;
        let h = if cost.is_some() { 35 } else { 20 };
        let left = (x - w / 2).min(end - w - 2).max(SIDES[0]);
        let over = said
            .iter()
            .filter(|said| said[0] < left + w + 4 && said[1] > left - 4);
        let top = over.fold(y - 6, |top, said| top.min(said[2] - 4)) - h;
        panel.plate([left, top, w, h]);
        panel.text(left + 8, top + 6, &alert.text, CREAM);
        if let Some(key) = key {
            panel.key(left + w - cap - 2, top + 4, &key, false);
        }
        if let Some((item, text)) = cost {
            let at = left + 8 + panel.canvas().width(&text);
            panel.text(left + 8, top + 21, &text, RED);
            panel.sprite(goods.icon(item), at + 2, top + 16);
            panel.text(at + 20, top + 21, "a minute", DIM);
        }
    }

    /// Draws an arrow at the edge of the screen towards each trouble that isn't on it.
    fn edges(&self, panel: &mut Panel<'_>, goods: &Goods, game: &Mine, view: View, room: &Room) {
        let [width, height] = panel.canvas().size();
        let [left, top, right, bottom] = SIDES;
        let mut taken: Vec<[i32; 2]> = Vec::new();
        let mut led: Vec<DVec2> = Vec::new();
        for (alert, age) in self.loud().take(MOST) {
            // Storage is easy to find.
            let far = alert.reports.iter().filter(|r| r.what != Trouble::Low);
            let from = game.body.pos;
            let near = |report: &&Report| place(game, report).distance_squared(from);
            let Some(report) = far.min_by(|a, b| near(a).total_cmp(&near(b))) else {
                continue;
            };
            let goal = place(game, report);
            let at = panel.canvas().at(view.to_screen(goal));
            let shows = (0..width).contains(&at[0]) && (0..height).contains(&at[1]);
            if shows || led.iter().any(|led| led.distance(goal) < TOGETHER) {
                continue;
            }
            led.push(goal);
            let [w, h] = EDGE;
            // The hold is in the way at the top right.
            let beside = room.hold[0] - 8;
            let most = if at[1] < room.hold[1] {
                beside
            } else {
                width - right
            };
            let x = (at[0] - w / 2).clamp(left, (most - w).max(left));
            let mut y = (at[1] - h / 2).clamp(top, height - bottom - h - 8);
            while taken
                .iter()
                .any(|t| (t[0] - x).abs() < w && (t[1] - y).abs() < h + 10)
            {
                y -= h + 10;
            }
            taken.push([x, y]);
            let part = ease((age + 1) as f32 / COMES) * (1.0 - room.away);
            if part < 0.5 {
                continue;
            }
            panel.plate([x, y, w, h]);
            panel.sprite(alert.icon, x + 3, y + 3);
            let icon = alert.lacks.map_or(alert.icon, |item| goods.icon(item));
            if alert.lacks.is_some() && alert.first().what == Trouble::Cold {
                panel.sprite(icon, x + 21, y + 3);
                cross(panel, x + 21, y + 3);
            } else {
                alarm(panel, x + 29, y + 7, RED);
            }
            arrow(panel, [x, y, w, h], at);
        }
    }
}

/// How much less is made, for the player.
pub fn lost(goods: &Goods, rate: f64) -> String {
    format!("-{}", graph::rate(goods, rate))
}

/// How long something has been wrong for, for the player.
pub fn since(ticks: u64) -> String {
    if ticks < MINUTE {
        "just now".to_owned()
    } else {
        format!("for {}", graph::ago(ticks))
    }
}

/// A red line through a picture at `x` and `y`.
fn cross(panel: &mut Panel<'_>, x: i32, y: i32) {
    for i in 0..15 {
        panel.rect(x + i, y + 15 - i, 2, 1, RED);
    }
}

/// An arrow from a plate towards something past the edge of the screen.
fn arrow(panel: &mut Panel<'_>, [x, y, w, h]: [i32; 4], to: [i32; 2]) {
    let (across, down) = (to[0] - (x + w / 2), to[1] - (y + h / 2));
    let upright = down.abs() > across.abs() || (x..x + w).contains(&to[0]);
    for i in 0..7 {
        let long = 13 - 2 * i;
        if upright {
            let left = x + w / 2 - long / 2;
            let row = if down > 0 { y + h + 2 + i } else { y - 3 - i };
            panel.rect(left, row, long, 1, RED);
        } else {
            let top = y + h / 2 - long / 2;
            let column = if across > 0 { x + w + 1 + i } else { x - 2 - i };
            panel.rect(column, top, 1, long, RED);
        }
    }
}

/// What is wrong with a machine, over it: around `x` and standing on `y`. `without`
/// strikes it out.
fn bubble(panel: &mut Panel<'_>, what: SpriteId, [x, y]: [i32; 2], without: bool) {
    let (x, y) = (x - 13, y - 29);
    let edge = 0xc23a2c;
    panel.round([x - 1, y + 1, 28, 26], 4, over(0, 0.3));
    panel.round([x - 1, y - 1, 28, 26], 4, ink(0x1b100d));
    panel.round([x, y, 26, 24], 3, ink(edge));
    panel.round([x + 2, y + 2, 22, 20], 2, ink(0x2b1a1e));
    for i in 0..5 {
        panel.rect(x + 8 + i, y + 24 + i, 10 - 2 * i, 1, edge);
    }
    panel.sprite(what, x + 5, y + 4);
    if without {
        for i in 0..18 {
            panel.rect(x + 4 + i, y + 20 - i, 2, 2, RED);
        }
    } else {
        alarm(panel, x + 23, y - 2, GOLD);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_counted() {
        assert_eq!(some("Gold drill", 1), "Gold drill");
        assert_eq!(some("Gold drill", 3), "3 gold drills");
        assert_eq!(some("Furnace", 2), "2 furnaces");
    }

    #[test]
    fn how_long_it_lasts_reads_well() {
        assert_eq!(since(60), "just now");
        assert_eq!(since(3 * MINUTE), "for 3 min");
    }
}
