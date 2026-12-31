//! The ground: what it is made of, and how a seed lays it out.

use anyhow::Context as _;
use oxel_tiles::{Cell, Grid, Kind, Noise, TilePos, TileSet};
use serde::Deserialize;

use crate::node::{self, Node};

/// The world's width in tiles.
pub const WIDTH: u16 = 320;
/// The world's height in tiles.
pub const HEIGHT: u16 = 460;
/// The row the surface rolls around.
pub const SURFACE: i32 = 60;

/// How far the vein around a node is rich, in tiles, and by how much.
const RICH: f64 = 10.0;
const RICHER: f64 = 0.45;
/// How far from the middle of a node there are no caves.
const FIRM: f64 = 4.0;
/// The least distance between two nodes, in tiles.
const APART: f64 = 42.0;
/// How far nodes keep from where layers meet and from the sides of the world.
const EDGE: i32 = 17;
/// How far a node of the rock itself is from the nodes of anything else.
const CLEAR: f64 = 22.0;
/// How far those are from the middle of the world, where the pod comes down, and
/// how far the first of each kind is at most.
const BASE: i32 = 18;
const CLOSE: i32 = 48;
/// The columns below the pod between its feet. Nothing that can't be dug is ever in
/// them, all the way down, so that there is room for a shaft with conveyors.
const SHAFT: std::ops::Range<i32> = WIDTH as i32 / 2 - 2..WIDTH as i32 / 2 + 2;
/// The least distance of a node that was added later from any other.
const CLOSER: f64 = 28.0;

/// A layer as `layers.ron` writes it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct LayerDef {
    rock: String,
    from: i32,
    #[serde(default)]
    nodes: usize,
    #[serde(default)]
    ores: Vec<OreDef>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct OreDef {
    tile: String,
    vein: f64,
    cutoff: f64,
    nodes: usize,
    /// How many more there are than there once were. They go where the others leave
    /// room, so that those are where they always were.
    #[serde(default)]
    more: usize,
}

/// A layer with its tiles looked up.
struct Layer {
    rock: Kind,
    from: i32,
    /// How many nodes of the rock itself there are, and what those are made of.
    nodes: usize,
    node: Kind,
    ores: Vec<Ore>,
}

struct Ore {
    tile: Kind,
    /// What the nodes in it are made of.
    node: Kind,
    vein: f64,
    cutoff: f64,
    nodes: usize,
    more: usize,
    noise: Noise,
}

impl Ore {
    /// How much of it there is somewhere, from 0 to 1.
    fn rich(&self, x: f64, y: f64) -> f64 {
        self.noise.layered(x / self.vein, y / self.vein, 2)
    }
}

/// A layer of the ground, from the player's side.
#[derive(Clone, Debug, PartialEq)]
pub struct Stratum {
    /// What it is made of.
    pub rock: Kind,
    /// How many tiles below the grass it begins.
    pub from: i32,
    /// Whether there are nodes of the rock itself.
    pub endless: bool,
    /// What else is found in it.
    pub ores: Vec<Kind>,
}

impl Stratum {
    /// Everything that has nodes in it.
    pub fn endless(&self) -> impl Iterator<Item = Kind> {
        let rock = self.endless.then_some(self.rock);
        rock.into_iter().chain(self.ores.iter().copied())
    }
}

/// The kinds of tile there are.
///
/// # Errors
///
/// Returns an error if `tiles.ron` is not a valid set of tiles.
pub fn tiles() -> anyhow::Result<TileSet> {
    let defs = ron::from_str(include_str!("../assets/tiles.ron")).context("parse tiles.ron")?;
    TileSet::new(defs).context("read tiles.ron")
}

/// Looks up a kind of tile that the game depends on.
pub(crate) fn kind(tiles: &TileSet, name: &str) -> anyhow::Result<Kind> {
    tiles
        .find(name)
        .with_context(|| format!("no tile {name:?}"))
}

fn defs() -> anyhow::Result<Vec<LayerDef>> {
    ron::from_str(include_str!("../assets/layers.ron")).context("parse layers.ron")
}

/// The layers from the top down, without how their ores are spread.
///
/// # Errors
///
/// Returns an error if `layers.ron` is not a list of layers made of `tiles`.
pub fn strata(tiles: &TileSet) -> anyhow::Result<Vec<Stratum>> {
    defs()?
        .into_iter()
        .map(|def| {
            let ores = def.ores.iter().map(|ore| kind(tiles, &ore.tile));
            Ok(Stratum {
                rock: kind(tiles, &def.rock)?,
                from: def.from,
                endless: def.nodes > 0,
                ores: ores.collect::<anyhow::Result<_>>()?,
            })
        })
        .collect()
}

