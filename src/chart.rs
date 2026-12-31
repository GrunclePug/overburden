//! The mine so far as a small picture, for the pause menu and the overview.

use oxel_tiles::glam::DVec2;
use oxel_tiles::{Kind, Noise, Shape, TilePos};

use overburden::base::Machine;
use overburden::game::Mine;
use overburden::world::{HEIGHT, SURFACE, WIDTH};

use crate::hud;
use crate::panel::ground;
use crate::steps::shows;

/// The dark of a tunnel.
const TUNNEL: u32 = 0x1c1922;
/// A conveyor.
const BELT: u32 = 0xc98a1e;
/// A duct.
const DUCT: u32 = 0x949bab;
/// Rows of sky over the surface.
const SKY: i32 = 28;

/// What stands in the mine, small enough for the map. Its foot is in the middle
/// of the last row.
const POD: [&str; 8] = [
    "..kkk..", ".kOook.", "kOyyyok", "koooook", "kGyygDk", "kGyygDk", "kDyyDDk", "kk.k.kk",
];
const FURNACE: [&str; 6] = [
    "...kkk.", "kkkkGk.", "kGGGGDk", "kGryrDk", "kGyYyDk", "kkkkkkk",
];
const BLAST: [&str; 8] = [
    "kkkkk..", "kOOok..", ".kGkkk.", ".kGgkGk", "kkOokGk", "kGGgkGk", "kGyYyDk", "kkkkkkk",
];
const WINCH: [&str; 7] = [
    "..kkk..", ".kGgDk.", "kkgOgkk", "kOOoodk", "kTkGktk", "kTkGktk", "kkkGkkk",
];
const LAB: [&str; 6] = [
    "kkk.k..", "kCck.kk", "kccOkgk", "kkOkkGk", "kGGGGDk", "kDkkkDk",
];
const RIG: [&str; 6] = [
    "kkkkkkk", "kOykyOk", "kookook", "kGkGkDk", "k.kDk.k", "...k...",
];
const POST: [&str; 6] = [
    ".kkkkk.", ".kGGDk.", "..kOk..", ".kkykk.", ".kGrDk.", ".kkkkk.",
];
/// A node that the robot has been near, in the colour of its ore and a lighter one.
const NODE: [&str; 7] = [
    "...k...", "..klk..", ".klmlk.", "klmmmmk", ".kmmmk.", "..kmk..", "...k...",
];
/// A winch's rails in its shaft.
const RAILS: u32 = 0x7d889a;

/// The colour of a character in those.
fn ink(ink: char) -> Option<u32> {
    Some(match ink {
        'k' => 0x1c1a28,
        'O' => 0xf7a64c,
        'o' => 0xd9722b,
        'G' => 0xb9c4d0,
        'g' => 0x7d889a,
        'D' => 0x4a5162,
        'T' => 0xb98246,
        't' => 0x8a5a2e,
        'd' => 0xa14a1c,
        'r' => 0xd8432a,
        'y' => 0xffd75e,
        'Y' => 0xfff3b0,
        'C' => 0xc8f8ff,
        'c' => 0x6cecff,
        _ => return None,
    })
}

/// The picture, worked out once for as long as the game is paused.
pub struct Chart {
    size: [i32; 2],
    /// How many tiles go into a pixel.
    scale: f64,
    /// The row of tiles at the top.
    first: i32,
    /// Pieces of one colour, a pixel high.
    runs: Vec<([i32; 3], u32)>,
    /// Where the robot is.
    pub robot: [i32; 2],
    /// Where the next layer begins, and how deep that is.
    pub next: Option<(i32, i32)>,
}

/// `color` with `share` of its brightness.
fn dim(color: u32, share: f32) -> u32 {
    let [_, r, g, b] = color.to_be_bytes();
    let part = |byte: u8| (f32::from(byte) * share).round().clamp(0.0, 255.0) as u8;
    u32::from_be_bytes([0, part(r), part(g), part(b)])
}

