//! The window of a hatch: what it lets out, and in which order.

use oxel_inventory::ItemId;
use oxel_tiles::Way;

use overburden::base::{Machine, Order, Station};
use overburden::game::{Act, Mine};
use overburden::hatch::{LINE, Pick, Stays};
use overburden::setup::members;

use crate::panel::{CREAM, GOLD, Panel, RED, WHITE};
use crate::picker::{self, EDGE, Look, SIDE, called, shelf};
use crate::sides::{TURN, switch};
use crate::stock::Goods;
use crate::widgets::DIM;
use crate::windows::{self, Half, Offer, Sight, Touch, Windows};

/// The size that it wants.
pub const SIZE: [i32; 2] = [290, 232];

/// Where the line and the shelf begin.
const TOP: i32 = 38;
const LIST: i32 = 114;
/// How far apart the places in the line are.
const STEP: i32 = 34;
/// How many ticks there are to read why something waits, before the next reason.
const READ: u32 = 150;

/// What to call a hatch, by what it is on.
pub fn title(game: &Mine, hatch: &Station) -> &'static str {
    match hatch.host.map(|host| game.base.stations[host].machine) {
        Some(Machine::Furnace) => "Furnace hatch",
        Some(Machine::Rig) => "Auto drill hatch",
        Some(Machine::Post) => "Charging post hatch",
        Some(_) => "Hatch",
        None => "Hatch, on nothing yet",
    }
}

/// What a click on an item in the hold does: it goes to storage.
pub fn give(game: &Mine, goods: &Goods, hatch: &Station, item: ItemId) -> Offer {
    match hatch.host {
        Some(0) => windows::put(game, goods, 0, item),
        Some(_) => Err("Open the machine itself to put this in".to_owned()),
        None => Err("It isn't on anything".to_owned()),
    }
}

/// The items that a place in the line of a hatch is about: those that it lets out of
/// storage now, if any.
fn about(game: &Mine, hatch: &Station, pick: Pick) -> (Vec<ItemId>, bool) {
    let all: Vec<ItemId> = match pick {
        Pick::Item(item) => vec![item],
        Pick::Any(group) => members(&game.items, group).map(|(item, _)| item).collect(),
    };
    let there: Vec<ItemId> = all
        .iter()
        .copied()
        .filter(|&item| game.stays(hatch, item).is_none())
        .collect();
    let some = !there.is_empty();
    (if some { there } else { all }, some)
}

/// What there is to say about a hatch, and whether it is in the way of its work.
fn state(game: &Mine, hatch: &Station, age: u32) -> (String, bool) {
    let line = &hatch.outlet.line;
    let Some(host) = hatch.host else {
        let text = "Put it on a machine, the pod or a duct";
        return (text.to_owned(), true);
    };
    let machine = game.base.stations[host].machine;
    if machine == Machine::Post {
        return ("It only takes coal in".to_owned(), false);
    }
    let pod = machine == Machine::Pod;
    if pod && line.is_empty() {
        return ("Pick what it lets out of storage".to_owned(), false);
    }
    let fills = |way| game.would_fill(hatch.at, way);
    if !Way::ALL.into_iter().any(fills) {
        return ("Begin a conveyor beside it".to_owned(), false);
    }
    if !pod {
        let name = machine.label().to_lowercase();
        let text = if line.is_empty() {
            format!("It lets out all that the {name} makes")
        } else {
            "It lets out nothing but these".to_owned()
        };
        return (text, false);
    }
    // One after the other, if there are several.
    let waits: Vec<_> = (line.iter())
        .filter_map(|&pick| wait(game, hatch, pick))
        .collect();
    let turn = (age / READ) as usize % waits.len().max(1);
    let free = || ("It lets these out in turn".to_owned(), false);
    waits.into_iter().nth(turn).unwrap_or_else(free)
}

/// Why nothing of a place in the line leaves, and whether something is missing.
fn wait(game: &Mine, hatch: &Station, pick: Pick) -> Option<(String, bool)> {
    let (items, some) = about(game, hatch, pick);
    if some {
        return None;
    }
    let name = called(game, pick);
    let mut stays = items.iter().filter_map(|&item| game.stays(hatch, item));
    Some(match stays.find(|&stays| stays != Stays::Gone) {
        // One item has a number, and a group may have some.
        Some(Stays::Kept(count)) if matches!(pick, Pick::Item(_)) => {
            (format!("Storage keeps the last {count} {name}"), false)
        }
        Some(Stays::Kept(_)) => (format!("Storage keeps the last {name}"), false),
        Some(Stays::Enough(made)) => {
            let made = called(game, Pick::Item(made));
            (format!("No {name}, there are enough {made}"), false)
        }
        _ => (format!("Storage is out of {name}"), true),
    })
}

