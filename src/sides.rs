//! The window of a splitter: what it does on each of its sides.

use oxel_inventory::ItemId;
use oxel_tiles::{Joint, Rank, Way};

use overburden::base::Order;
use overburden::game::{Act, Held, Mine};
use overburden::hatch::Pick;
use overburden::setup::{Sides, Sort, Sorter};

use crate::panel::{CREAM, GOLD, Panel, WHITE};
use crate::picker::{self, EDGE, Look, SIDE, called, goes, shelf};
use crate::stock::Goods;
use crate::widgets::{DIM, wrap};
use crate::windows::{Half, Offer, Touch, Windows};

/// The size that it wants.
pub const SIZE: [i32; 2] = [290, 256];

/// Where the picture of the splitter begins, and how large it is.
const TOP: i32 = 34;
const PLAN: i32 = 84;
/// How far the middle of a side is from the middle of that, and the arrow.
const OUT: i32 = 28;
const FLOW: i32 = 12;
/// Where the shelf begins.
const LIST: i32 = 138;
/// Ticks that each of several items shows.
pub const TURN: u32 = 45;
/// The lights of what goes first, what goes last, and what is shut.
const FIRST: [u32; 2] = [0xfff3b0, GOLD];
const LAST: [u32; 2] = [0xa9c6f5, 0x4f77bd];
const SHUT: [u32; 2] = [0xf7b3a2, 0xc2402f];
const OFF: [u32; 2] = [0x6d6478, 0x38323f];

/// The light of a rank. What takes turns has none.
pub fn light(rank: Rank) -> Option<[u32; 2]> {
    match rank {
        Rank::First => Some(FIRST),
        Rank::Even => None,
        Rank::Last => Some(LAST),
        Rank::Never => Some(SHUT),
    }
}

fn name(way: Way) -> &'static str {
    match way {
        Way::Up => "Top",
        Way::Right => "Right",
        Way::Down => "Bottom",
        Way::Left => "Left",
    }
}

/// How what is on a side leads. Things only come in from a hatch.
fn leading(game: &Mine, sorter: Sorter) -> Option<Joint> {
    if game.has_spout(sorter.at, sorter.side) {
        return Some(Joint::In);
    }
    game.base.belts.joint(sorter.at, sorter.side)
}

/// What a rank is called, and what it means.
fn meaning(rank: Rank, joint: Option<Joint>) -> (&'static str, &'static str) {
    let comes = joint == Some(Joint::In);
    match rank {
        Rank::First if comes => ("First", "Before the others"),
        Rank::First => ("First", "Everything till it clogs"),
        Rank::Even => ("Even", "Takes turns with others"),
        Rank::Last if comes => ("Last", "When no other has any"),
        Rank::Last => ("Overflow", "When the others are full"),
        Rank::Never if comes => ("None", "Nothing comes in here"),
        Rank::Never if joint == Some(Joint::Both) => ("None", "Nothing goes through"),
        Rank::Never => ("None", "Nothing leaves here"),
    }
}

/// What a click on something does, here or in the hold.
fn pick(game: &Mine, sorter: Sorter, pick: Pick) -> Offer {
    let sides = game.base.sides(sorter.at).unwrap_or_default();
    if leading(game, sorter) == Some(Joint::In) {
        return Err("Things only come in here".to_owned());
    }
    let shut = |way: Way| sides[way as usize].rank == Rank::Never;
    if shut(sorter.side) {
        return Err("Nothing leaves here".to_owned());
    }
    let only = &sides[sorter.side as usize].only;
    let name = called(game, pick);
    let text = match Look::of(game, only, pick) {
        Look::On => format!("No more {name} here"),
        Look::Within => format!("Let the others out here, but no {name}"),
        _ if only.is_empty() => format!("Let nothing but {name} out here"),
        _ => format!("Let {name} out here too"),
    };
    Ok((picker::order(pick), text))
}

/// The same for an item in the hold, if it is one that can be picked.
pub fn give(game: &Mine, sorter: Sorter, item: ItemId) -> Option<Offer> {
    goes(game, item).then(|| pick(game, sorter, Pick::Item(item)))
}

/// The buttons that copy settings and paste what was copied, if that fits here.
/// They end at `x`.
pub fn passing(
    panel: &mut Panel<'_>,
    goods: &Goods,
    touch: &mut Touch,
    [x, y]: [i32; 2],
    fits: bool,
) {
    let mut x = x;
    for (text, act, order, what) in [
        (
            "Paste",
            Act::Paste,
            Order::Paste,
            "Set it up as you copied it",
        ),
        ("Copy", Act::Copy, Order::Copy, "Copy how it is set up"),
    ] {
        if order == Order::Paste && !fits {
            continue;
        }
        let wide = panel.canvas().width(text) + 14;
        let hint = match goods.key(act) {
            Some(key) => format!("{what} ({key})"),
            None => what.to_owned(),
        };
        let near = touch.take_up([x - wide, y, wide, 19], Ok((order, hint)));
        x -= panel.chip(x, y, text, false, near) + 4;
    }
}

