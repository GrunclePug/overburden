//! The overview of the mine: a map with a light on every machine, a graph of what
//! they make, what comes and goes, and what needs the player.

use oxel_2d::{Art, ArtError, Hud, SpriteId};
use oxel_core::libm;
use oxel_inventory::ItemId;
use oxel_tiles::TilePos;

use overburden::base::{Machine, Order, Station};
use overburden::flow::Span;
use overburden::game::Mine;
use overburden::items::Group;
use overburden::trouble::Trouble;

use crate::alerts::{self, Alert, NEEDS, WAITS, WORKS, alarm, light, lost};
use crate::chart::Chart;
use crate::graph::{self, Lines};
use crate::options;
use crate::panel::{CREAM, Panel, RED, Row, WHITE, over, places, rows_height};
use crate::stock::{Goods, Line, label};
use crate::widgets::DIM;
use crate::windows::Touch;

/// How wide the picture on the left is, how far the window's parts are from its
/// sides, and from each other.
const WIDE: i32 = 280;
const SIDE: i32 = 10;
const GAP: i32 = 9;
/// How tall the title bar is, and a page to turn to with the gap below it.
const TOP: i32 = 35;
const PAGES: i32 = 24;
/// How tall a row of the table is.
const ROW: i32 = 16;
/// Where the bars in it begin, and how long the longest one is.
const BARS: [i32; 2] = [106, 88];
/// How far from the right its columns end: what is made, what is used, and the rest.
const ENDS: [i32; 3] = [84, 46, 6];
/// What is used, among the bars.
const USED: u32 = 0xcbbfca;
/// More than before.
const GREEN: u32 = 0x9dff8a;
/// How tall the line for some trouble is.
const LINE: i32 = 22;
/// Screen pixels that a notch of the wheel moves Oxel's lists by, and the IDs of
/// both lists here.
const NOTCH: f32 = 36.0;
const LISTS: u64 = 0x6f62_0100_0000;

/// A time to look back over, as it says on its page.
fn title(span: Span) -> &'static str {
    match span {
        Span::Minute => "1 min",
        Span::Ten => "10 min",
        Span::Hour => "1 h",
        Span::All => "All",
    }
}

/// A list that the wheel moves.
#[derive(Clone, Copy, Debug, Default)]
struct List {
    /// Where it is, and how many of its rows don't show.
    rect: [i32; 4],
    hidden: usize,
    first: usize,
}

/// What the window shows, which stays the same until it opens again.
pub struct Overview {
    /// The robot on the map.
    mini: SpriteId,
    /// Whether the graph shows, and not the map.
    graph: bool,
    span: Span,
    lines: Lines,
    /// Where the trouble is that the player picked.
    picked: Option<TilePos>,
    /// Whether they did that outside.
    leads: bool,
    chart: Option<Chart>,
    /// The table, and what needs the player.
    lists: [List; 2],
    /// How often it was open.
    opened: u64,
    age: u32,
}

impl Overview {
    pub fn new(art: &Art) -> Result<Self, ArtError> {
        Ok(Self {
            mini: art.sprite("mini")?,
            graph: false,
            span: Span::default(),
            lines: Lines::default(),
            picked: None,
            leads: false,
            chart: None,
            lists: [List::default(); 2],
            opened: 0,
            age: 0,
        })
    }

    /// Shows the trouble at a tile once the window opens.
    pub fn lead(&mut self, at: TilePos) {
        self.picked = Some(at);
        self.leads = true;
        self.graph = false;
        self.chart = None;
    }

    /// Gets ready to show a game.
    pub fn open(&mut self, game: &Mine, alerts: &[Alert]) {
        self.opened += 1;
        self.age = 0;
        self.lists = [List::default(); 2];
        self.chart = None;
        if !std::mem::take(&mut self.leads) {
            let loud = alerts.iter().find(|alert| alert.is_loud());
            self.picked = loud.map(|alert| alert.first().at);
        }
        if self.lines.is_empty() {
            self.lines = first_lines(game);
        }
    }

    pub fn tick(&mut self, alerts: &[Alert]) {
        self.age = self.age.saturating_add(1);
        let mut reports = alerts.iter().flat_map(|alert| &alert.reports);
        if !reports.any(|report| Some(report.at) == self.picked) {
            self.picked = None;
        }
    }

    /// Moves the lists with the wheel. A pixel of the canvas is `scale` on the screen.
    pub fn wheel(&mut self, hud: &mut Hud<'_>, scale: u32) {
        for (i, list) in (0..).zip(&mut self.lists) {
            let rect = list.rect.map(|side| side as f32 * scale as f32);
            let tall = rect[3] + list.hidden as f32 * NOTCH;
            let id = LISTS + 2 * self.opened + i;
            let down = hud.ui.scroll_region(id, rect, tall);
            list.first = (down / NOTCH).round() as usize;
        }
    }

