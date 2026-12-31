//! What the robot can carry, and what can be made of it.

use anyhow::{Context as _, ensure};
use oxel_inventory::ItemId;
use oxel_inventory::container::{Catalog, Item as Entry};
use oxel_tiles::{Kind, TileSet};
use serde::{Deserialize, Serialize};

use crate::base::Machine;
use crate::game::KIT;
use crate::heads::HEADS;
use crate::world::{self, Stratum};

/// A kind of item that filters can pick as a whole.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Group {
    /// The rock of a layer.
    Ground,
    /// What is found in it to be smelted.
    Ore,
    /// What burns.
    Fuel,
    /// Metal.
    Bar,
    /// What else is made to be used or sold.
    Goods,
    /// What walls are built of.
    Brick,
}

impl Group {
    /// Every group, in the order that they show.
    pub const ALL: [Self; 6] = [
        Self::Ground,
        Self::Ore,
        Self::Fuel,
        Self::Bar,
        Self::Goods,
        Self::Brick,
    ];

    /// Its tag in a [`Filter`](oxel_inventory::Filter).
    pub fn tag(self) -> &'static str {
        match self {
            Self::Ground => "ground",
            Self::Ore => "ore",
            Self::Fuel => "fuel",
            Self::Bar => "bar",
            Self::Goods => "goods",
            Self::Brick => "brick",
        }
    }

    /// Its name, for the player.
    pub fn label(self) -> &'static str {
        match self {
            Self::Ground => "Ground",
            Self::Ore => "Ore",
            Self::Fuel => "Fuel",
            Self::Bar => "Bars",
            Self::Goods => "Goods",
            Self::Brick => "Bricks",
        }
    }
}

/// Where something is in the windows of the pod.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
pub enum Section {
    /// What comes out of the ground.
    Raw,
    /// What machines make of it.
    Made,
    /// The robot's own tools, and what it blasts with.
    Tools,
    /// What stands in the world and does something.
    Machines,
    /// What brings things from one place to another.
    Belts,
    /// What bases are built of.
    Blocks,
}

impl Section {
    /// Its name, for the player.
    pub fn label(self) -> &'static str {
        match self {
            Self::Raw => "Raw materials",
            Self::Made => "Bars and goods",
            Self::Tools => "Tools",
            Self::Machines => "Machines",
            Self::Belts => "Conveyors",
            Self::Blocks => "Blocks",
        }
    }
}

/// An item as `items.ron` writes it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ItemDef {
    name: String,
    label: String,
    #[serde(default)]
    group: Option<Group>,
    #[serde(default)]
    tile: Option<String>,
    #[serde(default)]
    block: Option<String>,
    #[serde(default)]
    beam: Option<String>,
    kg: u64,
    worth: u64,
    #[serde(default)]
    builds: Option<Machine>,
}

/// What the game knows about an item beside its name and weight.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    /// Its name, for the player.
    pub label: String,
    /// The group that filters know it by, unless it is only there to be put down.
    pub group: Option<Group>,
    /// The tile it is a piece of, if it comes out of the ground.
    pub tile: Option<Kind>,
    /// The tile that it is placed as, if it can be. For a piece of the ground that
    /// is the same.
    pub block: Option<Kind>,
    /// The tile that its pillars and beams are, if it makes any. Then it makes walls as
    /// well, of the tile that it is placed as.
    pub beam: Option<Kind>,
    /// The layer it comes from, as an index into [`crate::game::Mine::strata`],
    /// or `None` if it is made.
    pub layer: Option<usize>,
    /// Whether it is that layer's rock and not something found in it.
    pub rock: bool,
    /// What one sells for.
    pub worth: u64,
    /// What placing it builds.
    pub builds: Option<Machine>,
}

impl Item {
    /// Whether the robot has it to build with, so that it is put away last.
    pub fn is_for_building(&self) -> bool {
        matches!(self.group, None | Some(Group::Brick))
    }
}

/// Every item there is, lowest tier first. Weights are in kilograms.
pub type Items = Catalog<Item>;

