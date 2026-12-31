//! What the mining tools are made of. The pod builds a better head for a tool,
//! which takes the place of the one before and stays.

use oxel_tiles::Tool;

use crate::game::{KIT, Mine, TOOLS};

/// What a tool digs with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Head {
    /// What it is made of. Saves, plans and pictures know it by this name.
    pub name: &'static str,
    /// How much hardness it takes off in a second.
    pub power: f64,
    /// The hardest tier it gets through at full power.
    pub tier: u32,
}

const fn head(name: &'static str, power: f64, tier: u32) -> Head {
    Head { name, power, tier }
}

/// The heads of every tool in [`KIT`], from the one it comes with to the best.
pub const HEADS: [&[Head]; TOOLS] = [
    &[
        head("plain", 3.0, 0),
        head("copper", 5.0, 1),
        head("iron", 9.0, 1),
        head("steel", 16.0, 2),
        head("crystal", 29.0, 2),
    ],
    &[
        head("plain", 16.0, 1),
        head("iron", 28.0, 1),
        head("steel", 48.0, 2),
        head("crystal", 88.0, 2),
    ],
    &[head("plain", 160.0, 2)],
];

/// The share of its power that a tool keeps one tier above its own.
const WEAK: f64 = 0.2;

/// What a tool with this head is called.
pub fn label(tool: usize, head: usize) -> String {
    let (name, metal) = (KIT[tool].0, HEADS[tool][head].name);
    if head == 0 {
        return name.to_owned();
    }
    let (first, rest) = metal.split_at(1);
    format!("{}{rest} {}", first.to_uppercase(), name.to_lowercase())
}

impl Mine {
    /// How this thing in [`KIT`] digs, if it is a tool.
    pub fn tool(&self, index: usize) -> Option<Tool> {
        let head = HEADS.get(index)?.get(self.heads[index])?;
        Some(Tool {
            power: head.power,
            tier: head.tier,
            weak: WEAK,
        })
    }

    /// Whether this head is the next one for a tool that the robot uses.
    pub(crate) fn next_head(&self, tool: usize, head: usize) -> bool {
        let used = tool == 0 || tool == self.digger();
        used && self.tools[tool] && head == self.heads[tool] + 1
    }
}