/// Whether what was copied goes on one of these.
pub fn fits(game: &Mine, kind: Held) -> bool {
    let copied = game.base.clip.as_ref();
    copied.is_some_and(|copied| copied.suits(kind))
}

/// A small arrow around a point.
fn arrow(panel: &mut Panel<'_>, [x, y]: [i32; 2], way: Way, color: u32) {
    let (dx, dy) = way.step();
    for i in 0..4 {
        let half = 3 - i;
        let [across, down] = if way.upright() { [half, 0] } else { [0, half] };
        let (x, y) = (x + dx * (i - 1), y + dy * (i - 1));
        panel.rect(x - across, y - down, 2 * across + 1, 2 * down + 1, color);
    }
}

/// Draws it. `age` is how many ticks it has been open.
pub fn draw(
    panel: &mut Panel<'_>,
    shown: &Goods,
    game: &Mine,
    touch: &mut Touch,
    rect: [i32; 4],
    (sorter, age): (Sorter, u32),
) {
    let [x, y, w, _] = rect;
    let sides = game.base.sides(sorter.at).unwrap_or_default();
    let joint = leading(game, sorter);
    let spout = game.has_spout(sorter.at, sorter.side);
    let corner = [x + EDGE, y + TOP];
    plan(panel, shown, game, touch, corner, (sorter, &sides, age));

    // What the picked side does.
    let side = &sides[sorter.side as usize];
    let left = x + EDGE + PLAN + 10;
    let wide = w - 2 * EDGE - PLAN - 10;
    let leads = match joint {
        Some(Joint::Out) => "leads out",
        Some(Joint::In) if spout => "from a hatch",
        Some(Joint::In) => "comes in",
        Some(Joint::Both) => "goes both ways",
        None => "no conveyor",
    };
    let title = format!("{}, {leads}", name(sorter.side));
    panel.text(left + 1, y + TOP + 2, &title, CREAM);
    // Two by two, with room for the lamps.
    let half = (wide - 4) / 2;
    for (at, rank) in (0..).zip(Rank::ALL) {
        let place = [left + at % 2 * (half + 4), y + TOP + 18 + at / 2 * 22, half];
        let rect = [place[0], place[1], place[2], 19];
        let on = side.rank == rank;
        let near = touch.hand.over(rect);
        if !on {
            touch.press(rect, Order::Rank(rank));
        }
        panel.page(place, "", on, near);
        let color = if on { WHITE } else { CREAM };
        let name = meaning(rank, joint).0;
        let light = light(rank);
        let lamp = if light.is_some() { 10 } else { 0 };
        let mid = place[0] + (half + lamp) / 2;
        panel.text_mid(mid, place[1] + 4, name, color);
        if let Some(light) = light {
            panel.lamp(
                mid - panel.canvas().width(name) / 2 - 11,
                place[1] + 6,
                light,
            );
        }
    }
    let about = match meaning(side.rank, joint).1 {
        _ if spout && side.rank != Rank::Never => "Whenever there is room",
        about => about,
    };
    let lines = wrap(panel.canvas(), about, wide);
    for (down, line) in (0..).zip(&lines) {
        panel.text(left + 1, y + TOP + 63 + down * 13, line, DIM);
    }

    // What leaves there.
    let shut = side.rank == Rank::Never;
    let comes = joint == Some(Joint::In);
    let free = side.only.is_empty();
    let keeps = |side: &Sort| side.rank != Rank::Never && side.keeps;
    let keeps = sides.iter().any(keeps);
    let text = match free {
        _ if shut => "Open this side again to filter it",
        _ if comes => "Pick a side that leads out to filter it",
        false => "Just these",
        true if keeps => "Anything that no other side keeps",
        true => "Takes anything. Pick what to filter.",
    };
    panel.text(x + EDGE + 1, y + LIST - 14, text, DIM);
    if !free && !comes && !shut {
        let at = [x + w - EDGE, y + LIST - 20];
        let wide = picker::anything(panel, touch, at, "Let everything through again");
        alone(panel, touch, [at[0] - wide - 4, at[1]], side.keeps);
    }
    let place = [x + EDGE, y + LIST, w - 2 * EDGE];
    shelf(panel, shown, touch, game, place, |one| {
        let look = if comes || shut {
            Look::Faint
        } else {
            Look::of(game, &side.only, one)
        };
        (look, pick(game, sorter, one))
    });

    let done = ("Done", shown.key(Act::Use), Vec::new());
    Windows::button(panel, touch, rect, Half::Left, done, Some(Order::Close));
    let turns = sides.iter().any(|side| *side != Default::default());
    let turn = ("Turn it", shown.key(Act::Other), Vec::new());
    let order = turns.then_some(Order::Twist);
    Windows::button(panel, touch, rect, Half::Right, turn, order);
}

