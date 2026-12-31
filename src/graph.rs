//! A graph of what machines make a minute, for the overview of the mine.

use oxel_core::libm;
use oxel_inventory::ItemId;

use overburden::flow::{Flow, MINUTE, Span};
use overburden::game::Mine;
use overburden::trouble::Trouble;

use crate::alerts::alarm;
use crate::panel::{CREAM, Panel, RED, WHITE};
use crate::stock::Goods;
use crate::widgets::DIM;

/// The most lines at a time.
pub const LINES: usize = 5;
/// Their colours, which are far enough apart for everyone.
const COLORS: [u32; LINES] = [0xd8622a, 0x5b93e6, 0xbf9410, 0xb85fc0, 0x3f9e63];
/// The room around the lines: left, top, right and bottom.
const ROOM: [i32; 4] = [26, 33, 24, 18];
/// How far apart the pictures at the ends of two lines are, at least.
const APART: i32 = 15;
/// How tall a line of the tag is that says how much it was.
const ROW: i32 = 17;

/// What is on the graph, each with the number of its colour. It keeps that until it
/// is taken off.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lines(Vec<(ItemId, usize)>);

impl Lines {
    /// What color goes with an item, if it is on the graph.
    pub fn color(&self, item: ItemId) -> Option<u32> {
        let line = self.0.iter().find(|line| line.0 == item);
        line.map(|line| COLORS[line.1])
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Takes an item off, or puts it on in the place of the oldest one if there are
    /// too many. Copper gets the orange if it is free, iron the blue, and so on.
    pub fn turn(&mut self, item: ItemId, name: &str) {
        if let Some(at) = self.0.iter().position(|line| line.0 == item) {
            self.0.remove(at);
            return;
        }
        if self.0.len() == LINES {
            self.0.remove(0);
        }
        let likes = match name.trim_end_matches("_bar") {
            "copper" | "dirt" | "brick" => 0,
            "iron" | "deepstone" | "stone" => 1,
            "gold" => 2,
            "crystal" | "granite" | "lens" => 3,
            _ => 4,
        };
        let free = |color: &usize| self.0.iter().all(|line| line.1 != *color);
        let mut colors = [likes].into_iter().chain(0..LINES);
        if let Some(color) = colors.find(free) {
            self.0.push((item, color));
        }
    }
}

/// What is wrong, in two words.
pub fn brief(what: Trouble) -> &'static str {
    match what {
        Trouble::Cold => "No coal",
        Trouble::Full => "Full",
        Trouble::Hard => "Too hard",
        Trouble::Idle => "No ore",
        Trouble::Stuck(_) => "Stuck",
        Trouble::Low => "Low",
    }
}

/// How long ago something was, for the player.
pub fn ago(ticks: u64) -> String {
    let seconds = ticks / 60;
    match (seconds / 3600, seconds / 60 % 60) {
        (0, 0) => format!("{seconds} s"),
        (0, minutes) => format!("{minutes} min"),
        (hours, 0) => format!("{hours} h"),
        (hours, minutes) => format!("{hours} h {minutes} min"),
    }
}

/// A rate, for the player.
pub fn rate(goods: &Goods, rate: f64) -> String {
    if rate > 0.0 && rate < 9.95 {
        let text = format!("{rate:.1}");
        // A trace of something is not nothing.
        let text = if text == "0.0" {
            "0.1".to_owned()
        } else {
            text
        };
        text.trim_end_matches(".0").to_owned()
    } else {
        goods.number(rate.round() as u64)
    }
}

/// The distance between the lines across, for at most five up to `most`.
fn step(most: f64) -> f64 {
    let steps = [1.0, 2.0, 5.0].into_iter();
    let mut steps = (0..9).flat_map(|zeros| {
        let ten = libm::pow(10.0, f64::from(zeros));
        steps.clone().map(move |step| step * ten)
    });
    steps.find(|step| most / step <= 5.0).unwrap_or(1e9)
}

/// The graph's place on the canvas, and what it covers.
struct Plot {
    left: i32,
    right: i32,
    top: i32,
    base: i32,
    /// How much is at the top.
    most: f64,
    /// Ticks from the left end to the right one.
    reach: f64,
}

impl Plot {
    fn y(&self, value: f64) -> i32 {
        let tall = f64::from(self.base - self.top);
        self.base - (value / self.most * tall).round() as i32
    }

    fn x(&self, ago: f64) -> i32 {
        let wide = f64::from(self.right - self.left);
        self.right - (ago / self.reach * wide).round() as i32
    }

    /// How long ago a column was, in ticks.
    fn ago(&self, x: i32) -> f64 {
        f64::from(self.right - x) / f64::from(self.right - self.left) * self.reach
    }
}