/// `color` with `share` of white in it.
fn pale(color: u32, share: f32) -> u32 {
    let [_, r, g, b] = color.to_be_bytes();
    let part = |byte: u8| {
        let byte = f32::from(byte);
        (byte + (255.0 - byte) * share).round() as u8
    };
    u32::from_be_bytes([0, part(r), part(g), part(b)])
}

impl Chart {
    /// Draws the part of the world around the robot at `size` pixels.
    pub fn new(game: &Mine, size: [i32; 2]) -> Self {
        Self::around(game, size, TilePos::at(game.body.pos).y)
    }

    /// The same with this row of tiles in its middle.
    pub fn around(game: &Mine, size: [i32; 2], row: i32) -> Self {
        let [w, h] = size;
        let scale = f64::from(WIDTH) / f64::from(w);
        let tall = (f64::from(h) * scale) as i32;
        let at = TilePos::at(game.body.pos);
        let lowest = i32::from(HEIGHT) - tall;
        let first = (row - tall / 2).clamp(SURFACE - SKY, lowest.max(SURFACE - SKY));
        let tile = |x: i32, y: i32| {
            let place = |i: i32| (f64::from(i) * scale) as i32;
            TilePos::new(place(x), first + place(y))
        };
        let pixel = |row: i32| (f64::from(row - first) / scale).round() as i32;

        // What each kind of tile looks like from afar.
        let ores: Vec<Kind> = game.strata.iter().flat_map(|l| l.ores.clone()).collect();
        let colors: Vec<u32> = game
            .tiles
            .iter()
            .map(|(kind, def)| match &*def.name {
                "torch" => 0xffd75e,
                "brick" => hud::color("brick"),
                name if ores.contains(&kind) => hud::color(name),
                name => ground(name).color(),
            })
            .collect();
        let grass = game.tiles.find("grass");
        let tops: Vec<i32> = (0..w).map(|x| top(game, tile(x, 0).x)).collect();

        let noise = Noise::new(6);
        let mut runs: Vec<([i32; 3], u32)> = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let pos = tile(x, y);
                let below = pos.y - tops[x as usize];
                let color = if below < 0 {
                    if pos.y < SURFACE - SKY / 2 {
                        0x4a8cde
                    } else {
                        0x86b2e8
                    }
                } else {
                    // Daylight shows a little of the ground, and what the robot
                    // passed is known. The rest keeps its secrets.
                    let known = game.seen.around(pos);
                    let light = known.max(1.0 - below as f32 / 14.0);
                    let color = look(game, pos, known > 0.35, &colors, &ores, grass);
                    let grain = 0.94 + 0.12 * noise.unit(x / 2, y / 2) as f32;
                    let steps = (light * 5.0).round() / 5.0;
                    dim(color, (0.26 + 0.74 * steps) * grain)
                };
                match runs.last_mut() {
                    Some(([from, row, wide], last))
                        if *row == y && *last == color && *from + *wide == x =>
                    {
                        *wide += 1;
                    }
                    _ => runs.push(([x, y, 1], color)),
                }
            }
        }
        for node in game.nodes.iter().filter(|node| shows(game, node)) {
            let color = colors[usize::from(node.ore.0)];
            let middle = node.middle();
            // An auto drill stands on top of its mark.
            let taken = (game.base.stations.iter()).any(|station| station.at == node.seat());
            let top = if taken {
                pixel(node.at.y) - 1
            } else {
                pixel(node.at.y) - 3
            };
            let left = (middle.x / scale) as i32 - 3;
            for (y, row) in (top..).zip(NODE) {
                for (x, letter) in (left..).zip(row.chars()) {
                    let color = match letter {
                        'k' => 0x100d16,
                        'l' => pale(color, 0.65),
                        'm' => pale(color, 0.2),
                        _ => continue,
                    };
                    if (0..w).contains(&x) && (0..h).contains(&y) {
                        runs.push(([x, y, 1], color));
                    }
                }
            }
        }
        let ducts = game.base.ducts.iter().map(|pos| (pos, DUCT));
        let belts = game.base.belts.iter().map(|(pos, _)| (pos, BELT));
        for (pos, color) in ducts.chain(belts) {
            let (x, y) = ((f64::from(pos.x) / scale) as i32, pixel(pos.y));
            if (0..w).contains(&x) && (0..h).contains(&y) {
                runs.push(([x, y, 1], color));
            }
        }
        for station in game.base.stations.iter().rev() {
            let mark: &[&str] = match station.machine {
                Machine::Pod => &POD,
                Machine::Furnace => &FURNACE,
                Machine::BlastFurnace => &BLAST,
                Machine::Winch => &WINCH,
                Machine::Lab => &LAB,
                Machine::Rig => &RIG,
                Machine::Post => &POST,
                Machine::Loader | Machine::SteelLoader | Machine::Hatch | Machine::Door => continue,
            };
            let foot = station.foot();
            let left = (foot.x / scale) as i32 - 3;
            if station.machine == Machine::Winch {
                let row = |down: i32| pixel(foot.y as i32 + down);
                let end = row(game.bottom(station) as i32).min(h);
                let rails = (row(0).max(0)..end).filter(|_| (0..w).contains(&(left + 3)));
                runs.extend(rails.map(|y| ([left + 3, y, 1], RAILS)));
            }
            let top = pixel(foot.y as i32) + 1 - mark.len() as i32;
            for (y, row) in (top..).zip(mark) {
                for (x, letter) in (left..).zip(row.chars()) {
                    let inside = (0..w).contains(&x) && (0..h).contains(&y);
                    if let Some(color) = ink(letter).filter(|_| inside) {
                        runs.push(([x, y, 1], color));
                    }
                }
            }
        }
        let next = game.strata.iter().find(|layer| layer.from > game.deepest);
        Self {
            size,
            scale,
            first,
            runs,
            robot: [(f64::from(at.x) / scale) as i32, pixel(at.y)],
            next: next
                .map(|layer| (pixel(SURFACE + layer.from), layer.from))
                .filter(|(y, _)| (0..h).contains(y)),
        }
    }

    pub fn size(&self) -> [i32; 2] {
        self.size
    }

    /// Where a place in the mine is, which may be above or below what it shows.
    pub fn place(&self, at: DVec2) -> [i32; 2] {
        let down = at.y - f64::from(self.first);
        [at.x, down].map(|part| (part / self.scale) as i32)
    }

    pub fn runs(&self) -> &[([i32; 3], u32)] {
        &self.runs
    }
}

