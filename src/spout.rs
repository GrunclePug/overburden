//! The window of a hatch: what it lets out of storage, and in which order.

use oxel_inventory::ItemId;
use oxel_tiles::Way;

use overburden::base::{Order, Station};
use overburden::game::{Act, Mine};
use overburden::hatch::{LINE, Pick};
use overburden::setup::members;

use crate::panel::{CREAM, GOLD, Panel, RED, WHITE};
use crate::picker::{self, EDGE, Look, SIDE, called, shelf};
use crate::sides::TURN;
use crate::stock::Goods;
use crate::widgets::DIM;
use crate::windows::{self, Half, Offer, Sight, Touch, Windows};

/// The size that it wants.
pub const SIZE: [i32; 2] = [290, 210];

/// Where the line and the shelf begin.
const TOP: i32 = 38;
const LIST: i32 = 92;
/// How far apart the places in the line are.
const STEP: i32 = 34;

/// What a click on an item in the hold does: it goes to storage.
pub fn give(game: &Mine, goods: &Goods, hatch: &Station, item: ItemId) -> Offer {
    if hatch.joined {
        windows::put(game, goods, 0, item)
    } else {
        Err("It isn't joined to the pod".to_owned())
    }
}

/// The items that a place in the line is about: those that storage has, if any.
fn about(game: &Mine, pick: Pick) -> (Vec<ItemId>, bool) {
    let all: Vec<ItemId> = match pick {
        Pick::Item(item) => vec![item],
        Pick::Any(group) => members(&game.items, group).map(|(item, _)| item).collect(),
    };
    let there: Vec<ItemId> = all
        .iter()
        .copied()
        .filter(|&item| game.stored(item) > 0)
        .collect();
    let some = !there.is_empty();
    (if some { there } else { all }, some)
}

/// What there is to say about a hatch, and whether it is in the way of its work.
pub fn state(game: &Mine, hatch: &Station) -> (String, bool) {
    let line = &hatch.outlet.line;
    if !hatch.joined {
        return ("It isn't joined to the pod".to_owned(), true);
    }
    if line.is_empty() {
        return ("Pick what it lets out of storage".to_owned(), false);
    }
    let leads = |way: Way| {
        let mut lanes = game.base.belts.lanes(way.after(hatch.at));
        lanes.any(|lane| !lane.splits && lane.way == way)
    };
    if !Way::ALL.into_iter().any(leads) {
        return ("Lead a conveyor away from it".to_owned(), false);
    }
    let none = line.iter().find(|&&pick| !about(game, pick).1);
    match none {
        Some(&pick) => (format!("Storage is out of {}", called(game, pick)), true),
        None => ("It lets these out in turn".to_owned(), false),
    }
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
        let (items, some) = about(game, pick);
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

    let (text, bad) = state(game, station);
    let color = match bad {
        true => RED,
        false if line.is_empty() => CREAM,
        false => DIM,
    };
    panel.text(x + EDGE + 1, y + LIST - 16, &text, color);
    if !line.is_empty() {
        let text = "Clear";
        let wide = panel.canvas().width(text) + 14;
        let at = [x + w - EDGE, y + LIST - 21];
        let offer = Ok((Order::Lock(None), "Let nothing out".to_owned()));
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
    Windows::button(panel, touch, rect, Half::Left, done, Some(Order::Close));
    let store = ("Store the hold", goods.key(Act::Other), Vec::new());
    let some = station.joined && !game.filling(0).is_empty();
    let order = some.then_some(Order::PutAll);
    Windows::button(panel, touch, rect, Half::Right, store, order);
}