    /// Draws all of it below the title bar, and the sums in that up to `end`.
    pub fn draw(
        &mut self,
        panel: &mut Panel<'_>,
        goods: &Goods,
        (game, alerts): (&Mine, &[Alert]),
        touch: &mut Touch,
        [x, y, w, h]: [i32; 4],
        end: i32,
    ) {
        self.sums(panel, goods, game, [end, y + 12]);
        let (top, tall) = (y + TOP, h - TOP - SIDE);
        let left = x + SIDE;
        let half = (WIDE - 4) / 2;
        for (i, text) in [(0, "Map"), (1, "Graph")] {
            let at = [left + i * (half + 4), top, half];
            let near = touch.hand.over([at[0], top, half, 19]);
            if near && touch.hand.clicked {
                self.graph = i == 1;
            }
            panel.page(at, text, self.graph == (i == 1), near);
        }
        let picture = [left, top + PAGES, WIDE, tall - PAGES];
        if self.graph {
            let mouse = touch.hand.over(picture).then_some(touch.hand.at);
            graph::draw(panel, goods, game, picture, &self.lines, self.span, mouse);
        } else {
            self.map(panel, goods, (game, alerts), touch, picture);
        }

        let x0 = left + WIDE + GAP;
        let room = x + w - SIDE - x0;
        let each = (room - 12) / 4;
        for (i, span) in (0..).zip(Span::ALL) {
            let at = [x0 + i * (each + 4), top, each];
            let near = touch.hand.over([at[0], top, each, 19]);
            if near && touch.hand.clicked {
                self.span = span;
                self.lists[0] = List::default();
            }
            panel.page(at, title(span), self.span == span, near);
        }
        // As many troubles as fit below the table.
        let flow = &game.base.flow;
        let ids = game.items.iter().map(|(id, _)| id);
        let items: Vec<ItemId> = ids.filter(|&id| flow.has(id, self.span)).collect();
        let table = top + PAGES + 2;
        let bottom = y + h - SIDE;
        let rows = items.len().max(3) as i32 * ROW + 8;
        let free = bottom - table - 13 - rows - 20;
        let all = alerts.len().max(1) as i32;
        let most = (free / LINE).clamp(all.min(2), all);
        let list = bottom - most * LINE + 2;
        self.needs(panel, goods, alerts, touch, [x0, list, room, most]);
        let tall = list - 20 - table - 13;
        self.table(
            panel,
            goods,
            (game, alerts, &items),
            touch,
            [x0, table, room, tall],
        );
    }

    /// What all of it is worth, how many machines work, and the coal in storage.
    fn sums(&self, panel: &mut Panel<'_>, goods: &Goods, game: &Mine, [mut at, y]: [i32; 2]) {
        let flow = &game.base.flow;
        let all = self.span == Span::All;
        let worth = game.items.iter().map(|(id, _)| {
            let [made, used] = if all {
                flow.total(id).map(|sum| sum as f64)
            } else {
                flow.rate(id, self.span)
            };
            (made - used).max(0.0) * game.worth(id) as f64
        });
        let money = goods.number(worth.sum::<f64>().round() as u64);
        let reports = game.reports();
        let makes = |station: &&Station| matches!(station.machine, Machine::Rig | Machine::Furnace);
        let machines: Vec<&Station> = game.base.stations.iter().filter(makes).collect();
        let halted = |station: &&&Station| reports.iter().any(|report| report.at == station.at);
        let works = machines.len() - machines.iter().filter(halted).count();
        let coal = game.items.find("coal");
        let coal = coal.map_or(0, |coal| game.base.stations[0].store.count(coal));
        let parts = [
            (goods.number(coal), "coal"),
            (format!("{works} of {}", machines.len()), "work"),
            (format!("${money}"), if all { "so far" } else { "a minute" }),
        ];
        for (value, more) in parts {
            panel.text_to(at, y, more, DIM);
            at -= panel.canvas().width(more) + 4;
            panel.text_to(at, y, &value, CREAM);
            at -= panel.canvas().width(&value) + 14;
        }
    }