/// Everything there is to carry, lowest tier first.
///
/// # Errors
///
/// Returns an error if `items.ron` doesn't begin with what the layers are made
/// of, in their order.
pub fn items(tiles: &TileSet, strata: &[Stratum]) -> anyhow::Result<Items> {
    let defs: Vec<ItemDef> =
        ron::from_str(include_str!("../assets/items.ron")).context("parse items.ron")?;
    let mut found = strata.iter().enumerate().flat_map(|(layer, stratum)| {
        // An ore belongs to the first layer that has it.
        let above = &strata[..layer];
        let new = move |ore: &&Kind| !above.iter().any(|above| above.ores.contains(ore));
        let ores = stratum.ores.iter().filter(new);
        let ores = ores.map(move |&ore| (layer, ore, false));
        std::iter::once((layer, stratum.rock, true)).chain(ores)
    });
    let mut items = Vec::new();
    for def in defs {
        ensure!(def.kg > 0, "{:?} weighs nothing", def.name);
        let tile = def.tile.as_deref();
        let tile = tile.map(|name| world::kind(tiles, name)).transpose()?;
        let block = def.block.as_deref();
        let block = block.map(|name| world::kind(tiles, name)).transpose()?;
        let beam = def.beam.as_deref();
        let beam = beam.map(|name| world::kind(tiles, name)).transpose()?;
        let from = found.next();
        ensure!(
            tile == from.map(|(_, kind, _)| kind),
            "items.ron and layers.ron don't agree at {:?}",
            def.name
        );
        items.push(Entry {
            name: def.name,
            weight: def.kg,
            stack: None,
            kind: Item {
                label: def.label,
                group: def.group,
                tile,
                block: block.or(tile),
                beam,
                layer: from.map(|(layer, _, _)| layer),
                rock: from.is_some_and(|(_, _, rock)| rock),
                worth: def.worth,
                builds: def.builds,
            },
        });
    }
    ensure!(
        found.next().is_none(),
        "items.ron lacks something in the ground"
    );
    let items = Catalog::new(items).context("read items.ron")?;
    Ok(items.tagged(|item| item.kind.group.iter().map(|g| g.tag().to_owned()).collect()))
}

