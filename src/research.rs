//! Research: what the station finds out, and what the robot and its machines
//! gain from it.

use anyhow::{Context as _, ensure};
use oxel_inventory::ItemId;
use oxel_tiles::{Kind, Tool};
use serde::Deserialize;

use crate::game::{KIT, Mine, Noise};
use crate::items::{self, Items, Plan, Product, Recipe};

/// What a topic is about. The player is free to choose between them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
pub enum Branch {
    /// What the robot carries and how it moves.
    Robot,
    /// Where its power comes from.
    Power,
    /// What digs.
    Machines,
    /// What becomes of the ore.
    Processing,
}

impl Branch {
    /// Every branch, in the order that they show.
    pub const ALL: [Self; 4] = [Self::Robot, Self::Power, Self::Machines, Self::Processing];

    /// Its name, for the player.
    pub fn label(self) -> &'static str {
        match self {
            Self::Robot => "Robot",
            Self::Power => "Power",
            Self::Machines => "Machines",
            Self::Processing => "Processing",
        }
    }
}

/// What a topic gives, as `research.ron` writes it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub enum Gift {
    /// Things the pod can build from then on: the names of items or tools.
    Plans(Vec<String>),
    /// Something furnaces can make from then on: the name of an item.
    Recipe(String),
    /// How many kilograms the hold takes.
    Hold(u64),
    /// How many times as long the battery lasts as the first one.
    Battery(f64),
    /// The share of the battery that daylight charges in a second.
    Solar(f64),
    /// The share of the battery that the RTG charges in a second, and the share
    /// of its speed that the robot keeps without any other power.
    Rtg { rate: f64, limp: f64 },
    /// How the jets push, and how much more they use with a full hold.
    Jets { thrust: f64, rise: f64, load: f64 },
    /// How many times as fast furnaces work.
    Haste(u32),
    /// Half as much again from the same ore.
    Clean,
    /// What auto drills dig with.
    Rigs { power: f64, tier: u32 },
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RowDef {
    sample: (String, u64),
    topics: Vec<TopicDef>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TopicDef {
    name: String,
    label: String,
    about: String,
    branch: Branch,
    at: u32,
    #[serde(default)]
    after: Vec<String>,
    coins: u64,
    takes: Vec<(String, u64)>,
    gives: Gift,
}

/// Something the research station can find out.
#[derive(Clone, Debug, PartialEq)]
pub struct Topic {
    /// The name that saves and pictures know it by.
    pub name: String,
    /// Its name, for the player.
    pub label: String,
    /// What it gives, in a sentence.
    pub about: String,
    /// What it is about.
    pub branch: Branch,
    /// Its place in its row, from the left.
    pub at: u32,
    /// The row, from the top. It is studied on pieces of [`Topic::layer`].
    pub row: usize,
    /// The layer its row is about, as an index into [`Mine::strata`].
    pub layer: usize,
    /// What it costs in money.
    pub coins: u64,
    /// And in items. The row's sample comes first.
    pub takes: Vec<(ItemId, u64)>,
    /// What has to be known first, as indices into [`Mine::topics`].
    pub after: Vec<usize>,
    /// What it gives.
    pub gives: Gift,
}

/// How far the player is with a topic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    /// It is known.
    Known,
    /// It could be studied, if only everything for it is there.
    Open,
    /// Another one comes first, by its index.
    After(usize),
}

