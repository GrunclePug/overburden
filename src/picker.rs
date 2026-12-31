//! The window of a loader, which says what it takes, and the shelf of groups and
//! items that every filter is picked from.

use oxel_inventory::{Filter, ItemId};
use oxel_tiles::TilePos;

use overburden::base::{Machine, Order, Station};
use overburden::game::{Act, Mine};
use overburden::hatch::Pick;
use overburden::items::Group;
use overburden::setup::members;

use crate::panel::{CREAM, GOLD, Panel, RED, WHITE, ink};
use crate::stock::{Goods, label};
use crate::widgets::DIM;
use crate::windows::{Half, Offer, Sight, Touch, Windows, many};

/// The size that it wants.
pub const SIZE: [i32; 2] = [290, 196];

pub const EDGE: i32 = 10;
/// Where the picture and the shelf begin.
const TOP: i32 = 36;
const LIST: i32 = 78;
/// How large the place of an item is, and how far apart they are.
pub const SIDE: i32 = 26;
const STEP: i32 = 29;
/// How tall the name of a group is above its items, how far the next group is
/// beside it, and where the next row of them begins.
const HEAD: i32 = 13;
const GAP: i32 = 8;
const DOWN: i32 = HEAD + 1 + SIDE + 3;

/// Whether filters can pick it: everything but what the robot puts down.
pub fn goes(game: &Mine, item: ItemId) -> bool {
    let item = game.items.get(item);
    item.is_some_and(|item| item.kind.group.is_some())
}

/// What one is called in a sentence.
pub fn called(game: &Mine, pick: Pick) -> String {
    match pick {
        Pick::Item(item) => many(label(game, item)),
        Pick::Any(group) => group.label().to_lowercase(),
    }
}

/// How something on the shelf looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Plain,
    /// It is picked.
    On,
    /// The group that it is in is.
    Within,
    /// Others are.
    Faint,
}

impl Look {
    /// How it looks if this is what is picked.
    pub fn of(game: &Mine, filter: &Filter, pick: Pick) -> Self {
        let on = match pick {
            Pick::Item(item) => filter.has(item),
            Pick::Any(group) => filter.has_tag(group.tag()),
        };
        match pick {
            _ if on => Self::On,
            Pick::Item(item) if filter.names(&game.items, item) => Self::Within,
            _ if filter.is_empty() => Self::Plain,
            _ => Self::Faint,
        }
    }
}

/// The order that picks something, or no longer.
pub fn order(pick: Pick) -> Order {
    match pick {
        Pick::Item(item) => Order::Name(item),
        Pick::Any(group) => Order::Group(group),
    }
}

/// What a click on something does.
fn pick(game: &Mine, filter: &Filter, pick: Pick) -> Offer {
    let name = called(game, pick);
    let mut rest = filter.clone();
    let last = match pick {
        Pick::Item(item) => !rest.toggle(item) && rest.is_empty(),
        Pick::Any(group) => !rest.toggle_tag(group.tag()) && rest.is_empty(),
    };
    let text = match Look::of(game, filter, pick) {
        Look::On if last => "Take anything again".to_owned(),
        Look::On => format!("Don't take {name}"),
        Look::Within => format!("Take the others, but no {name}"),
        Look::Plain => format!("Only take {name}"),
        Look::Faint => format!("Take {name} too"),
    };
    Ok((order(pick), text))
}