/// How much a line says at a time, if it goes back that far.
fn at(points: &[[f64; 2]], [every, since]: [u64; 2], ago: f64, side: usize) -> Option<f64> {
    let last = points.len().checked_sub(1)?;
    let back = ((ago - since as f64) / every as f64).max(0.0);
    let whole = back.floor();
    let near = points[last.checked_sub(whole as usize)?][side];
    let part = back - whole;
    if part < 1e-9 {
        return Some(near);
    }
    let far = points[last.checked_sub(whole as usize + 1)?][side];
    Some(near + (far - near) * part)
}

/// Draws the graph of `lines` over `span`. `mouse` is where the player points.
pub fn draw(
    panel: &mut Panel<'_>,
    goods: &Goods,
    game: &Mine,
    [x, y, w, h]: [i32; 4],
    lines: &Lines,
    span: Span,
    mouse: Option<[i32; 2]>,
) {
    let flow: &Flow = &game.base.flow;
    panel.well(x, y, w, h, 0x17121b);
    panel.text(x + 6, y + 7, "Made a minute", DIM);
    let middle = x + w / 2;
    if lines.is_empty() || flow.ticks < 1200 {
        let ever = game.items.iter().any(|(id, _)| flow.has(id, Span::All));
        let [first, second] = if lines.is_empty() && ever {
            ["Click on something in the list", "to see it here"]
        } else {
            ["This fills up", "while the machines work"]
        };
        panel.text_mid(middle, y + h / 2 - 9, first, DIM);
        panel.text_mid(middle, y + h / 2 + 5, second, DIM);
        panel.inset(x, y, w, h);
        return;
    }
    // One alone also shows how much of it goes.
    let alone = lines.0.len() == 1;
    let sides = if alone { 2 } else { 1 };
    if alone {
        let text = "Used";
        let at = x + w - 6 - panel.canvas().width(text);
        panel.text(at, y + 7, text, DIM);
        for dot in 0..4 {
            panel.rect(at - 16 + dot * 3, y + 11, 2, 2, 0xcbbfca);
        }
    }
    let all: Vec<_> = lines
        .0
        .iter()
        .map(|&(item, color)| (item, COLORS[color], flow.line(item, span)))
        .collect();
    let every = flow.step(span);
    let values = all.iter().flat_map(|(_, _, points)| points);
    let most = values.flat_map(|point| point[..sides].iter());
    let most = most.fold(1.0, |most: f64, &value| most.max(value));
    let step = step(most);
    let [left, top, right, bottom] = ROOM;
    let plot = Plot {
        left: x + left,
        right: x + w - right,
        top: y + top,
        base: y + h - bottom,
        most: (most * 1.04).max(step),
        reach: flow.reach(span) as f64,
    };
    let wide = plot.right - plot.left;
    let mut value = 0.0;
    while value <= plot.most {
        let at = plot.y(value);
        let bright = if value == 0.0 { 0.3 } else { 0.12 };
        panel.veil(plot.left, at, wide, 1, WHITE, bright);
        panel.text_to(plot.left - 4, at - 4, &goods.number(value as u64), DIM);
        value += step;
    }
    let reach = flow.reach(span);
    panel.text(
        plot.left,
        plot.base + 7,
        &format!("{} ago", ago(reach)),
        DIM,
    );
    let half = plot.x(plot.reach / 2.0);
    panel.text_mid(half, plot.base + 7, &ago(reach / 2), DIM);
    panel.text_to(plot.right, plot.base + 7, "now", DIM);

    if alone {
        let (_, _, points) = &all[0];
        for px in (plot.left..plot.right).step_by(4) {
            if let Some(value) = at(points, every, plot.ago(px), 1) {
                panel.rect(px, plot.y(value) - 1, 2, 2, 0xcbbfca);
            }
        }
    }
    for (_, color, points) in &all {
        let mut last: Option<i32> = None;
        for px in plot.left..plot.right {
            let Some(value) = at(points, every, plot.ago(px), 0) else {
                continue;
            };
            let at = plot.y(value);
            let (from, to) = last.map_or((at, at), |last| (last.min(at), last.max(at)));
            panel.rect(px, from - 1, 1, to - from + 2, *color);
            last = Some(at);
        }
    }
    breaks(panel, flow, lines, &plot);
    // A picture at the end of each line tells them apart as well.
    let mut ends: Vec<(i32, ItemId)> = all
        .iter()
        .filter_map(|(item, _, points)| Some((plot.y(points.last()?[0]), *item)))
        .collect();
    ends.sort_by_key(|end| end.0);
    let most = plot.base + 1;
    for i in (0..ends.len()).rev() {
        let next = ends.get(i + 1).map_or(most, |next| next.0 - APART);
        ends[i].0 = ends[i].0.min(next);
    }
    for (at, item) in ends {
        panel.sprite(goods.icon(item), plot.right + 4, at - 8);
    }
    if let Some(mouse) = mouse {
        tell(panel, goods, [x, y, w], &plot, &all, (every, mouse));
    }
    panel.inset(x, y, w, h);
}