/// The layers, softest first.
fn layers(tiles: &TileSet, noise: Noise) -> anyhow::Result<Vec<Layer>> {
    let defs = defs()?;
    // Every ore has noise of its own.
    let mut streams = 10..;
    defs.into_iter()
        .map(|def| {
            let ores = def.ores.into_iter().zip(&mut streams).map(|(ore, id)| {
                Ok(Ore {
                    tile: kind(tiles, &ore.tile)?,
                    node: kind(tiles, &format!("{}_node", ore.tile))?,
                    vein: ore.vein,
                    cutoff: ore.cutoff,
                    nodes: ore.nodes,
                    more: ore.more,
                    noise: noise.fork(id),
                })
            });
            let rock = kind(tiles, &def.rock)?;
            let node = match def.nodes {
                0 => rock,
                _ => kind(tiles, &format!("{}_node", def.rock))?,
            };
            Ok(Layer {
                rock,
                from: def.from,
                nodes: def.nodes,
                node,
                ores: ores.collect::<anyhow::Result<_>>()?,
            })
        })
        .collect()
}

/// What the world with this seed is called.
pub fn name(seed: u64) -> String {
    const FIRST: [&str; 24] = [
        "Old", "Red", "Long", "Low", "Cold", "Grey", "Black", "Lost", "Stony", "Copper", "Rusty",
        "Dusty", "Broken", "Quiet", "Crooked", "Windy", "Iron", "Salt", "Bitter", "Lucky",
        "Silent", "Amber", "Far", "Deep",
    ];
    const LAST: [&str; 24] = [
        "Ridge", "Hollow", "Hill", "Gulch", "Flats", "Creek", "Bluff", "Pit", "Field", "Fork",
        "Pass", "Moor", "Vale", "Quarry", "Bend", "Drift", "Seam", "Shaft", "Crest", "Barrens",
        "Reach", "Basin", "Notch", "Mesa",
    ];
    let noise = Noise::new(seed);
    let pick = |id: i32| (noise.unit(id, -id) * 24.0) as usize % 24;
    format!("{} {}", FIRST[pick(1)], LAST[pick(2)])
}

/// The row of the topmost ground in column `x`.
pub(crate) fn surface(noise: Noise, x: i32) -> i32 {
    let hills = noise.fork(1).layered(f64::from(x) / 38.0, 0.5, 3);
    SURFACE + ((hills - 0.5) * 22.0).round() as i32
}

/// Whether there is a cave here.
fn hollow(noise: Noise, x: f64, y: f64) -> bool {
    let cave = noise.fork(3).layered(x / 26.0, y / 15.0, 3);
    (cave - 0.5).abs() < 0.028
}

/// Whether a node here would be in the shaft below the pod.
fn in_shaft(x: i32) -> bool {
    x < SHAFT.end && x + node::SIZE[0] > SHAFT.start
}

/// Picks a place for so many nodes of an ore: where its veins are richest, and at
/// least `apart` from the others.
fn ore_nodes(
    nodes: &mut Vec<Node>,
    (layers, index): (&[Layer], usize),
    ore: &Ore,
    (count, apart): (usize, f64),
    noise: Noise,
    tops: &[i32],
) {
    let from = layers[index].from;
    let end = layers.get(index + 1).map(|next| next.from);
    if count == 0 {
        return;
    }
    let mut places = Vec::new();
    let columns = (EDGE..i32::from(WIDTH) - EDGE).step_by(3);
    for x in columns.filter(|&x| !in_shaft(x)) {
        let top = tops[x as usize];
        let end = end.unwrap_or(i32::from(HEIGHT) - top);
        for depth in (from + EDGE..end - EDGE).step_by(3) {
            let at = TilePos::new(x, top + depth);
            let (x, y) = (f64::from(x), f64::from(at.y));
            if !hollow(noise, x, y) {
                places.push((ore.rich(x, y), at));
            }
        }
    }
    places.sort_by(|a, b| b.0.total_cmp(&a.0));
    let most = nodes.len() + count;
    for (_, at) in places {
        if nodes.len() == most {
            break;
        }
        let node = Node {
            at,
            ore: ore.tile,
            tile: ore.node,
        };
        let far = |other: &Node| other.middle().distance(node.middle()) >= apart;
        if nodes.iter().all(far) {
            nodes.push(node);
        }
    }
}