/// The switch that keeps what a side is for off all the others, ending at `x`.
fn alone(panel: &mut Panel<'_>, touch: &mut Touch, at: [i32; 2], on: bool) {
    let hint = if on {
        "Let these out on other sides too"
    } else {
        "Send these nowhere else"
    };
    let offer = (Order::Alone(!on), hint.to_owned());
    switch(panel, touch, at, "Only here", on, offer);
}

/// A switch with a light that ends at `x`.
pub fn switch(
    panel: &mut Panel<'_>,
    touch: &mut Touch,
    [x, y]: [i32; 2],
    text: &str,
    on: bool,
    offer: (Order, String),
) {
    let wide = panel.canvas().width(text) + 24;
    let rect = [x - wide, y, wide, 19];
    let near = touch.take_up(rect, Ok(offer));
    panel.page([rect[0], y, wide], "", on, near);
    let color = if on { WHITE } else { CREAM };
    panel.text_mid(rect[0] + wide / 2 + 5, y + 4, text, color);
    panel.lamp(rect[0] + 6, y + 6, if on { FIRST } else { OFF });
}

/// The splitter with its four sides, to pick one.
fn plan(
    panel: &mut Panel<'_>,
    shown: &Goods,
    game: &Mine,
    touch: &mut Touch,
    [x, y]: [i32; 2],
    (sorter, sides, age): (Sorter, &Sides, u32),
) {
    panel.well(x, y, PLAN, PLAN, 0x100d16);
    panel.inset(x, y, PLAN, PLAN);
    let middle = [x + PLAN / 2, y + PLAN / 2];
    panel.sprite(shown.kit[splitter()], middle[0] - 8, middle[1] - 8);
    for way in Way::ALL {
        let side = &sides[way as usize];
        let joint = leading(
            game,
            Sorter {
                side: way,
                ..sorter
            },
        );
        let (dx, dy) = way.step();
        let at = [
            middle[0] + dx * OUT - SIDE / 2,
            middle[1] + dy * OUT - SIDE / 2,
        ];
        let flow = [middle[0] + dx * FLOW, middle[1] + dy * FLOW];
        let shut = side.rank == Rank::Never;
        match joint {
            _ if shut => {
                let [w, h] = if way.upright() { [9, 3] } else { [3, 9] };
                panel.rect(flow[0] - w / 2, flow[1] - h / 2, w, h, SHUT[1]);
            }
            Some(Joint::Out) => arrow(panel, flow, way, GOLD),
            Some(Joint::In) => arrow(panel, flow, way.back(), CREAM),
            Some(Joint::Both) => {
                let apart = [flow[0] + dy.abs() * 3, flow[1] + dx.abs() * 3];
                arrow(panel, apart, way, GOLD);
                let apart = [flow[0] - dy.abs() * 3, flow[1] - dx.abs() * 3];
                arrow(panel, apart, way.back(), CREAM);
            }
            None => {}
        }
        let picked = sorter.side == way;
        let rect = [at[0], at[1], SIDE, SIDE];
        let color = if picked { 0x4a3524 } else { 0x231d2c };
        panel.well(at[0], at[1], SIDE, SIDE, color);
        if touch.press(rect, Order::Side(way)) && !picked {
            panel.veil(at[0], at[1], SIDE, SIDE, WHITE, 0.15);
        }
        panel.inset(at[0], at[1], SIDE, SIDE);
        let comes = joint == Some(Joint::In);
        let names: Vec<ItemId> = side.only.picked(&game.items).collect();
        let count = names.len();
        if shut {
            let [x, y] = [at[0] + SIDE / 2, at[1] + SIDE / 2];
            for i in -4..=4 {
                panel.rect(x + i - 1, y + i - 1, 2, 2, SHUT[1]);
                panel.rect(x + i - 1, y - i - 1, 2, 2, SHUT[1]);
            }
        } else if comes || count == 0 {
            let text = match joint {
                Some(Joint::In) => "in",
                Some(_) => "any",
                None => "",
            };
            panel.text_mid(at[0] + SIDE / 2, at[1] + 8, text, DIM);
        } else {
            let turn = (age / TURN) as usize % count;
            let light = if joint.is_some() { 1.0 } else { 0.5 };
            let icon = shown.icon(names[turn]);
            panel.lit_sprite(icon, at[0] + 5, at[1] + 5, light);
            if count > 1 {
                panel.text_to(at[0] + SIDE - 2, at[1] + 15, &count.to_string(), CREAM);
            }
        }
        if let Some(light) = light(side.rank).filter(|_| !shut) {
            panel.lamp(at[0] + 1, at[1] + 1, light);
        }
        if picked {
            panel.ring(rect, GOLD);
        }
    }
}

/// The splitter in [`KIT`](overburden::game::KIT).
fn splitter() -> usize {
    use overburden::game::KIT;
    let mut kit = KIT.iter();
    kit.position(|(_, held)| *held == Held::Splitter)
        .unwrap_or(0)
}