/// Everything there is to find out, row by row from the top.
///
/// # Errors
///
/// Returns an error if `research.ron` is not a list of rows whose topics come
/// after some in rows above, made of `items` and about something that exists.
pub fn topics(items: &Items, recipes: &[Recipe], plans: &[Plan]) -> anyhow::Result<Vec<Topic>> {
    let rows: Vec<RowDef> =
        ron::from_str(include_str!("../assets/research.ron")).context("parse research.ron")?;
    let mut topics: Vec<Topic> = Vec::new();
    for (row, def) in rows.into_iter().enumerate() {
        let sample = items::item(items, &def.sample.0)?;
        let layer = items.get(sample).and_then(|item| item.kind.layer);
        let layer = layer.with_context(|| format!("{:?} isn't from a layer", def.sample.0))?;
        for topic in def.topics {
            let mut takes = vec![(sample, def.sample.1)];
            for (name, count) in &topic.takes {
                takes.push((items::item(items, name)?, *count));
            }
            let once = |(i, take): (usize, &(ItemId, u64))| {
                take.1 > 0 && takes[..i].iter().all(|other| other.0 != take.0)
            };
            ensure!(
                takes.iter().enumerate().all(once),
                "{:?} takes nothing of something, or something twice",
                topic.name
            );
            let mut after = Vec::new();
            for name in &topic.after {
                let above = topics.iter().position(|other| &other.name == name);
                let above = above.filter(|&i| topics[i].row < row);
                after
                    .push(above.with_context(|| format!("{name:?} isn't above {:?}", topic.name))?);
            }
            let real = match &topic.gives {
                Gift::Plans(names) => names
                    .iter()
                    .all(|name| plans.iter().any(|plan| is(items, plan.makes, name))),
                Gift::Recipe(name) => {
                    let made = items::item(items, name)?;
                    recipes.iter().any(|recipe| recipe.makes.0 == made)
                }
                _ => true,
            };
            ensure!(real, "nothing makes what {:?} gives", topic.name);
            topics.push(Topic {
                name: topic.name,
                label: topic.label,
                about: topic.about,
                branch: topic.branch,
                at: topic.at,
                row,
                layer,
                coins: topic.coins,
                takes,
                after,
                gives: topic.gives,
            });
        }
    }
    Ok(topics)
}

/// Whether a plan makes what has this name.
fn is(items: &Items, product: Product, name: &str) -> bool {
    match product {
        Product::Item(item) => items.find(name) == Some(item),
        Product::Tool(tool) => KIT[tool].0 == name,
        Product::Head(..) => false,
    }
}

/// What the robot and its machines can do. Research improves it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Perks {
    /// How many kilograms the hold takes.
    pub hold: u64,
    /// How many times as long the battery lasts as the first one.
    pub battery: f64,
    /// The share of the battery that daylight charges in a second.
    pub solar: f64,
    /// The share of it that the RTG charges in a second.
    pub rtg: f64,
    /// The share of its speed that the robot keeps on the RTG alone.
    pub limp: f64,
    /// How hard the jets push.
    pub thrust: f64,
    /// How fast they carry the robot up.
    pub rise: f64,
    /// How much more they use with a full hold, as a share.
    pub load: f64,
    /// How many times as fast furnaces work.
    pub haste: u32,
    /// Whether ore gives half as much again.
    pub clean: bool,
    /// What auto drills dig with.
    pub rig: Tool,
}

impl Default for Perks {
    fn default() -> Self {
        Self {
            hold: 500,
            battery: 1.0,
            solar: 0.0,
            rtg: 0.02,
            limp: 0.5,
            thrust: 55.0,
            rise: 13.0,
            load: 0.8,
            haste: 1,
            clean: false,
            rig: Tool {
                power: 0.55,
                tier: 1,
                weak: 0.0,
            },
        }
    }
}

impl Perks {
    fn add(&mut self, gift: &Gift) {
        match *gift {
            Gift::Plans(_) | Gift::Recipe(_) => {}
            Gift::Hold(kg) => self.hold = kg,
            Gift::Battery(times) => self.battery = times,
            Gift::Solar(rate) => self.solar = rate,
            Gift::Rtg { rate, limp } => (self.rtg, self.limp) = (rate, limp),
            Gift::Jets { thrust, rise, load } => {
                (self.thrust, self.rise, self.load) = (thrust, rise, load);
            }
            Gift::Haste(times) => self.haste = times,
            Gift::Clean => self.clean = true,
            Gift::Rigs { power, tier } => (self.rig.power, self.rig.tier) = (power, tier),
        }
    }
}

impl Mine {
    /// How far the player is with a topic.
    pub fn standing(&self, topic: usize) -> Standing {
        if self.studied[topic] {
            return Standing::Known;
        }
        let mut after = self.topics[topic].after.iter();
        let first = after.find(|&&i| !self.studied[i]);
        first.map_or(Standing::Open, |&i| Standing::After(i))
    }