/// Picks a place for every node. `tops` is where the ground begins in every column.
/// Those of ore come first, then those of the rock itself, and then what was added
/// later, so that every node is where it always was.
fn nodes(layers: &[Layer], noise: Noise, tops: &[i32]) -> Vec<Node> {
    let mut nodes: Vec<Node> = Vec::new();
    for (index, layer) in layers.iter().enumerate() {
        for ore in &layer.ores {
            let count = (ore.nodes, APART);
            ore_nodes(&mut nodes, (layers, index), ore, count, noise, tops);
        }
    }
    let middle = i32::from(WIDTH) / 2;
    for (index, layer) in layers.iter().enumerate() {
        let next = layers.get(index + 1).map(|next| next.from);
        let end = next.unwrap_or(i32::from(HEIGHT) - SURFACE);
        let edge = EDGE.min((end - layer.from) / 3);
        let luck = noise.fork(40 + index as u64);
        let mut places = Vec::new();
        for x in (EDGE..i32::from(WIDTH) - EDGE).step_by(3) {
            for depth in (layer.from + edge..end - edge).step_by(3) {
                let at = TilePos::new(x, tops[x as usize] + depth);
                let open = hollow(noise, f64::from(x), f64::from(at.y));
                if !open && (x - middle).abs() >= BASE {
                    places.push((luck.unit(x, at.y), at));
                }
            }
        }
        places.sort_by(|a, b| b.0.total_cmp(&a.0));
        for count in 0..layer.nodes {
            let node = |at| Node {
                at,
                ore: layer.rock,
                tile: layer.node,
            };
            let mut spots = places.iter().map(|&(_, at)| node(at));
            let found = spots.find(|node| {
                let near = count > 0 || (node.at.x - middle).abs() <= CLOSE;
                near && nodes.iter().all(|other| {
                    let least = if other.ore == node.ore { APART } else { CLEAR };
                    other.middle().distance(node.middle()) >= least
                })
            });
            nodes.extend(found);
        }
    }
    for (index, layer) in layers.iter().enumerate() {
        for ore in &layer.ores {
            let count = (ore.more, CLOSER);
            ore_nodes(&mut nodes, (layers, index), ore, count, noise, tops);
        }
    }
    nodes
}