    /// The mine, with a light on every machine.
    fn map(
        &mut self,
        panel: &mut Panel<'_>,
        goods: &Goods,
        (game, alerts): (&Mine, &[Alert]),
        touch: &mut Touch,
        [x, y, w, h]: [i32; 4],
    ) {
        let reports = || alerts.iter().flat_map(|alert| &alert.reports);
        let picked = reports().find(|report| Some(report.at) == self.picked);
        if self
            .chart
            .as_ref()
            .is_none_or(|chart| chart.size() != [w, h])
        {
            let row = picked.map_or(game.body.pos.y as i32, |report| report.at.y);
            self.chart = Some(Chart::around(game, [w, h], row));
        }
        let Some(chart) = &self.chart else {
            return;
        };
        panel.well(x, y, w, h, 0);
        for &([across, down, wide], color) in chart.runs() {
            panel.rect(x + across, y + down, wide, 1, color);
        }
        let [across, down] = chart.place(game.body.pos);
        if (4..h - 4).contains(&down) {
            let left = (across - 5).clamp(0, w - 10);
            panel.sprite(self.mini, x + left, y + down - 4);
        }
        panel.inset(x, y, w, h);
        let mouse = touch.hand.at;
        let mut near: Option<(i32, usize)> = None;
        for (i, station) in game.base.stations.iter().enumerate() {
            if !matches!(
                station.machine,
                Machine::Rig | Machine::Furnace | Machine::Post
            ) {
                continue;
            }
            // On the right shoulder of its mark, which is seven wide.
            let [across, down] = chart.place(station.foot());
            if !(8..h - 2).contains(&down) {
                continue;
            }
            let report = reports().find(|report| report.at == station.at);
            let color = match report {
                None => WORKS,
                Some(report) if report.urgent && !report.muted => NEEDS,
                Some(_) => WAITS,
            };
            let furnace = station.machine == Machine::Furnace;
            let side = if furnace { -1 } else { 4 };
            light(panel, x + across + side, y + down - 8, color);
            let away = (mouse[0] - x - across).abs() + (mouse[1] - y - down + 3).abs();
            if away < 9 && near.is_none_or(|(before, _)| away < before) {
                near = Some((away, i));
            }
        }
        // Each trouble has its sign, and the one that is picked says what it is.
        for report in reports().filter(|report| report.urgent && !report.muted) {
            let [across, down] = chart.place(alerts::place(game, report));
            if !(12..h).contains(&down) {
                continue;
            }
            alarm(panel, x + across, y + down - 16, RED);
        }
        if let Some(report) = picked {
            let [across, down] = chart.place(alerts::place(game, report));
            let (cx, cy) = (x + across, y + down);
            if (0..h).contains(&down) {
                let beat = libm::sinf(self.age as f32 * 0.1) * 0.5 + 0.5;
                for (grow, alpha) in [(0, 1.0), (1, 0.2 + 0.5 * beat)] {
                    let rect = [cx - 8 - grow, cy - 8 - grow, 17 + 2 * grow, 17 + 2 * grow];
                    ring(panel, rect, alpha);
                }
                let what = match report.what {
                    Trouble::Low => "Little coal".to_owned(),
                    what => format!("{} {}", graph::brief(what), alerts::since(report.ticks)),
                };
                let wide = panel.canvas().width(&what) + 14;
                if cx + 18 + wide < x + w {
                    panel.pointer_tag(cx + 18, cy, &what);
                } else {
                    panel.tag(cx - 16 - wide / 2, cy - 8, &what);
                }
            }
        }
        // What the lights say.
        let mut at = x + 7;
        for (color, text) in [(WORKS, "Works"), (WAITS, "Waits"), (NEEDS, "Needs you")] {
            light(panel, at, y + h - 11, color);
            panel.text(at + 7, y + h - 14, text, CREAM);
            at += panel.canvas().width(text) + 17;
        }
        if let Some((_, i)) = near {
            let station = &game.base.stations[i];
            let report = reports().find(|report| report.at == station.at);
            touch.hint = Some((about(goods, game, station), false));
            if touch.hand.clicked && report.is_some() {
                self.picked = Some(station.at);
            }
        }
    }

