//! The window of a splitter: what it does on each of its sides.

use oxel_inventory::ItemId;
use oxel_tiles::{Joint, Rank, Way};

use overburden::base::Order;
use overburden::game::{Act, Mine};
use overburden::setup::{Copied, Sides, Sorter};

use crate::panel::{CREAM, GOLD, Panel, WHITE};
use crate::picker::{ACROSS, EDGE, Pick, SIDE, STEP, chip, goods};
use crate::stock::{Goods, label};
use crate::widgets::{DIM, wrap};
use crate::windows::{Half, Offer, Touch, Windows, many};

/// The size that it wants.
pub const SIZE: [i32; 2] = [290, 256];

/// Where the picture of the splitter begins, and how large it is.
const TOP: i32 = 34;
const PLAN: i32 = 100;
/// How far the middle of a side is from the middle of that, and the arrow.
const OUT: i32 = 35;
const FLOW: i32 = 17;
/// Where the items begin.
const LIST: i32 = 162;
/// Ticks that each of several items shows.
const TURN: u32 = 45;
/// The lights of what goes first and what goes last.
const FIRST: [u32; 2] = [0xfff3b0, GOLD];
const LAST: [u32; 2] = [0xa9c6f5, 0x4f77bd];

/// The light of a rank. What takes turns has none.
pub fn light(rank: Rank) -> Option<[u32; 2]> {
    match rank {
        Rank::First => Some(FIRST),
        Rank::Even => None,
        Rank::Last => Some(LAST),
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

/// What a rank is called, and what it means.
fn meaning(rank: Rank, joint: Option<Joint>) -> (&'static str, &'static str) {
    let comes = joint == Some(Joint::In);
    match rank {
        Rank::First if comes => ("First", "Before the others"),
        Rank::First => ("First", "Everything till it clogs"),
        Rank::Even => ("Even", "Takes turns with others"),
        Rank::Last if comes => ("Last", "When no other has any"),
        Rank::Last => ("Overflow", "When the others are full"),
    }
}

/// What a click on an item does, here or in the hold.
pub fn pick(game: &Mine, sorter: Sorter, item: ItemId) -> Offer {
    let belts = &game.base.belts;
    let sides = belts.sides(sorter.at).unwrap_or_default();
    if belts.joint(sorter.at, sorter.side) == Some(Joint::In) {
        return Err("Things only come in here".to_owned());
    }
    let names = |way: Way| sides[way as usize].only.contains(&item);
    let others = Way::ALL
        .into_iter()
        .any(|way| way != sorter.side && names(way));
    let item_name = many(label(game, item));
    let text = match (names(sorter.side), others) {
        (true, true) => format!("Don't send {item_name} here"),
        (true, false) => format!("Let {item_name} go anywhere again"),
        (false, true) => format!("Send {item_name} here too"),
        (false, false) => format!("Send {item_name} only here"),
    };
    Ok((Order::Name(item), text))
}

/// The same for an item in the hold, if it is one that can be picked.
pub fn give(game: &Mine, sorter: Sorter, item: ItemId) -> Option<Offer> {
    let some = goods(game).any(|other| other == item);
    some.then(|| pick(game, sorter, item))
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

/// Whether what was copied goes on a splitter, or else on a loader.
pub fn fits(game: &Mine, splitter: bool) -> bool {
    let copied = game.base.copied.as_ref();
    copied.is_some_and(|copied| matches!(copied, Copied::Splitter(_)) == splitter)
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
    let belts = &game.base.belts;
    let sides = belts.sides(sorter.at).unwrap_or_default();
    let joint = belts.joint(sorter.at, sorter.side);
    let corner = [x + EDGE, y + TOP];
    plan(panel, shown, game, touch, corner, (sorter, &sides, age));

    // What the picked side does.
    let side = &sides[sorter.side as usize];
    let left = x + EDGE + PLAN + 10;
    let wide = w - 2 * EDGE - PLAN - 10;
    let leads = match joint {
        Some(Joint::Out) => "leads out",
        Some(Joint::In) => "comes in",
        Some(Joint::Both) => "goes both ways",
        None => "no conveyor",
    };
    let title = format!("{}, {leads}", name(sorter.side));
    panel.text(left + 1, y + TOP + 2, &title, CREAM);
    for (down, rank) in (0..).zip(Rank::ALL) {
        let place = [left, y + TOP + 17 + down * 21, wide];
        let on = side.rank == rank;
        let near = touch.hand.over([place[0], place[1], wide, 19]);
        if !on {
            touch.press([place[0], place[1], wide, 19], Order::Rank(rank));
        }
        panel.page(place, meaning(rank, joint).0, on, near);
        if let Some(light) = light(rank) {
            panel.lamp(left + 7, place[1] + 6, light);
        }
    }
    let about = meaning(side.rank, joint).1;
    let lines = wrap(panel.canvas(), about, wide);
    for (down, line) in (0..).zip(&lines) {
        panel.text(left + 1, y + TOP + 82 + down * 12, line, DIM);
    }

    // What leaves there.
    let comes = joint == Some(Joint::In);
    let free = side.only.is_empty();
    let sorts = sides.iter().any(|side| !side.only.is_empty());
    let text = match free {
        _ if comes => "Pick a side that leads out to filter it",
        false => "These only go here",
        true if sorts => "Anything no other side is for",
        true => "Takes anything. Pick what to filter.",
    };
    panel.text(x + EDGE + 1, y + LIST - 15, text, DIM);
    if !free && !comes {
        let text = "Anything";
        let wide = panel.canvas().width(text) + 14;
        let at = [x + w - EDGE, y + LIST - 20];
        let hint = "Let everything through again".to_owned();
        let offer = Ok((Order::Lock(None), hint));
        let near = touch.take_up([at[0] - wide, at[1], wide, 19], offer);
        panel.chip(at[0], at[1], text, false, near);
    }
    let first = x + (w - ACROSS * STEP + STEP - SIDE) / 2;
    for (at, item) in (0..).zip(goods(game)) {
        let place = [first + at % ACROSS * STEP, y + LIST + at / ACROSS * STEP];
        let on = side.only.contains(&item) && !comes;
        let pick = Pick {
            item,
            on,
            faint: comes || !free && !on,
            offer: pick(game, sorter, item),
        };
        chip(panel, shown, touch, place, game, pick);
    }

    let done = ("Done", shown.key(Act::Use), Vec::new());
    Windows::button(panel, touch, rect, Half::Left, done, Some(Order::Close));
    let turns = sides.iter().any(|side| *side != Default::default());
    let turn = ("Turn it", shown.key(Act::Other), Vec::new());
    let order = turns.then_some(Order::Twist);
    Windows::button(panel, touch, rect, Half::Right, turn, order);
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
        let joint = game.base.belts.joint(sorter.at, way);
        let (dx, dy) = way.step();
        let at = [
            middle[0] + dx * OUT - SIDE / 2,
            middle[1] + dy * OUT - SIDE / 2,
        ];
        let flow = [middle[0] + dx * FLOW, middle[1] + dy * FLOW];
        match joint {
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
        let count = side.only.len();
        if comes || count == 0 {
            let text = match joint {
                Some(Joint::In) => "in",
                Some(_) => "any",
                None => "",
            };
            panel.text_mid(at[0] + SIDE / 2, at[1] + 8, text, DIM);
        } else {
            let turn = (age / TURN) as usize % count;
            let light = if joint.is_some() { 1.0 } else { 0.5 };
            let icon = shown.icon(side.only[turn]);
            panel.lit_sprite(icon, at[0] + 5, at[1] + 5, light);
            if count > 1 {
                panel.text_to(at[0] + SIDE - 2, at[1] + 15, &count.to_string(), CREAM);
            }
        }
        if let Some(light) = light(side.rank) {
            panel.lamp(at[0] + 1, at[1] + 1, light);
        }
        if picked {
            panel.ring(rect, GOLD);
        }
    }
}

/// The splitter in [`KIT`](overburden::game::KIT).
fn splitter() -> usize {
    use overburden::game::{Held, KIT};
    let mut kit = KIT.iter();
    kit.position(|(_, held)| *held == Held::Splitter)
        .unwrap_or(0)
}
