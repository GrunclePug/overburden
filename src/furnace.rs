//! Furnaces: their fire, light and smoke, and the ghost of one about to be built.

use oxel_2d::glam::DVec2;
use oxel_2d::{Art, Frame, Sprite, SpriteId};
use oxel_core::libm;
use oxel_tiles::Lamp;

use overburden::base::{Machine, Station};
use overburden::game::{Mine, Noise};

use crate::alerts::{NEEDS, WAITS, WORKS};
use crate::panel::ink;
use crate::smoke::{PIXEL, Smoke, Stuff};

/// How bright the fire must be to show flames instead of embers.
const FLAMES: f64 = 0.5;

/// A place on the furnace's picture, in its pixels, from its middle.
fn part(x: f64, y: f64) -> DVec2 {
    DVec2::new(x - 12.0, y - 12.0) * PIXEL
}

pub struct Furnaces {
    cold: SpriteId,
    ember: SpriteId,
    lit: [SpriteId; 2],
    /// What shines in the mouth.
    embers: SpriteId,
    fire: [SpriteId; 4],
    /// The one the robot carries.
    small: SpriteId,
    /// A light that says how each station does, and in which colour.
    sign: SpriteId,
    signs: Vec<[f32; 4]>,
    /// How brightly each station burns, from 0 to 1. It dies down slowly.
    glow: Vec<f64>,
    tick: u64,
}

impl Furnaces {
    pub fn new(art: &Art) -> anyhow::Result<Self> {
        Ok(Self {
            cold: art.sprite("furnace")?,
            ember: art.sprite("furnace_ember")?,
            lit: [art.sprite("furnace_lit_a")?, art.sprite("furnace_lit_b")?],
            embers: art.sprite("embers")?,
            fire: [
                art.sprite("fire_a")?,
                art.sprite("fire_b")?,
                art.sprite("fire_c")?,
                art.sprite("fire_d")?,
            ],
            small: art.sprite("furnace_small")?,
            sign: art.sprite("rig_beacon")?,
            signs: Vec::new(),
            glow: Vec::new(),
            tick: 0,
        })
    }

    pub fn tick(&mut self, game: &Mine, smoke: &mut Smoke) {
        self.tick += 1;
        let stations = &game.base.stations;
        let reports = game.reports();
        let sign = |station: &Station| {
            let report = reports.iter().find(|report| report.at == station.at);
            ink(match report {
                None => WORKS,
                Some(report) if report.urgent && !report.muted => NEEDS,
                Some(_) => WAITS,
            })
        };
        self.signs = stations.iter().map(sign).collect();
        let known = self.glow.len();
        self.glow.resize(stations.len(), 0.0);
        for ((station, glow), index) in stations.iter().zip(&mut self.glow).zip(0..) {
            if station.machine != Machine::Furnace {
                continue;
            }
            let to = match station.heat {
                0 => 0.0,
                _ if station.works() => 1.0,
                _ => 0.3,
            };
            // One in a world that was just loaded may burn already.
            let share = if index < known { 0.08 } else { 1.0 };
            *glow += (to - *glow) * share;
            // Each smokes at its own time.
            let beat = self.tick + index as u64 * 17;
            let every = if *glow > FLAMES { 15 } else { 64 };
            if *glow > 0.1 && beat.is_multiple_of(every) {
                let top = station.middle() + part(18.0, -0.5);
                let rise = DVec2::new(2.0 + 1.2 * smoke.spread(), -3.0);
                let big = *glow > FLAMES && beat.is_multiple_of(2 * every);
                smoke.puff(Stuff::Smoke, top, rise, if big { 1 } else { 2 });
            }
            if *glow > FLAMES && beat.is_multiple_of(47) {
                smoke.sparks(
                    station.middle() + part(12.0, 17.0),
                    1,
                    4.0,
                    station.foot().y,
                );
            }
        }
        for event in &game.events {
            match event.noise {
                Noise::Made => {
                    smoke.sparks(event.at + part(12.0, 17.0), 14, 8.0, event.at.y + 1.5);
                    let top = event.at + part(18.0, -1.0);
                    smoke.puff(Stuff::Smoke, top, DVec2::new(0.6, -4.5), 0);
                }
                // One was put down just there.
                Noise::Build
                    if stations
                        .iter()
                        .any(|s| s.machine == Machine::Furnace && s.middle() == event.at) =>
                {
                    for side in [-1.0, 1.0] {
                        let foot = event.at + DVec2::new(side * 1.3, 1.2);
                        for fast in [2.0, 5.0, 8.0] {
                            smoke.puff(Stuff::Dust, foot, DVec2::new(side * fast, -0.8), 1);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn glow(&self, index: usize) -> f64 {
        self.glow.get(index).copied().unwrap_or(0.0)
    }

    pub fn lamps(&self, game: &Mine, lamps: &mut Vec<Lamp>) {
        for (index, station) in game.base.stations.iter().enumerate() {
            let glow = self.glow(index);
            if station.machine != Machine::Furnace || glow < 0.02 {
                continue;
            }
            let beat = self.tick as f64 + index as f64 * 40.0;
            let waver = 0.07 * libm::sin(beat * 0.37) + 0.06 * libm::sin(beat * 0.93 + 1.0);
            let bright = (glow * (1.5 + 1.6 * waver)) as f32;
            lamps.push(Lamp {
                pos: station.middle() + part(12.0, 18.0),
                color: [1.15 * bright, 0.62 * bright, 0.25 * bright],
            });
        }
    }

    pub fn draw(&self, game: &Mine, frame: &mut Frame<'_>) {
        for (index, station) in game.base.stations.iter().enumerate() {
            if station.machine == Machine::Furnace {
                self.one(station, index, frame);
            }
        }
    }

    fn one(&self, station: &Station, index: usize, frame: &mut Frame<'_>) {
        let (mid, glow) = (station.middle(), self.glow(index));
        let mouth = mid + part(12.0, 16.0);
        let beat = self.tick + index as u64 * 7;
        let shines = Sprite {
            lit: 0.0,
            ..Sprite::default()
        };
        if glow > FLAMES {
            let body = self.lit[(beat / 9 % 2) as usize];
            frame.sprite(body, mid, Sprite::default());
            frame.sprite(self.fire[(beat / 6 % 4) as usize], mouth, shines);
        } else if glow > 0.02 {
            frame.sprite(self.ember, mid, Sprite::default());
            // They breathe, and fade as the last coal goes out.
            let breath = 0.75 + 0.25 * libm::sin(beat as f64 * 0.05);
            let share = ((glow / 0.3).min(1.0) * breath) as f32;
            let how = Sprite {
                tint: [1.0, 1.0, 1.0, share],
                ..shines
            };
            frame.sprite(self.embers, mouth, how);
        } else {
            frame.sprite(self.cold, mid, Sprite::default());
        }
        if let Some(&tint) = self.signs.get(index) {
            let how = Sprite { tint, ..shines };
            frame.sprite(self.sign, mid + part(10.0, 5.0), how);
        }
    }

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
        frame.sprite(self.cold, mid, how);
    }

    /// The small one in the robot's hand.
    pub fn small(&self) -> SpriteId {
        self.small
    }
}