    /// What comes and goes in the time that is picked.
    fn table(
        &mut self,
        panel: &mut Panel<'_>,
        goods: &Goods,
        (game, alerts, items): (&Mine, &[Alert], &[ItemId]),
        touch: &mut Touch,
        [x, y, w, h]: [i32; 4],
    ) {
        let flow = &game.base.flow;
        let all = self.span == Span::All;
        let heading = if all { "So far" } else { "Every minute" };
        panel.text(x + 1, y, heading, CREAM);
        let ends = ENDS.map(|end| x + w - end);
        for (end, text) in ends.into_iter().zip(["Made", "Used", "Net"]) {
            panel.text_to(end, y, text, DIM);
        }
        let top = y + 13;
        if items.is_empty() {
            panel.well(x, top, w, h, 0x17121b);
            panel.inset(x, top, w, h);
            let middle = x + w / 2;
            let ever = game.items.iter().any(|(id, _)| flow.has(id, Span::All));
            let [first, second] = if !ever {
                [
                    "No machine makes anything yet",
                    "Put an auto drill on a node",
                ]
            } else {
                ["Nothing was made", "in this time"]
            };
            panel.text_mid(middle, top + h / 2 - 12, first, DIM);
            panel.text_mid(middle, top + h / 2 + 2, second, DIM);
            return;
        }
        let rate = |item: ItemId| {
            if all {
                flow.total(item).map(|sum| sum as f64)
            } else {
                flow.rate(item, self.span)
            }
        };
        let row = |&item: &ItemId| {
            let row = goods.row(game, item, &Line::new(1), true)?;
            Some(Row {
                count: String::new(),
                ..row
            })
        };
        // As many as fit, from the one that the wheel went to.
        let from = self.lists[0].first.min(items.len() - 1);
        let shown = &items[from..];
        let mut rows: Vec<Row> = shown.iter().filter_map(row).collect();
        while rows.len() > 1 && rows_height(&rows, ROW) > h {
            rows.pop();
        }
        let hidden = items.len() - rows.len();
        self.lists[0].rect = [x, top, w, h];
        self.lists[0].hidden = hidden;
        let w = if hidden > 0 { w - 7 } else { w };
        let ends = ENDS.map(|end| x + w - end);
        let places = places(&rows, x, top, ROW);
        let mut turned = None;
        for ((row, &item), [_, at]) in rows.iter_mut().zip(shown).zip(&places) {
            if !touch.hand.over([x, at - 1, w, ROW]) {
                continue;
            }
            row.picked = true;
            if touch.hand.clicked {
                turned = Some(item);
            }
        }
        panel.rows(x, top, w, &rows, ROW);
        if hidden > 0 {
            let bar = [x + w + 3, top, rows_height(&rows, ROW)];
            panel.scrollbar(bar, from, rows.len(), items.len());
        }
        // All on the same scale, so that they compare.
        let rates = items.iter().flat_map(|&item| rate(item));
        let most = rates.fold(1.0, f64::max);
        for (&item, [_, at]) in shown.iter().zip(places) {
            let [made, used] = rate(item);
            let line = at + (ROW - 8) / 2 - 1;
            if let Some(color) = self.lines.color(item).filter(|_| self.graph) {
                panel.rect(x, at - 1, 3, ROW, color);
            }
            let [left, wide] = BARS;
            let left = x + left;
            let color = match goods.color(item) {
                // It has to stand out from the ground behind it.
                0x454a5a => 0x7f88a4,
                color => color,
            };
            for (down, value, color) in [(2, made, color), (8, used, USED)] {
                let long = (value / most * f64::from(wide)).ceil() as i32;
                panel.veil(left, at + down, wide, 5, 0, 0.32);
                if value > 0.0 {
                    panel.rect(left, at + down, long, 5, color);
                    panel.veil(left, at + down, long, 1, WHITE, 0.4);
                }
            }
            let halts =
                |alert: &&Alert| alert.is_loud() && alert.cost.is_some_and(|cost| cost.0 == item);
            let halted = alerts.iter().any(|alert| halts(&alert));
            let say = |value: f64| {
                if all {
                    options::short(value as u64)
                } else {
                    graph::rate(goods, value)
                }
            };
            let color = |value: f64| if value > 0.0 { CREAM } else { DIM };
            let first = if halted { RED } else { color(made) };
            panel.text_to(ends[0], line, &say(made), first);
            panel.text_to(ends[1], line, &say(used), color(used));
            let net = made - used;
            let (text, color) = match say(net.abs()) {
                _ if net.abs() < 0.05 => ("0".to_owned(), DIM),
                text if net > 0.0 => (format!("+{text}"), GREEN),
                text => (format!("-{text}"), RED),
            };
            panel.text_to(ends[2], line, &text, color);
        }
        if let Some(item) = turned {
            // From the map it only leads there.
            if self.graph || self.lines.color(item).is_none() {
                let name = game.items.get(item).map_or("", |item| &item.name);
                self.lines.turn(item, name);
            }
            self.graph = true;
        }
    }