/// Fills the world from the top, layer by layer, with caves throughout, and
/// says where its nodes are.
pub(crate) fn generate(tiles: &TileSet, seed: u64) -> anyhow::Result<(Grid, Vec<Node>)> {
    let noise = Noise::new(seed);
    let layers = layers(tiles, noise)?;
    let first = layers.first().context("layers.ron has no layers")?;
    let grass = kind(tiles, "grass")?;
    let tops: Vec<i32> = (0..i32::from(WIDTH)).map(|x| surface(noise, x)).collect();
    let nodes = nodes(&layers, noise, &tops);
    let grid = Grid::generate(WIDTH, HEIGHT, |p| {
        let depth = p.y - tops[p.x as usize];
        if depth < 0 {
            return Cell::default();
        }
        let (x, y) = (f64::from(p.x), f64::from(p.y));
        // Layers meet along a rough line.
        let rough = (noise.fork(2).layered(x / 14.0, y / 14.0, 2) - 0.5) * 16.0;
        let at = f64::from(depth) + rough;
        let layer = layers
            .iter()
            .rev()
            .find(|layer| at >= f64::from(layer.from))
            .unwrap_or(first);
        let back = if depth == 0 { Kind::AIR } else { layer.rock };
        let near = nodes.iter().find_map(|node| {
            let away = node.middle().distance(p.center());
            (away < RICH).then_some((node, away))
        });
        if let Some((node, _)) = near.filter(|(node, _)| node.covers(p)) {
            let front = node.tile;
            return Cell { front, back };
        }
        let firm = near.is_some_and(|(_, away)| away < FIRM);
        if depth > 6 && !firm && hollow(noise, x, y) {
            return Cell {
                front: Kind::AIR,
                back,
            };
        }
        let ore = layer.ores.iter().find(|ore| {
            let more = near
                .filter(|(node, _)| node.ore == ore.tile)
                .map_or(0.0, |(_, away)| RICHER * (1.0 - away / RICH));
            ore.rich(x, y) > ore.cutoff - more
        });
        let front = match ore {
            _ if depth == 0 => grass,
            Some(ore) => ore.tile,
            None => layer.rock,
        };
        Cell { front, back }
    });
    Ok((grid, nodes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layers_go_down_and_get_harder() {
        let tiles = tiles().unwrap();
        let layers = layers(&tiles, Noise::new(0)).unwrap();
        assert_eq!(layers[0].from, 0, "the first layer starts at the grass");
        for pair in layers.windows(2) {
            let [upper, lower] = [&pair[0], &pair[1]].map(|layer| tiles.get(layer.rock));
            assert!(pair[0].from < pair[1].from, "{}", lower.name);
            assert!(upper.hardness < lower.hardness, "{}", lower.name);
            assert!(upper.tier <= lower.tier, "{}", lower.name);
        }
        for layer in &layers {
            for ore in &layer.ores {
                let name = &tiles.get(ore.tile).name;
                assert!(ore.vein > 0.0, "{name}");
                assert!((0.5..1.0).contains(&ore.cutoff), "{name}");
            }
        }
    }

    #[test]
    fn a_world_has_every_layer_and_ore() {
        let tiles = tiles().unwrap();
        let (grid, _) = generate(&tiles, 7).unwrap();
        let mut counts = vec![0; tiles.iter().count()];
        for y in 0..i32::from(HEIGHT) {
            for x in 0..i32::from(WIDTH) {
                let cell = grid.get(TilePos { x, y }).unwrap();
                counts[usize::from(cell.front.0)] += 1;
            }
        }
        for layer in layers(&tiles, Noise::new(7)).unwrap() {
            let ores = layer.ores.iter().map(|ore| ore.tile);
            for kind in ores.chain([layer.rock]) {
                let name = &tiles.get(kind).name;
                assert!(counts[usize::from(kind.0)] > 100, "{name} is missing");
            }
        }
    }

    #[test]
    fn nodes_are_rare_and_lie_in_rich_veins() {
        let tiles = tiles().unwrap();
        for seed in [0, 7, 250_790, 959_868] {
            let (grid, nodes) = generate(&tiles, seed).unwrap();
            let layers = layers(&tiles, Noise::new(seed)).unwrap();
            let front = |pos| grid.get(pos).map(|cell: Cell| cell.front);
            for ore in layers.iter().flat_map(|layer| &layer.ores) {
                let count = nodes.iter().filter(|node| node.ore == ore.tile).count();
                let name = &tiles.get(ore.tile).name;
                assert_eq!(count, ore.nodes + ore.more, "{seed}: {name}");
            }
            for layer in &layers {
                let own = || nodes.iter().filter(|node| node.ore == layer.rock);
                assert_eq!(own().count(), layer.nodes, "{seed}");
                let away = |node: &Node| (node.at.x - i32::from(WIDTH) / 2).abs();
                assert!(own().all(|node| away(node) >= BASE), "{seed}");
                assert!(layer.nodes == 0 || own().any(|node| away(node) <= CLOSE));
            }
            let first: usize = (layers.iter())
                .map(|layer| layer.nodes + layer.ores.iter().map(|ore| ore.nodes).sum::<usize>())
                .sum();
            for (i, node) in nodes.iter().enumerate() {
                let name = &tiles.get(node.ore).name;
                let shaft = node.tiles().any(|pos| SHAFT.contains(&pos.x));
                assert!(!shaft, "{seed}: {name} below the pod");
                assert_eq!(tiles.get(node.tile).name, format!("{name}_node"));
                assert!(node.tiles().all(|pos| front(pos) == Some(node.tile)));
                if layers.iter().any(|layer| layer.rock == node.ore) {
                    let apart = |other: &Node| other.middle().distance(node.middle());
                    assert!(nodes[..i].iter().all(|other| apart(other) >= CLEAR));
                    continue;
                }
                let around = (-6..=6).flat_map(|y| (-6..=6).map(move |x| node.at.offset(x, y)));
                let rich = around.filter(|&pos| front(pos) == Some(node.ore)).count();
                assert!(rich >= 30, "{seed}: only {rich} {name} at {:?}", node.at);
                let least = if i < first { APART } else { CLOSER };
                for other in &nodes[..i] {
                    assert!(other.middle().distance(node.middle()) >= least);
                }
            }
        }
    }
}