/// Draws it. `age` is how many ticks it has been open.
pub fn draw(panel: &mut Panel<'_>, sight: Sight<'_>, touch: &mut Touch, rect: [i32; 4], age: u32) {
    let Sight {
        goods,
        game,
        station,
        ..
    } = sight;
    let [x, y, w, _] = rect;
    let line = &station.outlet.line;

    // The line, from left to right.
    let left = x + (w - LINE as i32 * STEP + STEP - SIDE) / 2;
    for at in 0..LINE {
        let place = [left + at as i32 * STEP, y + TOP, SIDE, SIDE];
        let [px, py, ..] = place;
        let Some(&pick) = line.get(at) else {
            panel.well(px, py, SIDE, SIDE, 0x100d16);
            panel.inset(px, py, SIDE, SIDE);
            let number = (at + 1).to_string();
            panel.text_mid(px + SIDE / 2, py + 8, &number, 0x4d4458);
            continue;
        };
        let (items, some) = about(game, station, pick);
        let some = some || station.host != Some(0);
        panel.well(px, py, SIDE, SIDE, 0x4a3524);
        let item = items.get((age / TURN) as usize % items.len().max(1));
        if let Some(kind) = item.and_then(|&item| game.items.get(item)) {
            panel.ground(place, goods.ground(&kind.kind), px, 0.5);
        }
        let hint = format!("Take {} out of the line", called(game, pick));
        if touch.take_up(place, Ok((Order::Cut(at), hint))) {
            panel.veil(px, py, SIDE, SIDE, WHITE, 0.2);
        }
        panel.inset(px, py, SIDE, SIDE);
        if let Some(&item) = item {
            let light = if some { 1.0 } else { 0.35 };
            panel.lit_sprite(goods.icon(item), px + 5, py + 5, light);
        }
        if let Pick::Any(_) = pick {
            panel.rect(px, py + SIDE - 2, SIDE, 2, GOLD);
        }
    }

    let (text, bad) = state(game, station, age);
    let color = match bad {
        true => RED,
        false if line.is_empty() => CREAM,
        false => DIM,
    };
    panel.text(x + EDGE + 1, y + LIST - 40, &text, color);
    if station.host == Some(0) {
        let keeps = !station.outlet.drains;
        let hint = if keeps {
            "Let these out whatever the limits are"
        } else {
            "Go by the limits that you set at the pod"
        };
        let text = "Keep to the limits";
        let wide = panel.canvas().width(text) + 24;
        let at = [x + EDGE + wide, y + LIST - 22];
        let offer = (Order::Drain(keeps), hint.to_owned());
        switch(panel, touch, at, text, keeps, offer);
    }
    if !line.is_empty() {
        let text = "Clear";
        let wide = panel.canvas().width(text) + 14;
        let at = [x + w - EDGE, y + LIST - 22];
        let hint = if station.host == Some(0) {
            "Let nothing out"
        } else {
            "Let everything out"
        };
        let offer = Ok((Order::Lock(None), hint.to_owned()));
        let near = touch.take_up([at[0] - wide, at[1], wide, 19], offer);
        panel.chip(at[0], at[1], text, false, near);
    }
    let place = [x + EDGE, y + LIST, w - 2 * EDGE];
    shelf(panel, goods, touch, game, place, |pick| {
        if line.len() == LINE {
            return (Look::Faint, Err("The line is full".to_owned()));
        }
        let text = format!("Add {} to the line", called(game, pick));
        (Look::Plain, Ok((picker::order(pick), text)))
    });

    let done = ("Done", goods.key(Act::Use), Vec::new());
    if station.host != Some(0) {
        Windows::button(panel, touch, rect, Half::Both, done, Some(Order::Close));
        return;
    }
    Windows::button(panel, touch, rect, Half::Left, done, Some(Order::Close));
    let store = ("Store the hold", goods.key(Act::Other), Vec::new());
    let some = !game.filling(0).is_empty();
    let order = some.then_some(Order::PutAll);
    Windows::button(panel, touch, rect, Half::Right, store, order);
}