    /// What the player should do something about, `most` lines of it.
    fn needs(
        &mut self,
        panel: &mut Panel<'_>,
        goods: &Goods,
        alerts: &[Alert],
        touch: &mut Touch,
        [x, y, w, most]: [i32; 4],
    ) {
        panel.text(x + 1, y - 14, "Needs you", CREAM);
        let tall = most * LINE - 2;
        if alerts.is_empty() {
            panel.well(x, y, w, 20, 0x1d171f);
            panel.rect(x, y, 2, 20, WORKS);
            light(panel, x + 12, y + 8, WORKS);
            panel.text(x + 24, y + 6, "All is well", DIM);
            return;
        }
        let hidden = alerts.len().saturating_sub(most as usize);
        let list = &mut self.lists[1];
        list.rect = [x, y, w, tall];
        list.hidden = hidden;
        let from = list.first.min(hidden);
        let w = if hidden > 0 { w - 7 } else { w };
        if hidden > 0 {
            panel.scrollbar([x + w + 3, y, tall], from, most as usize, alerts.len());
        }
        let shown = alerts.iter().skip(from).take(most as usize);
        for (i, alert) in (0..).zip(shown) {
            let at = y + i * LINE;
            let first = alert.first();
            let picked = alert.reports.iter().any(|r| Some(r.at) == self.picked);
            let near = touch.hand.over([x, at, w, 20]);
            let bright = near || picked && !self.graph;
            let ground = if bright { 0x3a2a2e } else { 0x1d171f };
            panel.well(x, at, w, 20, ground);
            panel.rect(x, at, 2, 20, alert.color());
            let light = if first.muted { 0.5 } else { 1.0 };
            panel.lit_sprite(alert.icon, x + 6, at + 2, light);
            alarm(panel, x + 29, at + 6, alert.color());
            let color = match (first.muted, near) {
                (true, _) => DIM,
                (_, true) => WHITE,
                _ => CREAM,
            };
            panel.text(x + 38, at + 6, &alert.text, color);
            let end = x + w;
            if near {
                let text = if first.muted { "Unmute" } else { "Mute" };
                let wide = panel.canvas().width(text) + 14;
                let chip = [end - 3 - wide, at, wide, 19];
                let mutes = touch.press(chip, Order::Mute(first.at));
                panel.chip(end - 3, at, text, false, mutes);
                if touch.hand.clicked && !mutes {
                    // Again for the next one of its kind.
                    let now = alert.reports.iter().position(|r| Some(r.at) == self.picked);
                    let next = now.map_or(0, |now| (now + 1) % alert.reports.len());
                    self.picked = Some(alert.reports[next].at);
                    self.graph = false;
                    self.chart = None;
                }
            } else if first.muted {
                panel.text_to(end - 9, at + 6, "Muted", DIM);
            } else if let Some((item, rate)) = alert.cost {
                panel.sprite(goods.icon(item), end - 21, at + 1);
                panel.text_to(end - 23, at + 6, &lost(goods, rate), RED);
            } else if !first.urgent {
                panel.text_to(end - 9, at + 6, &alerts::since(first.ticks), DIM);
            }
        }
    }
}

/// The ores that are made when the window opens for the first time, up to three of
/// them.
fn first_lines(game: &Mine) -> Lines {
    let mut lines = Lines::default();
    let flow = &game.base.flow;
    let made = game.items.iter().filter(|(id, _)| flow.total(*id)[0] > 0);
    let mut made: Vec<_> = made.collect();
    // Those worth the most, and other things only if there are no ores.
    made.sort_by_key(|(_, item)| {
        let ore = item.kind.group == Some(Group::Ore);
        std::cmp::Reverse((ore, item.kind.worth))
    });
    let ores = made
        .iter()
        .filter(|(_, item)| item.kind.group == Some(Group::Ore))
        .count();
    for (id, item) in made.into_iter().take(ores.clamp(1, 3)) {
        lines.turn(id, &item.name);
    }
    lines
}

/// What a machine is and does, beside the mouse.
fn about(goods: &Goods, game: &Mine, station: &Station) -> String {
    let name = alerts::name(game, station);
    let makes = game.would_make(station);
    let makes = makes.map(|(item, rate)| {
        let what = label(game, item).to_lowercase();
        format!("{} {what} a minute", graph::rate(goods, rate))
    });
    match makes {
        Some(makes) => format!("{name}: {makes}"),
        None => name,
    }
}

/// A line around something on the map.
fn ring(panel: &mut Panel<'_>, [x, y, w, h]: [i32; 4], alpha: f32) {
    let color = over(WHITE, alpha);
    panel.round([x + 1, y, w - 2, 1], 0, color);
    panel.round([x + 1, y + h - 1, w - 2, 1], 0, color);
    panel.round([x, y + 1, 1, h - 2], 0, color);
    panel.round([x + w - 1, y + 1, 1, h - 2], 0, color);
}
