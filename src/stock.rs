//! What lists of items show: their pictures, and numbers that move but only
//! follow the game.

use oxel_2d::{Art, ArtError, Input, Keys, SpriteId};
use oxel_inventory::ItemId;

use overburden::game::{Act, KIT, Mine};
use overburden::heads::{self, HEADS};
use overburden::items::{Item, Product, Section};

use crate::hud::ease;
use crate::options::Options;
use crate::panel::{Ground, Row, ground};
use crate::scene::MineScene;

/// Ticks a row shines after getting more.
const GLOW: u32 = 34;
/// Ticks a number takes to run down.
const ROLL: u32 = 29;

/// An item's colour, by its name.
pub fn color(name: &str) -> u32 {
    match name {
        "dirt" => 0xa8713f,
        "coal" => 0x454a5a,
        "copper" => 0xf08c46,
        "deepstone" => 0x6680b4,
        "iron" => 0xe6cbb6,
        "gold" => 0xffd040,
        "granite" => 0xa8647a,
        "crystal" => 0xc088ff,
        "brick" => 0xc06a4c,
        "stone_brick" => 0x8b92a1,
        "coal_brick" => 0x333744,
        "copper_brick" => 0xd2773c,
        "deepstone_brick" => 0x5b6f9c,
        "iron_brick" => 0xc3cbd6,
        "gold_brick" => 0xf0b92e,
        "granite_brick" => 0x955c70,
        "crystal_brick" => 0xa66af0,
        "door" => 0xf7a64c,
        "copper_bar" => 0xff9c58,
        "iron_bar" => 0xc9d2dc,
        "gold_bar" => 0xffe070,
        "steel" => 0x8fb4d8,
        "lens" => 0xe6c8ff,
        "charge" => 0xff6a55,
        "furnace" => 0x7d889a,
        "blast_furnace" => 0xf7a64c,
        "winch" => 0xb87a3c,
        "lab" => 0x6cecff,
        "rig" => 0xf7a64c,
        "post" => 0xffd75e,
        "belt" => 0x8c96a8,
        "loader" => 0xe89040,
        "steel_belt" => 0x9ad4ff,
        "steel_loader" => 0x5f93d6,
        "stone_platform" => 0x949bab,
        "splitter" => 0xd9722b,
        "hatch" => 0xaeb6c4,
        "duct" => 0x7d889a,
        _ => 0x9aa3b2,
    }
}

/// An item's name without what is plain from where it stands.
pub fn short(label: &str) -> String {
    if let Some(metal) = label.strip_suffix(" ore") {
        metal.to_owned()
    } else if label.ends_with(" bar") {
        "Bar".to_owned()
    } else {
        label.to_owned()
    }
}

/// The pictures of everything there is, and how the player wants to read it.
pub struct Goods {
    icons: Vec<SpriteId>,
    colors: Vec<u32>,
    /// The ground of each layer, and that of what is made.
    pub grounds: Vec<Ground>,
    /// What the robot has at hand.
    pub kit: Vec<SpriteId>,
    /// The pickaxe and the drill with each of their heads.
    heads: [Vec<SpriteId>; 2],
    /// What stands for each section of the pod's windows.
    sections: Vec<(Section, SpriteId)>,
    pub coin: SpriteId,
    pub options: Options,
    keys: Keys<MineScene>,
}

impl Goods {
    pub fn new(art: &Art, game: &Mine) -> Result<Self, ArtError> {
        let icons = game.items.iter();
        let icons = icons.map(|(_, item)| art.sprite(&format!("item_{}", item.name)));
        let colors = game.items.iter().map(|(_, item)| color(&item.name));
        let layers = game.strata.iter();
        let layers = layers.map(|layer| ground(&game.tiles.get(layer.rock).name));
        let kit = [
            "pick_plain",
            "drill_plain",
            "laser",
            "wrench",
            "torch",
            "block",
            "platform",
            "door",
            "charge",
            "belt",
            "steel_belt",
            "loader",
            "steel_loader",
            "splitter",
            "hatch",
            "duct",
            "furnace",
            "blast_furnace",
            "winch",
            "lab",
            "rig",
            "post",
        ];
        let kit = kit.iter().map(|name| art.sprite(&format!("icon_{name}")));
        let head = |tool: usize, name: &str| {
            let all = HEADS[tool].iter();
            all.map(|head| art.sprite(&format!("icon_{name}_{}", head.name)))
                .collect::<Result<Vec<_>, _>>()
        };
        Ok(Self {
            icons: icons.collect::<Result<_, _>>()?,
            colors: colors.collect(),
            grounds: layers.chain([ground("made")]).collect(),
            kit: kit.collect::<Result<_, _>>()?,
            heads: [head(0, "pick")?, head(1, "drill")?],
            sections: [
                (Section::Raw, art.sprite("item_copper")?),
                (Section::Made, art.sprite("item_copper_bar")?),
                (Section::Machines, art.sprite("item_furnace")?),
                (Section::Belts, art.sprite("item_belt")?),
                (Section::Blocks, art.sprite("item_stone_brick")?),
            ]
            .into(),
            coin: art.sprite("coin")?,
            options: Options::default(),
            keys: Keys::<MineScene>::new(),
        })
    }

