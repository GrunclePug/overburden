//! Short ducts from the picture of a machine to what meets it at the edge of its
//! tiles, where the picture doesn't reach that far.

use oxel_2d::glam::DVec2;
use oxel_2d::{Frame, srgb_rgb};
use oxel_tiles::{TilePos, Way};

use overburden::base::{Machine, Station};
use overburden::game::{Held, KIT, Mine};
use overburden::hatch::rim;

use crate::smoke::PIXEL;

/// The shades across a duct, from its top or left, as in its picture.
const DUCT: [u32; 6] = [0x17141f, 0xb9c4d0, 0x7d889a, 0x7d889a, 0x4a5162, 0x17141f];
/// And across the rim of its mouth, which is a pixel wider on both sides.
const RIM: [u32; 8] = [
    0x17141f, 0xaeb6c4, 0xb9c4d0, 0x7d889a, 0x7d889a, 0x4a5162, 0x1c1a28, 0x17141f,
];
const EDGE: u32 = 0x17141f;
const INSIDE: u32 = 0x59607a;
/// How many pixels a loader reaches beyond its own tile.
const REACH: u8 = 5;
/// The light on one that isn't there yet.
const GHOST: [f32; 4] = [1.0, 1.0, 1.0, 0.6];

/// How far the picture of a machine is from the edge of its tiles, in pixels: on both
/// sides from the top down, left before right, and at the top from left to right. Below
/// it stands on the ground.
fn gaps(machine: Machine) -> [&'static [u8]; 3] {
    let pod = &[18, 11, 8, 7, 2, 2, 2];
    match machine {
        Machine::Pod => [pod, pod, &[31, 12, 3, 3, 10, 31]],
        Machine::Furnace => [&[], &[], &[5, 5]],
        Machine::BlastFurnace => [&[9, 6, 4, 1], &[12, 1, 1, 1], &[7, 0, 5, 5]],
        Machine::Rig => [&[], &[], &[3, 8, 3]],
        Machine::Post => [&[3, 4, 1], &[3, 4, 1], &[1, 1]],
        _ => [&[], &[], &[]],
    }
}

/// How far a machine's picture is from a tile beside it, which is this way from it.
fn gap(station: &Station, pos: TilePos, way: Way) -> u8 {
    let [left, right, top] = gaps(station.machine);
    let (list, at) = match way {
        Way::Left => (left, pos.y - station.at.y),
        Way::Right => (right, pos.y - station.at.y),
        Way::Up => (top, pos.x - station.at.x),
        Way::Down => (&[][..], 0),
    };
    let at = usize::try_from(at).ok();
    at.and_then(|at| list.get(at)).copied().unwrap_or(0)
}

/// What meets a machine at the edge of its tiles.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Meets {
    /// A duct or a hatch, which the short one goes on from.
    Duct,
    /// Something that puts things in or takes them out by itself, so it has a mouth.
    Open,
}

/// What on a tile beside a machine meets it.
fn meets(game: &Mine, index: usize, pos: TilePos, way: Way, gap: u8) -> Option<Meets> {
    let base = &game.base;
    let mut there = base.stations.iter().filter(|station| station.at == pos);
    let joins = |small: &Station| match small.machine {
        Machine::Hatch if small.host == Some(index) => Some(Meets::Duct),
        machine if machine.is_loader() => {
            let reaches = gap > REACH && small.way.upright() == way.upright();
            reaches.then_some(Meets::Open)
        }
        _ => None,
    };
    let mut lanes = base.belts.lanes(pos);
    let ends = lanes.any(|lane| !lane.splits && lane.way == way.back());
    (index == 0 && base.ducts.has(pos))
        .then_some(Meets::Duct)
        .or_else(|| there.find_map(joins))
        .or_else(|| ends.then_some(Meets::Open))
}

/// What is in hand would meet a machine on the tile that it would go to.
fn would_meet(game: &Mine, index: usize, way: Way, gap: u8) -> Option<(TilePos, Meets)> {
    let base = &game.base;
    let (spot, meets) = match KIT[game.held].1 {
        Held::Machine(machine @ Machine::Hatch) => {
            let spot = game.site(machine);
            let joins = game.would_join(spot.0) == Some(index);
            (spot, joins.then_some(Meets::Duct))
        }
        Held::Machine(machine @ (Machine::Loader | Machine::SteelLoader)) => {
            let reaches = gap > REACH && base.way.upright() == way.upright();
            (game.site(machine), reaches.then_some(Meets::Open))
        }
        Held::Duct => (game.duct_spot()?, (index == 0).then_some(Meets::Duct)),
        Held::Belt(_) => {
            let ends = base.way == way.back();
            (game.belt_spot()?, ends.then_some(Meets::Open))
        }
        _ => return None,
    };
    let (spot, fits) = spot;
    meets.filter(|_| fits).map(|meets| (spot, meets))
}

/// Draws them all. The machines go over them.
pub fn draw(game: &Mine, tint: [f32; 4], frame: &mut Frame<'_>) {
    let (first, last) = frame.view.tiles();
    for (index, station) in game.base.stations.iter().enumerate() {
        let [w, h] = station.machine.size();
        let at = station.at;
        let shows =
            at.x + w >= first.x && at.x <= last.x + 1 && at.y + h >= first.y && at.y <= last.y + 1;
        if !shows || gaps(station.machine).iter().all(|gaps| gaps.is_empty()) {
            continue;
        }
        for (pos, way) in rim(station) {
            let gap = gap(station, pos, way);
            if gap == 0 {
                continue;
            }
            if let Some(meets) = meets(game, index, pos, way, gap) {
                neck(pos, way, gap, meets, tint, frame);
            } else if let Some((spot, meets)) = would_meet(game, index, way, gap)
                && spot == pos
            {
                neck(pos, way, gap, meets, GHOST, frame);
            }
        }
    }
}

/// The duct that goes `long` pixels into a machine's tiles from one beside it, which is
/// this way from the machine.
fn neck(pos: TilePos, way: Way, long: u8, meets: Meets, tint: [f32; 4], frame: &mut Frame<'_>) {
    let vector = |way: Way| {
        let (x, y) = way.step();
        DVec2::new(f64::from(x), f64::from(y))
    };
    let (out, across) = (vector(way), vector(way.turned()).abs());
    let edge = pos.center() - out * 0.5;
    // From so far in to so far in, and so far across, in pixels.
    let mut bar = |deep: [f64; 2], wide: [f64; 2], color: u32| {
        let place = |i: usize| edge + (across * wide[i] - out * deep[i]) * PIXEL;
        let (a, b) = (place(0), place(1));
        let [_, r, g, b8] = color.to_be_bytes();
        let color = srgb_rgb(r, g, b8);
        let color = std::array::from_fn(|part| color[part] * tint[part]);
        frame.rect(a.min(b), (b - a).abs(), color, 1.0);
    };
    let long = f64::from(long);
    for (at, color) in (0..).zip(DUCT) {
        let at = f64::from(at) - 3.0;
        bar([0.0, long], [at, at + 1.0], color);
    }
    let mut collar = |deep: f64| {
        bar([deep, deep + 3.0], [-4.0, 4.0], EDGE);
        for (at, color) in (0..).zip(RIM) {
            let at = f64::from(at) - 4.0;
            bar([deep + 1.0, deep + 2.0], [at, at + 1.0], color);
        }
        bar([deep + 2.0, deep + 3.0], [-3.0, 3.0], INSIDE);
    };
    if meets == Meets::Open {
        collar(0.0);
    }
}
