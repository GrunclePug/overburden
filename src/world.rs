//! The ground: what it is made of, and how a seed lays it out.

use anyhow::Context as _;
use oxel_tiles::{Cell, Grid, Kind, Noise, TileSet};
use serde::Deserialize;

/// The world's width in tiles.
pub const WIDTH: u16 = 320;
/// The world's height in tiles.
pub const HEIGHT: u16 = 460;
/// The row the surface rolls around.
pub const SURFACE: i32 = 60;

/// A layer as `layers.ron` writes it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct LayerDef {
    rock: String,
    from: i32,
    #[serde(default)]
    ores: Vec<OreDef>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct OreDef {
    tile: String,
    vein: f64,
    cutoff: f64,
}

/// A layer with its tiles looked up.
struct Layer {
    rock: Kind,
    from: i32,
    ores: Vec<Ore>,
}

struct Ore {
    tile: Kind,
    vein: f64,
    cutoff: f64,
    noise: Noise,
}

/// A layer of the ground, from the player's side.
#[derive(Clone, Debug, PartialEq)]
pub struct Stratum {
    /// What it is made of.
    pub rock: Kind,
    /// How many tiles below the grass it begins.
    pub from: i32,
    /// What else is found in it.
    pub ores: Vec<Kind>,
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
                    vein: ore.vein,
                    cutoff: ore.cutoff,
                    noise: noise.fork(id),
                })
            });
            Ok(Layer {
                rock: kind(tiles, &def.rock)?,
                from: def.from,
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

/// Fills the world from the top, layer by layer, with caves throughout.
pub(crate) fn generate(tiles: &TileSet, seed: u64) -> anyhow::Result<Grid> {
    let noise = Noise::new(seed);
    let layers = layers(tiles, noise)?;
    let first = layers.first().context("layers.ron has no layers")?;
    let grass = kind(tiles, "grass")?;
    let tops: Vec<i32> = (0..i32::from(WIDTH)).map(|x| surface(noise, x)).collect();
    Ok(Grid::generate(WIDTH, HEIGHT, |p| {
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
        let cave = noise.fork(3).layered(x / 26.0, y / 15.0, 3);
        if depth > 6 && (cave - 0.5).abs() < 0.028 {
            return Cell {
                front: Kind::AIR,
                back,
            };
        }
        let ore = layer
            .ores
            .iter()
            .find(|ore| ore.noise.layered(x / ore.vein, y / ore.vein, 2) > ore.cutoff);
        let front = match ore {
            _ if depth == 0 => grass,
            Some(ore) => ore.tile,
            None => layer.rock,
        };
        Cell { front, back }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxel_tiles::TilePos;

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
        let grid = generate(&tiles, 7).unwrap();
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
}
