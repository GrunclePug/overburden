//! What research stations, auto drills, charging posts and blasting charges
//! look like.

use oxel_2d::{Art, Frame, Sprite, SpriteId};
use oxel_tiles::Lamp;
use oxel_tiles::glam::DVec2;

use overburden::base::Machine;
use overburden::game::Mine;

use crate::smoke::Smoke;

/// The pictures, and what moves in them.
pub struct Works {
    lab: SpriteId,
    rig: SpriteId,
    post: SpriteId,
    charge: SpriteId,
    small: [SpriteId; 3],
}

impl Works {
    pub fn new(art: &Art) -> anyhow::Result<Self> {
        Ok(Self {
            lab: art.sprite("lab")?,
            rig: art.sprite("rig")?,
            post: art.sprite("post")?,
            charge: art.sprite("charge")?,
            small: [
                art.sprite("lab_small")?,
                art.sprite("rig_small")?,
                art.sprite("post_small")?,
            ],
        })
    }

    fn body(&self, machine: Machine) -> Option<SpriteId> {
        match machine {
            Machine::Lab => Some(self.lab),
            Machine::Rig => Some(self.rig),
            Machine::Post => Some(self.post),
            Machine::Pod | Machine::Furnace | Machine::Winch => None,
        }
    }

    /// Follows the game, once after every tick.
    pub fn tick(&mut self, _: &Mine, _: &mut Smoke) {}

    pub fn lamps(&self, _: &Mine, _: f64, _: &mut Vec<Lamp>) {}

    /// Draws them behind the robot.
    pub fn draw(&self, game: &Mine, _: f64, frame: &mut Frame<'_>) {
        for station in &game.base.stations {
            if let Some(body) = self.body(station.machine) {
                frame.sprite(body, station.middle(), Sprite::default());
            }
        }
        for charge in &game.charges {
            frame.sprite(self.charge, charge.at.center(), Sprite::default());
        }
    }

    /// Draws what is in front of the robot.
    pub fn draw_front(&self, _: &Mine, _: f64, _: &mut Frame<'_>) {}

    /// The machine in hand where it would stand, half there, and red where it
    /// can't.
    pub fn ghost(&self, game: &Mine, machine: Machine, frame: &mut Frame<'_>) {
        let (at, fits) = game.site(machine);
        let [w, h] = machine.size();
        let mid = DVec2::new(
            f64::from(at.x) + f64::from(w) / 2.0,
            f64::from(at.y) + f64::from(h) / 2.0,
        );
        let how = Sprite {
            tint: if fits {
                [1.0, 1.0, 1.0, 0.55]
            } else {
                [1.0, 0.16, 0.12, 0.55]
            },
            lit: 0.0,
            ..Sprite::default()
        };
        if let Some(body) = self.body(machine) {
            frame.sprite(body, mid, how);
        }
    }

    /// The small one in the robot's hand.
    pub fn small(&self, machine: Machine) -> SpriteId {
        match machine {
            Machine::Rig => self.small[1],
            Machine::Post => self.small[2],
            _ => self.small[0],
        }
    }

    /// The blasting charge, in the hand or half there where it would go.
    pub fn charge(&self) -> SpriteId {
        self.charge
    }
}