/// The same for an item in the hold, if it is one that can be picked.
pub fn give(game: &Mine, loader: &Station, item: ItemId) -> Option<Offer> {
    goes(game, item).then(|| pick(game, &loader.filter(), Pick::Item(item)))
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

/// Why a loader can't do anything until the player does.
pub fn waits(game: &Mine, loader: &Station) -> Option<&'static str> {
    let at = |pos: TilePos| {
        let mut stations = game.base.stations.iter();
        stations.find(|station| station.covers(pos))
    };
    let hatch = |station: &Station| station.machine == Machine::Hatch;
    let ends = loader.ends().map(at);
    if ends
        .iter()
        .flatten()
        .any(|end| hatch(end) && end.host.is_none())
    {
        return Some("Its hatch is on nothing");
    }
    let stores = |station: &Station| station.host == Some(0) || station.machine == Machine::Pod;
    let needs = ends[0].is_some_and(stores) && loader.filter().is_empty();
    needs.then_some("Pick what it takes out of storage")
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
    let filter = station.filter();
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

    let (text, color) = match waits(game, station) {
        Some(text) => (text, RED),
        None if filter.is_empty() => ("It takes whatever there is a use for", DIM),
        None => ("It only takes what is picked", DIM),
    };
    panel.text(x + EDGE + 1, y + LIST - 16, text, color);
    if !filter.is_empty() {
        anything(
            panel,
            touch,
            [x + w - EDGE, y + LIST - 21],
            "Take anything again",
        );
    }
    let place = [x + EDGE, y + LIST, w - 2 * EDGE];
    shelf(panel, shown, touch, game, place, |one| {
        let offer = pick(game, &filter, one);
        (Look::of(game, &filter, one), offer)
    });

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

/// The chip that ends a filter. Its right edge is at `x`.
pub fn anything(panel: &mut Panel<'_>, touch: &mut Touch, [x, y]: [i32; 2], hint: &str) -> i32 {
    let text = "Anything";
    let wide = panel.canvas().width(text) + 14;
    let offer = Ok((Order::Lock(None), hint.to_owned()));
    let near = touch.take_up([x - wide, y, wide, 19], offer);
    panel.chip(x, y, text, false, near)
}

/// What a group has on the shelf. No machine makes most bricks, so they would only
/// be in the way there. Those in the hold can still be picked with a click.
fn shown(game: &Mine, group: Group) -> Vec<ItemId> {
    let made = |item| game.recipes.iter().any(|recipe| recipe.makes.0 == item);
    let all = members(&game.items, group).map(|(item, _)| item);
    all.filter(|&item| group != Group::Brick || made(item))
        .collect()
}

/// How wide so many items are.
fn across(items: usize) -> i32 {
    items as i32 * STEP - STEP + SIDE
}

/// Everything there is to pick, each group with its name above it. `look` says how
/// something looks and what a click on it does.
pub fn shelf(
    panel: &mut Panel<'_>,
    goods: &Goods,
    touch: &mut Touch,
    game: &Mine,
    [x, y, w]: [i32; 3],
    look: impl Fn(Pick) -> (Look, Offer),
) {
    let [mut left, mut top] = [x, y];
    for group in Group::ALL {
        let items = shown(game, group);
        if items.is_empty() {
            continue;
        }
        let row = across(items.len());
        let wide = row.max(panel.canvas().width(group.label()));
        if left > x && left + wide > x + w {
            [left, top] = [x, top + DOWN];
        }
        let (how, offer) = look(Pick::Any(group));
        head(panel, touch, [left, top, wide], group.label(), how, offer);
        for (at, item) in (0..).zip(items) {
            let place = [left + (wide - row) / 2 + at * STEP, top + HEAD + 1];
            let (how, offer) = look(Pick::Item(item));
            chip(panel, goods, touch, place, game, (item, how), offer);
        }
        left += wide + GAP;
    }
}

/// The name of a group, which picks all of it.
fn head(
    panel: &mut Panel<'_>,
    touch: &mut Touch,
    [x, y, w]: [i32; 3],
    name: &str,
    look: Look,
    offer: Offer,
) {
    let on = look == Look::On;
    let near = touch.take_up([x - 1, y, w + 2, HEAD], offer);
    let color = if on { 0xd9722b } else { 0x3a3142 };
    panel.round([x - 1, y, w + 2, HEAD], 2, ink(color));
    if near {
        panel.veil(x, y + 1, w, HEAD - 2, WHITE, 0.15);
    }
    let color = match (look, near) {
        (Look::On, _) => WHITE,
        (Look::Faint, false) => DIM,
        _ => CREAM,
    };
    panel.text_mid(x + w / 2, y + 1, name, color);
}

/// The place of one item.
fn chip(
    panel: &mut Panel<'_>,
    goods: &Goods,
    touch: &mut Touch,
    [x, y]: [i32; 2],
    game: &Mine,
    (item, look): (ItemId, Look),
    offer: Offer,
) {
    let on = matches!(look, Look::On | Look::Within);
    panel.well(x, y, SIDE, SIDE, if on { 0x4a3524 } else { 0x15111c });
    if let Some(item) = game.items.get(item).filter(|_| on) {
        panel.ground([x, y, SIDE, SIDE], goods.ground(&item.kind), x, 0.5);
    }
    if touch.take_up([x, y, SIDE, SIDE], offer) {
        panel.veil(x, y, SIDE, SIDE, WHITE, 0.2);
    }
    panel.inset(x, y, SIDE, SIDE);
    let light = if look == Look::Faint { 0.4 } else { 1.0 };
    panel.lit_sprite(goods.icon(item), x + 5, y + 5, light);
    match look {
        Look::On => panel.ring([x, y, SIDE, SIDE], GOLD),
        // The line of its group goes under them.
        Look::Within => panel.rect(x, y + SIDE - 2, SIDE, 2, GOLD),
        Look::Plain | Look::Faint => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxel_core::SimRunner;

    #[test]
    fn the_shelf_has_two_rows() {
        let game = SimRunner::<Mine>::new(1).unwrap().game;
        let wide = Group::ALL.map(|group| across(shown(&game, group).len()));
        for row in [&wide[..3], &wide[3..]] {
            let all = row.iter().sum::<i32>() + (row.len() as i32 - 1) * GAP;
            assert!(all <= SIZE[0] - 2 * EDGE, "{wide:?}");
        }
        // They end above the buttons.
        assert!(LIST + 2 * DOWN <= SIZE[1] - 28);
    }
}