/// The row of the topmost ground in column `x`, dug out or not.
fn top(game: &Mine, x: i32) -> i32 {
    let ground = |y: &i32| {
        let cell = game.grid.get(TilePos::new(x, *y));
        let solid = |kind| game.tiles.get(kind).shape == Shape::Solid;
        cell.is_some_and(|cell| solid(cell.back) || solid(cell.front))
    };
    (0..i32::from(HEIGHT)).find(ground).unwrap_or(SURFACE)
}

/// The colour of the tiles around one spot, of which the rarest wins.
fn look(
    game: &Mine,
    pos: TilePos,
    known: bool,
    colors: &[u32],
    ores: &[Kind],
    grass: Option<Kind>,
) -> u32 {
    let color = |kind: Kind| colors[usize::from(kind.0)];
    let cells = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(x, y)| game.grid.get(pos.offset(x, y)));
    let fronts = || cells.iter().flatten().map(|cell| cell.front);
    if fronts().any(|kind| Some(kind) == grass) {
        return 0x8fdc55;
    }
    let Some(cell) = cells[0] else {
        return TUNNEL;
    };
    if known {
        if let Some(ore) = fronts().find(|kind| ores.contains(kind)) {
            return color(ore);
        }
        if cell.front == Kind::AIR {
            return TUNNEL;
        }
        return color(cell.front);
    }
    // The wall behind is the layer's own rock, whatever is in front of it.
    color(if cell.back == Kind::AIR {
        cell.front
    } else {
        cell.back
    })
}
