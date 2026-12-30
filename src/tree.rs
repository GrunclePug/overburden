//! The research station's window: a tree of topics that goes down through the
//! ground.

use oxel_2d::{Art, ArtError, SpriteId};

use overburden::base::Order;
use overburden::game::Mine;
use overburden::research::{Branch, Standing};

use crate::panel::{CREAM, GOLD, Panel};
use crate::widgets::DIM;
use crate::windows::{Sight, Touch};

/// The size it wants.
pub const SIZE: [i32; 2] = [400, 262];

/// The tree, and what moves in it.
pub struct Tree {
    /// A picture for every topic, in the order of [`Mine::topics`].
    icons: Vec<SpriteId>,
}

impl Tree {
    pub fn new(art: &Art, game: &Mine) -> Result<Self, ArtError> {
        let icons = game.topics.iter();
        let icons = icons.map(|topic| art.sprite(&format!("topic_{}", topic.name)));
        Ok(Self {
            icons: icons.collect::<Result<_, _>>()?,
        })
    }

    /// Follows the game while the window is open, once after every tick.
    pub fn tick(&mut self, _: &Mine) {}

    pub fn draw(&self, panel: &mut Panel<'_>, sight: Sight<'_>, touch: &mut Touch, rect: [i32; 4]) {
        let Sight { game, desk, .. } = sight;
        let [x, y, w, _] = rect;
        let wide = (w - 18) / Branch::ALL.len() as i32;
        for (i, topic) in game.topics.iter().enumerate() {
            let at = [
                x + 9 + topic.branch as i32 * wide,
                y + 34 + topic.row as i32 * 36,
            ];
            let color = match game.standing(i) {
                Standing::Known => GOLD,
                Standing::Open => CREAM,
                Standing::After(_) => DIM,
            };
            touch.press([at[0], at[1], wide, 34], Order::Pick(i));
            panel.sprite(self.icons[i], at[0], at[1]);
            panel.text(at[0] + 22, at[1] + 6, &topic.label, color);
            if desk.plan == i {
                panel.picked(at[0], at[1], wide, 34);
            }
        }
    }
}