/// Marks where something on the graph stopped.
fn breaks(panel: &mut Panel<'_>, flow: &Flow, lines: &Lines, plot: &Plot) {
    let shows = |item| lines.color(item).is_some();
    // The first one can go on over the pictures at the ends.
    let mut free = plot.right + 22;
    for gap in flow.breaks.iter().rev().filter(|gap| shows(gap.item)) {
        let ago = flow.ticks.saturating_sub(gap.at) as f64;
        if ago > plot.reach {
            break;
        }
        let x = plot.x(ago);
        for down in (plot.top - 1..plot.base).step_by(4) {
            panel.veil(x, down, 1, 2, RED, 0.8);
        }
        alarm(panel, x, plot.top - 12, RED);
        // What it was, on the side where there is room for it.
        let text = brief(gap.what);
        let wide = panel.canvas().width(text);
        if x + 8 + wide < free {
            panel.text(x + 8, plot.top - 11, text, CREAM);
        } else if free > plot.right && x - 8 - wide > plot.left {
            panel.text_to(x - 8, plot.top - 11, text, CREAM);
            free = x - 14 - wide;
            continue;
        }
        free = x - 6;
    }
}

/// Says how much it was where the mouse is.
fn tell(
    panel: &mut Panel<'_>,
    goods: &Goods,
    [x, y, w]: [i32; 3],
    plot: &Plot,
    all: &[(ItemId, u32, Vec<[f64; 2]>)],
    (every, [mx, my]): ([u64; 2], [i32; 2]),
) {
    if !(plot.left..plot.right).contains(&mx) || !(plot.top - 14..plot.base + 4).contains(&my) {
        return;
    }
    let then = plot.ago(mx);
    let rows: Vec<_> = all
        .iter()
        .filter_map(|(item, color, points)| {
            Some((item, color, rate(goods, at(points, every, then, 0)?)))
        })
        .collect();
    if rows.is_empty() {
        return;
    }
    panel.veil(mx, plot.top, 1, plot.base - plot.top, WHITE, 0.4);
    let title = if (then as u64) < MINUTE / 60 {
        "Now".to_owned()
    } else {
        format!("{} ago", ago(then as u64))
    };
    let widths = rows.iter().map(|row| panel.canvas().width(&row.2) + 26);
    let wide = widths.fold(panel.canvas().width(&title), i32::max) + 14;
    let tall = 18 + ROW * rows.len() as i32;
    let left = if mx + 8 + wide < x + w {
        mx + 8
    } else {
        mx - 8 - wide
    };
    let top = (my - tall / 2).max(y + 2).min(plot.base - tall);
    panel.plate([left, top, wide, tall]);
    panel.text(left + 7, top + 5, &title, DIM);
    for (i, (item, color, text)) in (0..).zip(rows) {
        let at = top + 16 + i * ROW;
        panel.rect(left + 3, at + 1, 2, ROW - 3, *color);
        panel.sprite(goods.icon(*item), left + 7, at - 1);
        panel.text(left + 26, at + 3, &text, CREAM);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_keep_their_colors() {
        let mut lines = Lines::default();
        for (i, name) in ["copper", "copper_bar", "gold"].into_iter().enumerate() {
            lines.turn(ItemId(i as u32), name);
        }
        let colors: Vec<_> = (0..3).map(|i| lines.color(ItemId(i))).collect();
        assert_eq!(colors[0], Some(COLORS[0]));
        assert_eq!(colors[1], Some(COLORS[1]), "the orange is taken");
        assert_eq!(colors[2], Some(COLORS[2]));
        lines.turn(ItemId(0), "copper");
        assert_eq!(lines.color(ItemId(0)), None);
        assert_eq!(lines.color(ItemId(1)), Some(COLORS[1]));
        for i in 3..9 {
            lines.turn(ItemId(i), "coal");
        }
        assert_eq!(lines.0.len(), LINES);
    }

    #[test]
    fn a_line_is_read_between_its_points() {
        let points = [[0.0, 0.0], [10.0, 0.0], [20.0, 0.0]];
        for (ago, value) in [
            (0.0, Some(20.0)),
            (100.0, Some(20.0)),
            (400.0, Some(15.0)),
            (1300.0, Some(0.0)),
            (1301.0, None),
        ] {
            assert_eq!(at(&points, [600, 100], ago, 0), value, "{ago}");
        }
        assert_eq!(at(&[], [600, 0], 0.0, 0), None);
    }

    #[test]
    fn there_are_at_most_five_lines_across() {
        for (most, across) in [
            (1.0, 1.0),
            (6.0, 2.0),
            (21.0, 5.0),
            (45.0, 10.0),
            (900.0, 200.0),
        ] {
            assert_eq!(step(most), across, "{most}");
        }
    }

    #[test]
    fn times_are_short() {
        for (ticks, text) in [
            (0, "0 s"),
            (1800, "30 s"),
            (36_000, "10 min"),
            (216_000, "1 h"),
            (468_000, "2 h 10 min"),
        ] {
            assert_eq!(ago(ticks), text);
        }
    }
}
