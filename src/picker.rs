//! The window of a loader, which says what it takes.

use oxel_inventory::ItemId;
use oxel_tiles::TilePos;

use overburden::base::{Machine, Order};
use overburden::game::{Act, Held, KIT, Mine};

use crate::panel::{CREAM, GOLD, Panel, RED, WHITE};
use crate::stock::{Goods, label};
use crate::widgets::DIM;
use crate::windows::{Half, Offer, Sight, Touch, Windows, many};

/// The size that it wants.
pub const SIZE: [i32; 2] = [290, 180];

const EDGE: i32 = 10;
/// Where the picture and the items begin.
const TOP: i32 = 36;
const LIST: i32 = 78;
/// How large the place of an item is, how far apart they are, and how many are
/// beside each other.
const SIDE: i32 = 26;
const STEP: i32 = 30;
const ACROSS: i32 = 9;

/// What a loader can be told to take: everything but what the robot puts down.
fn goods(game: &Mine) -> impl Iterator<Item = ItemId> {
    let placed = |item: &ItemId| {
        let held =
            |kit: &(&str, Held)| matches!(kit.1, Held::Tool(_) | Held::Torch | Held::Nothing);
        let mut kit = (0..KIT.len()).filter(|&i| !held(&KIT[i]));
        kit.any(|index| game.item_of(index) == Some(*item))
    };
    let items = game.items.iter().map(|(id, _)| id);
    items.filter(move |item| !placed(item))
}

/// What a click on an item does.
pub fn pick(game: &Mine, picked: Option<ItemId>, item: ItemId) -> Offer {
    Ok(if picked == Some(item) {
        (Order::Lock(None), "Take anything again".to_owned())
    } else {
        let name = many(label(game, item));
        (Order::Lock(Some(item)), format!("Only take {name}"))
    })
}

/// What stands on a tile, to say where a loader takes from and puts things.
fn there(game: &Mine, pos: TilePos) -> Option<&'static str> {
    let mut stations = game.base.stations.iter();
    if let Some(station) = stations.find(|station| station.covers(pos)) {
        return Some(station.machine.label());
    }
    let mut lanes = game.base.belts.lanes(pos);
    let lane = lanes.next()?;
    Some(if lane.splits { "Splitter" } else { "Conveyor" })
}

/// Whether a loader can't do anything until the player picks an item.
pub fn waits(game: &Mine, from: TilePos, picked: Option<ItemId>) -> bool {
    let mut stations = game.base.stations.iter();
    let pod = stations.any(|station| station.machine == Machine::Pod && station.covers(from));
    pod && picked.is_none()
}

/// Draws it.
pub fn draw(panel: &mut Panel<'_>, sight: Sight<'_>, touch: &mut Touch, rect: [i32; 4]) {
    let Sight {
        goods: shown,
        game,
        station,
        ..
    } = sight;
    let [x, y, w, _] = rect;
    let picked = station.picks(&game.items);
    let ends = station.ends();

    // From where to where, on a dark line.
    let line = [x + EDGE, y + TOP, w - 2 * EDGE, 20];
    panel.well(line[0], line[1], line[2], line[3], 0x100d16);
    panel.inset(line[0], line[1], line[2], line[3]);
    let middle = x + w / 2;
    for (step, light) in [(-5, 0.45), (0, 0.7), (5, 1.0)] {
        for (down, out) in [(0, 0), (1, 1), (2, 2), (3, 1), (4, 0)] {
            panel.veil(middle + step + out, line[1] + 8 + down, 2, 1, GOLD, light);
        }
    }
    let name = |end: usize| there(game, ends[end]);
    let color = |name: Option<&str>| if name.is_some() { CREAM } else { DIM };
    let from = name(0).unwrap_or("Nothing");
    panel.text(line[0] + 8, line[1] + 5, from, color(name(0)));
    let to = name(1).unwrap_or("Nothing");
    panel.text_to(line[0] + line[2] - 8, line[1] + 5, to, color(name(1)));

    let (text, color) = match picked {
        _ if waits(game, ends[0], picked) => ("Pick what it takes out of storage", RED),
        Some(_) => ("It only takes what is picked", DIM),
        None => ("It takes whatever there is a use for", DIM),
    };
    panel.text(x + EDGE + 1, y + LIST - 16, text, color);

    let left = x + (w - ACROSS * STEP + STEP - SIDE) / 2;
    for (at, item) in (0..).zip(goods(game)) {
        let (px, py) = (left + at % ACROSS * STEP, y + LIST + at / ACROSS * STEP);
        chip(panel, shown, touch, [px, py], (item, picked), game);
    }

    let key = shown.key(Act::Use);
    Windows::button(
        panel,
        touch,
        rect,
        Half::Left,
        ("Done", key, Vec::new()),
        Some(Order::Close),
    );
    let key = shown.key(Act::Other);
    let turn = ("Turn it", key, Vec::new());
    Windows::button(panel, touch, rect, Half::Right, turn, Some(Order::Twist));
}

/// The place of one item.
fn chip(
    panel: &mut Panel<'_>,
    goods: &Goods,
    touch: &mut Touch,
    [x, y]: [i32; 2],
    (item, picked): (ItemId, Option<ItemId>),
    game: &Mine,
) {
    let on = picked == Some(item);
    panel.well(x, y, SIDE, SIDE, if on { 0x4a3524 } else { 0x15111c });
    if let Some(item) = game.items.get(item).filter(|_| on) {
        panel.ground([x, y, SIDE, SIDE], goods.ground(&item.kind), x, 0.5);
    }
    if touch.take_up([x, y, SIDE, SIDE], pick(game, picked, item)) {
        panel.veil(x, y, SIDE, SIDE, WHITE, 0.2);
    }
    panel.inset(x, y, SIDE, SIDE);
    let light = if on || picked.is_none() { 1.0 } else { 0.4 };
    panel.lit_sprite(goods.icon(item), x + 5, y + 5, light);
    if on {
        for [x, y, w, h] in [
            [x, y, SIDE, 1],
            [x, y + SIDE - 1, SIDE, 1],
            [x, y, 1, SIDE],
            [x + SIDE - 1, y, 1, SIDE],
        ] {
            panel.rect(x, y, w, h, GOLD);
        }
    }
}