    pub fn set_options(&mut self, options: &Options, keys: &Keys<MineScene>) {
        self.options = options.clone();
        self.keys.clone_from(keys);
    }

    /// The name of the first key for `act`, if it has any.
    pub fn key(&self, act: Act) -> Option<String> {
        self.keys.get(&act)?.first().map(Input::to_string)
    }

    /// What the player presses to use what is in hand.
    pub fn click(&self) -> Option<String> {
        let key = self.key(Act::Dig)?;
        Some(if key == "Mouse 1" {
            "Click".to_owned()
        } else {
            key
        })
    }

    /// A number as the player wants it.
    pub fn number(&self, number: u64) -> String {
        self.options.number(number)
    }

    pub fn icon(&self, item: ItemId) -> SpriteId {
        self.icons[item.0 as usize]
    }

    pub fn color(&self, item: ItemId) -> u32 {
        self.colors[item.0 as usize]
    }

    /// What stands for a section. For the tools it is the pickaxe that the robot has.
    pub fn section(&self, game: &Mine, section: Section) -> SpriteId {
        let mut all = self.sections.iter();
        let icon = all.find(|(other, _)| *other == section);
        icon.map_or_else(|| self.in_hand(game, 0), |&(_, icon)| icon)
    }

    /// The ground an item comes from.
    pub fn ground(&self, item: &Item) -> Ground {
        self.grounds[item.layer.unwrap_or(self.grounds.len() - 1)]
    }

    /// The picture and name of what a plan makes.
    pub fn product(&self, game: &Mine, product: Product) -> (SpriteId, String) {
        match product {
            Product::Item(item) => (self.icon(item), label(game, item).to_owned()),
            Product::Tool(tool) => (self.kit[tool], KIT[tool].0.to_owned()),
            Product::Head(tool, head) => (self.head(tool, head), heads::label(tool, head)),
        }
    }

    /// A tool with one of its heads.
    fn head(&self, tool: usize, head: usize) -> SpriteId {
        let heads = self.heads.get(tool);
        heads.map_or(self.kit[tool], |heads| heads[head])
    }

    /// Something in [`KIT`] as the robot has it.
    pub fn in_hand(&self, game: &Mine, index: usize) -> SpriteId {
        let head = game.heads.get(index);
        head.map_or(self.kit[index], |&head| self.head(index, head))
    }

    /// An item's row, with the number that `line` shows.
    pub fn row(&self, game: &Mine, id: ItemId, line: &Line, name: bool) -> Option<Row> {
        const HOP: [i32; 7] = [2, 3, 4, 3, 2, 1, 0];
        let item = &game.items.get(id)?.kind;
        let glow = line.glow();
        let hop = HOP.get(line.since as usize / 2).copied().unwrap_or(0);
        Some(Row {
            icon: self.icon(id),
            name: name.then(|| item.label.clone()),
            count: self.number(line.shown),
            inset: 6,
            prices: Vec::new(),
            color: self.color(id),
            ground: self.ground(item),
            open: line.open,
            // Rock comes in all the time, so it makes less of a show.
            glow: glow * if item.rock { 0.45 } else { 1.0 },
            hop: if item.rock { 0 } else { hop },
            key: None,
            picked: false,
            mark: false,
            dim: false,
        })
    }
}

/// An item's name, for the player.
pub fn label(game: &Mine, item: ItemId) -> &str {
    game.items.get(item).map_or("", |item| &item.kind.label)
}

/// How an item's row is moving.
#[derive(Clone, Copy, Debug)]
pub struct Line {
    /// The number that shows.
    pub shown: u64,
    /// How far it has unfolded, from 0 to 1.
    pub open: f32,
    /// Ticks since it got more.
    since: u32,
    /// The number it is running down from, and for how many ticks.
    roll: Option<(u64, u32)>,
}

impl Line {
    /// A row at rest with this many. What was there before is nothing new.
    pub fn new(count: u64) -> Self {
        Self {
            shown: count,
            open: if count > 0 { 1.0 } else { 0.0 },
            since: GLOW,
            roll: None,
        }
    }