    /// Whether a topic can be studied now, with what is in the hold and the pod.
    pub fn can_study(&self, topic: usize) -> bool {
        let Some(about) = self.topics.get(topic) else {
            return false;
        };
        self.standing(topic) == Standing::Open
            && self.money >= about.coins
            && self.without(&about.takes).is_some()
    }

    /// The topic that is best to look at first: one that can be studied, or
    /// else the first that is open.
    pub fn next_topic(&self) -> usize {
        let mut all = 0..self.topics.len();
        all.clone()
            .find(|&i| self.can_study(i))
            .or_else(|| all.find(|&i| self.standing(i) == Standing::Open))
            .unwrap_or(0)
    }

    /// Finds something out. Returns whether it could.
    pub(crate) fn study(&mut self, topic: usize) -> bool {
        if !self.can_study(topic) {
            return false;
        }
        let about = &self.topics[topic];
        let Some((hold, store)) = self.without(&about.takes) else {
            return false;
        };
        self.money -= about.coins;
        self.hold = hold;
        self.base.stations[0].store = store;
        self.studied[topic] = true;
        self.apply();
        self.say(Noise::Study, self.body.pos, Kind::AIR);
        true
    }

    /// The topic that has to be known before the pod can build a plan, if there
    /// is one that isn't yet.
    pub fn secret(&self, plan: usize) -> Option<usize> {
        let Plan { makes, takes, .. } = self.plans.get(plan)?;
        let named = |names: &[String]| names.iter().any(|name| is(&self.items, *makes, name));
        let itself = |gift: &Gift| matches!(gift, Gift::Plans(names) if named(names));
        // Nor is there any sense in a plan whose parts can't be made yet.
        let part = |gift: &Gift| takes.iter().any(|&(item, _)| self.lets_make(gift, item));
        self.unknown(itself).or_else(|| self.unknown(part))
    }

    /// Whether nothing makes an item until a topic with this gift is known: it is the
    /// recipe, or the machine for it.
    fn lets_make(&self, gift: &Gift, made: ItemId) -> bool {
        match gift {
            Gift::Recipe(name) => self.items.find(name) == Some(made),
            Gift::Plans(names) => names.iter().any(|name| {
                let kit = self.items.find(name).and_then(|kit| self.items.get(kit));
                let machine = kit.and_then(|kit| kit.kind.builds);
                let mut recipes = self.all_recipes.iter();
                machine.is_some() && recipes.any(|r| r.makes.0 == made && Some(r.at) == machine)
            }),
            _ => false,
        }
    }

    /// The first topic that isn't known and gives something like this.
    fn unknown(&self, like: impl Fn(&Gift) -> bool) -> Option<usize> {
        let mut topics = self.topics.iter().zip(&self.studied);
        topics.position(|(topic, &known)| !known && like(&topic.gives))
    }

    /// Makes everything as good as what is known allows.
    pub(crate) fn apply(&mut self) {
        let mut perks = Perks::default();
        for (topic, &known) in self.topics.iter().zip(&self.studied) {
            if known {
                perks.add(&topic.gives);
            }
        }
        self.perks = perks;
        self.hold.set_limit(Some(perks.hold));
        let mut recipes = Vec::new();
        for recipe in &self.all_recipes {
            let made = recipe.makes.0;
            if self.unknown(|gift| self.lets_make(gift, made)).is_some() {
                continue;
            }
            let mut recipe = *recipe;
            let taken = self.items.get(recipe.takes.0);
            let ore = taken.is_some_and(|item| item.kind.layer.is_some() && !item.kind.rock);
            if perks.clean && ore && !recipe.by_hand {
                recipe.takes.1 *= 2;
                recipe.makes.1 *= 3;
                recipe.ticks *= 2;
            }
            recipe.ticks = (recipe.ticks / perks.haste).max(1);
            recipes.push(recipe);
        }
        self.recipes = recipes;
        let mut stations = std::mem::take(&mut self.base.stations);
        let mut over = Vec::new();
        for station in &mut stations {
            if station.machine.smelts() {
                over.extend(station.refit_slots(&self.items, &self.recipes));
            }
        }
        self.base.stations = stations;
        for stack in over {
            self.put_away(stack);
        }
    }
}