/// Looks up an item that the game depends on.
pub(crate) fn item(items: &Items, name: &str) -> anyhow::Result<ItemId> {
    items
        .find(name)
        .with_context(|| format!("no item {name:?}"))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RecipeDef {
    #[serde(default = "furnace")]
    at: Machine,
    takes: (String, u64),
    #[serde(default)]
    with: Option<(String, u64)>,
    makes: (String, u64),
    seconds: f64,
    #[serde(default)]
    by_hand: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct LengthDef {
    reach: u32,
    speed: f64,
    #[serde(default)]
    takes: Vec<(String, u64)>,
}

/// How far a winch goes, and what it takes to get there.
#[derive(Clone, Debug, PartialEq)]
pub struct Length {
    /// How many tiles below its foot the car goes.
    pub reach: u32,
    /// How fast the car goes, in tiles per second.
    pub speed: f64,
    /// What has to be put into the winch for it. The first takes nothing.
    pub takes: Vec<(ItemId, u64)>,
}

/// Every length of a winch, from the one it comes with.
///
/// # Errors
///
/// Returns an error if `winch.ron` is not a list of lengths, each longer than
/// the one before and all but the first made of `items`.
pub fn lengths(items: &Items) -> anyhow::Result<Vec<Length>> {
    let defs: Vec<LengthDef> =
        ron::from_str(include_str!("../assets/winch.ron")).context("parse winch.ron")?;
    ensure!(
        defs.is_sorted_by(|a, b| a.reach < b.reach),
        "every length of a winch must be longer than the one before"
    );
    let mut lengths = Vec::new();
    for (index, def) in defs.into_iter().enumerate() {
        ensure!((1.0..60.0).contains(&def.speed), "{} tiles/s", def.speed);
        ensure!(
            def.takes.is_empty() == (index == 0),
            "only the first length of a winch is free"
        );
        let takes = def.takes.into_iter().map(|(name, count)| {
            ensure!(count > 0, "a winch takes no {name:?}");
            Ok((item(items, &name)?, count))
        });
        lengths.push(Length {
            reach: def.reach,
            speed: def.speed,
            takes: takes.collect::<anyhow::Result<_>>()?,
        });
    }
    ensure!(!lengths.is_empty(), "a winch needs a length");
    Ok(lengths)
}

/// Something a furnace or a blast furnace makes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Recipe {
    /// The machine that makes it.
    pub at: Machine,
    /// What it is made of, and how many go into one batch.
    pub takes: (ItemId, u64),
    /// What a blast furnace adds to a batch out of its slot for that.
    pub with: Option<(ItemId, u64)>,
    /// What comes out of one batch.
    pub makes: (ItemId, u64),
    /// How many ticks a batch takes.
    pub ticks: u32,
    /// Whether what it takes is too good to be put in with everything else.
    pub by_hand: bool,
}

impl Recipe {
    /// How many ticks it takes to melt so many pieces, which may be more than go into
    /// one batch.
    pub fn until(&self, pieces: u64) -> u64 {
        u64::from(self.ticks) * pieces / self.takes.1
    }
}

/// What furnaces make, lowest tier first.
///
/// # Errors
///
/// Returns an error if `recipes.ron` is not a list of recipes for `items`.
pub fn recipes(items: &Items) -> anyhow::Result<Vec<Recipe>> {
    let defs: Vec<RecipeDef> =
        ron::from_str(include_str!("../assets/recipes.ron")).context("parse recipes.ron")?;
    let count = |(name, count): (String, u64)| {
        ensure!(count > 0, "a recipe has no {name:?}");
        Ok((item(items, &name)?, count))
    };
    let recipe = |def: RecipeDef| {
        ensure!((0.1..3600.0).contains(&def.seconds), "{} s", def.seconds);
        Ok(Recipe {
            at: def.at,
            takes: count(def.takes)?,
            with: def.with.map(count).transpose()?,
            makes: count(def.makes)?,
            ticks: (def.seconds * 60.0) as u32,
            by_hand: def.by_hand,
        })
    };
    defs.into_iter().map(recipe).collect()
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SectionDef {
    section: Section,
    plans: Vec<PlanDef>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PlanDef {
    makes: ProductDef,
    #[serde(default = "one")]
    count: u64,
    about: String,
    #[serde(default)]
    coins: u64,
    takes: Vec<(String, u64)>,
}

fn one() -> u64 {
    1
}

fn furnace() -> Machine {
    Machine::Furnace
}

#[derive(Debug, Deserialize)]
enum ProductDef {
    Item(String),
    Tool(String),
    Head(String, String),
}

/// What a plan makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Product {
    /// One of an item, into the hold.
    Item(ItemId),
    /// A tool, by its index in [`KIT`]. It is built once.
    Tool(usize),
    /// A better head for a tool, by their indices in [`HEADS`].
    Head(usize, usize),
}

/// Something the pod's workshop builds.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    /// What it builds.
    pub makes: Product,
    /// Where the build page has it.
    pub section: Section,
    /// How many of it at a time.
    pub count: u64,
    /// What that is for, in a few words.
    pub about: String,
    /// What it costs in money.
    pub coins: u64,
    /// And in items.
    pub takes: Vec<(ItemId, u64)>,
}

/// What the pod's workshop builds.
///
/// # Errors
///
/// Returns an error if `plans.ron` is not a list of plans for `items`, by section.
pub fn plans(items: &Items) -> anyhow::Result<Vec<Plan>> {
    let defs: Vec<SectionDef> =
        ron::from_str(include_str!("../assets/plans.ron")).context("parse plans.ron")?;
    let plan = |(section, def): (Section, PlanDef)| {
        let takes = def
            .takes
            .iter()
            .map(|(name, n)| Ok((item(items, name)?, *n)));
        let makes = match &def.makes {
            ProductDef::Item(name) => Product::Item(item(items, name)?),
            ProductDef::Tool(name) => {
                let tool = KIT.iter().position(|(tool, _)| tool == name);
                Product::Tool(tool.with_context(|| format!("no tool {name:?}"))?)
            }
            ProductDef::Head(name, metal) => {
                let tool = KIT.iter().position(|(tool, _)| tool == name);
                let tool = tool.filter(|&tool| tool < HEADS.len());
                let tool = tool.with_context(|| format!("no tool {name:?}"))?;
                let head = HEADS[tool].iter().position(|head| head.name == metal);
                Product::Head(tool, head.with_context(|| format!("no {metal:?} head"))?)
            }
        };
        Ok(Plan {
            makes,
            section,
            count: def.count,
            about: def.about,
            coins: def.coins,
            takes: takes.collect::<anyhow::Result<_>>()?,
        })
    };
    let all = defs.into_iter().flat_map(|def| {
        let plans = def.plans.into_iter();
        plans.map(move |plan| (def.section, plan))
    });
    all.map(plan).collect()
}