    /// Both of them in one row.
    pub fn with(self, other: Self) -> Self {
        Self {
            shown: self.shown + other.shown,
            open: self.open.max(other.open),
            since: self.since.min(other.since),
            roll: self.roll.or(other.roll),
        }
    }

    /// The same in a list where every row keeps its place.
    pub fn stays(self) -> Self {
        Self { open: 1.0, ..self }
    }

    /// How brightly it still shines after getting more, from 0 to 1.
    pub fn glow(&self) -> f32 {
        (1.0 - self.since as f32 / GLOW as f32).max(0.0)
    }

    /// Whether its number is running down.
    pub fn falls(&self) -> bool {
        self.roll.is_some()
    }

    /// Follows the count for a tick. `flying` of them are still on their way.
    pub fn follow(&mut self, have: u64, flying: u64) {
        let to = have.saturating_sub(flying);
        self.since = self.since.saturating_add(1);
        if to > self.shown {
            self.since = 0;
        }
        if to >= self.shown {
            self.shown = to;
            self.roll = None;
        } else {
            let (from, age) = self.roll.unwrap_or((self.shown, 0));
            let left = 1.0 - ease((age + 1) as f32 / ROLL as f32);
            let rolled = to + (from.saturating_sub(to) as f32 * left).round() as u64;
            self.shown = rolled.min(self.shown);
            self.roll = (rolled > to).then_some((from, age + 1));
        }
        let by = if have > 0 || self.shown > 0 {
            1.0 / 9.0
        } else {
            -1.0 / 16.0
        };
        self.open = (self.open + by).clamp(0.0, 1.0);
    }
}

/// The money that shows, which runs after the money there is.
#[derive(Clone, Copy, Debug)]
pub struct Purse {
    from: u64,
    to: u64,
    /// Ticks since the last change.
    age: u32,
}

impl Purse {
    /// Ticks the number runs.
    const RUN: u32 = 48;
    /// Ticks until the last change is old news.
    const NEWS: u32 = 110;

    pub fn new(money: u64) -> Self {
        Self {
            from: money,
            to: money,
            age: Self::NEWS,
        }
    }

    /// Follows the money for a tick.
    pub fn follow(&mut self, money: u64) {
        self.age = self.age.saturating_add(1);
        if money != self.to {
            self.from = self.shown();
            self.to = money;
            self.age = 0;
        }
    }

    /// The number that shows.
    pub fn shown(&self) -> u64 {
        let part = f64::from(ease(self.age as f32 / Self::RUN as f32));
        let gap = (self.to.abs_diff(self.from) as f64 * part).round() as u64;
        if self.to >= self.from {
            self.from.saturating_add(gap)
        } else {
            self.from.saturating_sub(gap)
        }
    }

    /// Whether the last change was a gain, how much it was, and how fresh it
    /// still is, from 1 down to 0. `None` once it is old.
    pub fn news(&self) -> Option<(bool, u64, f32)> {
        let left = 1.0 - self.age as f32 / Self::NEWS as f32;
        let gap = self.to.abs_diff(self.from);
        (left > 0.0 && gap > 0).then_some((self.to > self.from, gap, left))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_jumps_up_and_runs_down() {
        let mut line = Line::new(0);
        assert_eq!((line.shown, line.open), (0, 0.0));
        line.follow(40, 3);
        assert_eq!(line.shown, 37);
        let mut last = 37;
        for tick in 0..ROLL {
            line.follow(5, 0);
            assert!((5..=last).contains(&line.shown), "{tick}: {}", line.shown);
            last = line.shown;
        }
        assert_eq!(last, 5);
        assert!(!line.falls());
        for _ in 0..60 {
            line.follow(0, 0);
        }
        assert_eq!((line.shown, line.open), (0, 0.0), "the row is gone");
    }

    #[test]
    fn money_runs_to_what_there_is() {
        let mut purse = Purse::new(1000);
        assert_eq!(purse.news(), None);
        for (money, gain) in [(1703, true), (250, false), (u64::MAX, true)] {
            let before = purse.shown();
            purse.follow(money);
            assert_eq!(purse.shown(), before, "it starts where it was");
            assert_eq!(purse.news().map(|(gain, _, _)| gain), Some(gain));
            for _ in 0..Purse::NEWS {
                purse.follow(money);
            }
            assert_eq!(purse.shown(), money);
            assert_eq!(purse.news(), None);
        }
    }

    #[test]
    fn short_names_keep_what_matters() {
        for (long, name) in [
            ("Copper ore", "Copper"),
            ("Gold bar", "Bar"),
            ("Brick", "Brick"),
            ("Dirt", "Dirt"),
        ] {
            assert_eq!(short(long), name);
        }
    }
}
