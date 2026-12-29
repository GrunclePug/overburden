//! What the robot can carry.

use anyhow::{Context as _, ensure};
use oxel_tiles::{Kind, TileSet};
use serde::Deserialize;

use crate::world::{self, Stratum};

/// An item as `items.ron` writes it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ItemDef {
    tile: String,
    name: String,
    kg: u32,
    worth: u32,
}

/// Something the robot can carry.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    /// The tile it is a piece of.
    pub kind: Kind,
    /// Its name, for the player.
    pub name: String,
    /// The layer it comes from, as an index into [`crate::game::Mine::strata`].
    pub layer: usize,
    /// Whether it is that layer's rock and not something found in it.
    pub rock: bool,
    /// What one piece weighs.
    pub kg: u32,
    /// What one piece sells for.
    pub worth: u32,
}

/// Everything there is to carry, lowest tier first.
///
/// # Errors
///
/// Returns an error if `items.ron` doesn't list what the layers are made of,
/// in their order.
pub fn items(tiles: &TileSet, strata: &[Stratum]) -> anyhow::Result<Vec<Item>> {
    let defs: Vec<ItemDef> =
        ron::from_str(include_str!("../assets/items.ron")).context("parse items.ron")?;
    let found = strata.iter().enumerate().flat_map(|(layer, stratum)| {
        let ores = stratum.ores.iter().map(move |&ore| (layer, ore, false));
        std::iter::once((layer, stratum.rock, true)).chain(ores)
    });
    let found: Vec<_> = found.collect();
    ensure!(
        found.len() == defs.len(),
        "layers.ron has {} kinds of ground and items.ron {}",
        found.len(),
        defs.len()
    );
    defs.into_iter()
        .zip(found)
        .map(|(def, (layer, kind, rock))| {
            ensure!(
                world::kind(tiles, &def.tile)? == kind,
                "items.ron has {:?} where layers.ron has {:?}",
                def.tile,
                tiles.get(kind).name
            );
            ensure!(def.kg > 0, "{:?} weighs nothing", def.tile);
            Ok(Item {
                kind,
                name: def.name,
                layer,
                rock,
                kg: def.kg,
                worth: def.worth,
            })
        })
        .collect()
}
