//! Doors: a shutter that rolls up into its frame.

use oxel_2d::glam::DVec2;
use oxel_2d::{Art, ArtError, Frame, Sprite, SpriteId};
use oxel_core::libm;

use overburden::base::{Machine, Station};
use overburden::door::OPEN;
use overburden::game::Mine;

use crate::hud::ease;
use crate::smoke::PIXEL;

/// The slats of a shutter, each as tall as the top of its frame.
const SLATS: u32 = 5;
const TALL: f64 = 4.0;

pub struct Doors {
    top: SpriteId,
    /// A slat, and the one with the paint on it.
    slats: [SpriteId; 2],
    sill: SpriteId,
    /// Its lamp, red while it is shut.
    lamps: [SpriteId; 2],
}

impl Doors {
    pub fn new(art: &Art) -> Result<Self, ArtError> {
        Ok(Self {
            top: art.sprite("door_frame")?,
            slats: [art.sprite("door_slat")?, art.sprite("door_slat_mark")?],
            sill: art.sprite("door_sill")?,
            lamps: [art.sprite("door_lamp")?, art.sprite("door_lamp_open")?],
        })
    }

    /// What the robot has in hand to put one down.
    pub fn small(&self) -> SpriteId {
        self.slats[1]
    }

    pub fn draw(&self, game: &Mine, frame: &mut Frame<'_>) {
        let (first, last) = frame.view.tiles();
        let doors = game.base.stations.iter();
        for door in doors.filter(|station| station.machine == Machine::Door) {
            let at = door.at;
            if (first.x..=last.x).contains(&at.x) && (first.y - 3..=last.y).contains(&at.y) {
                self.door(door, door.open(), Sprite::default(), frame);
            }
        }
    }

    /// One that would go where the player points, half there.
    pub fn ghost(&self, game: &Mine, frame: &mut Frame<'_>) {
        let (at, fits) = game.site(Machine::Door);
        let door = Station::new(Machine::Door, at, &game.items, &[]);
        let how = Sprite {
            tint: if fits {
                [1.0, 1.0, 1.0, 0.55]
            } else {
                [1.0, 0.16, 0.12, 0.55]
            },
            lit: 0.0,
            ..Sprite::default()
        };
        self.door(&door, 0.0, how, frame);
    }

    fn door(&self, door: &Station, open: f64, how: Sprite, frame: &mut Frame<'_>) {
        let corner = DVec2::new(f64::from(door.at.x), f64::from(door.at.y));
        // The middle of something this many pixels from the top.
        let at = |down: f64| corner + DVec2::new(4.0, down) * PIXEL;
        let up = libm::round(f64::from(ease(open as f32)) * f64::from(SLATS) * TALL);
        for slat in 0..SLATS {
            let down = TALL * f64::from(slat + 1) - up;
            // What is higher is in the frame.
            if down > 0.0 {
                let marked = usize::from(slat == 1 || slat == 3);
                frame.sprite(self.slats[marked], at(down + TALL / 2.0), how);
            }
        }
        frame.sprite(self.sill, at(23.5), how);
        frame.sprite(self.top, at(2.0), how);
        let shines = Sprite { lit: 0.0, ..how };
        let lamp = self.lamps[usize::from(door.done >= OPEN / 2)];
        frame.sprite(lamp, at(2.5), shines);
    }
}
