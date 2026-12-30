//! Winches: the headframe with its wheel, the car on its cable, the rails in
//! the shaft, and the ghost of one about to be built.

use oxel_2d::glam::{DVec2, Vec2};
use oxel_2d::{Art, Frame, Sprite, SpriteId, srgb_rgb};
use oxel_core::libm;
use oxel_tiles::{Lamp, TilePos};

use overburden::base::{Machine, Station};
use overburden::game::{Mine, Noise};
use overburden::lift::TALL;

use crate::smoke::{PIXEL, Smoke, Stuff, dot};

/// How far the cable runs around the wheel in a quarter of a turn, in tiles.
const QUARTER: f64 = 1.25;
/// Ticks that new rails take to unroll to the winch's end.
const UNROLL: f64 = 50.0;
/// How fast the rails follow the robot's digging, in tiles per tick.
const FOLLOW: f64 = 0.2;
/// Tiles between the brackets that hold the rails.
const TIES: i32 = 3;
/// Ticks for which the lamp on the frame is on and off while the car moves.
const BLINK: u64 = 16;
/// The middle of the car's picture, from the middle of its floor.
const CAR: DVec2 = DVec2::new(0.0, -12.0 * PIXEL);

/// A place on the frame's picture, in its pixels, from the middle of its foot.
fn part(x: f64, y: f64) -> DVec2 {
    DVec2::new(x - 16.0, y - 40.0) * PIXEL
}

/// The rails of one winch.
struct Rails {
    /// Where the winch stands.
    at: TilePos,
    /// How far down they go, in tiles below its foot.
    long: f64,
    /// How far they are unrolled, while new ones are.
    fresh: Option<f64>,
}

pub struct Elevators {
    frame: SpriteId,
    wheel: [SpriteId; 4],
    drum: [SpriteId; 4],
    /// The lamp on the frame, off and on.
    lamp: [SpriteId; 2],
    /// The car, and what of it is in front of the robot.
    car: SpriteId,
    front: SpriteId,
    /// The light in the car.
    glow: SpriteId,
    /// What holds the rails to the wall.
    tie: SpriteId,
    /// The end of a rail on the ground, and of both in open space.
    stop: SpriteId,
    end: SpriteId,
    /// The one the robot carries.
    small: SpriteId,
    rails: Vec<Rails>,
    tick: u64,
}

/// Whether a winch's car is on its way.
fn moves(station: &Station) -> bool {
    let lift = station.lift.as_ref();
    lift.is_some_and(|lift| lift.y != lift.prev || lift.to.is_some())
}

fn winches(game: &Mine) -> impl Iterator<Item = &Station> {
    let stations = game.base.stations.iter();
    stations.filter(|station| station.machine == Machine::Winch)
}

impl Elevators {
    pub fn new(art: &Art) -> anyhow::Result<Self> {
        let four = |name: &str| -> anyhow::Result<[SpriteId; 4]> {
            Ok([
                art.sprite(&format!("{name}_0"))?,
                art.sprite(&format!("{name}_1"))?,
                art.sprite(&format!("{name}_2"))?,
                art.sprite(&format!("{name}_3"))?,
            ])
        };
        Ok(Self {
            frame: art.sprite("winch")?,
            wheel: four("winch_wheel")?,
            drum: four("winch_drum")?,
            lamp: [art.sprite("winch_lamp")?, art.sprite("winch_lamp_lit")?],
            car: art.sprite("car")?,
            front: art.sprite("car_front")?,
            glow: art.sprite("car_glow")?,
            tie: art.sprite("rail_tie")?,
            stop: art.sprite("rail_stop")?,
            end: art.sprite("rail_end")?,
            small: art.sprite("winch_small")?,
            rails: Vec::new(),
            tick: 0,
        })
    }

    pub fn tick(&mut self, game: &Mine, smoke: &mut Smoke) {
        self.tick += 1;
        let old = std::mem::take(&mut self.rails);
        for station in winches(game) {
            let foot = station.foot();
            let end = f64::from(game.bottom(station));
            let heard = |noise: Noise, at: DVec2| {
                let mut events = game.events.iter();
                events.any(|event| event.noise == noise && event.at == at)
            };
            let known = old.iter().find(|rails| rails.at == station.at);
            let (mut long, mut fresh) = known.map_or((end, None), |r| (r.long, r.fresh));
            if heard(Noise::Build, station.middle()) {
                (long, fresh) = (0.0, Some(0.0));
                for side in [-1.0, 1.0] {
                    let leg = foot + DVec2::new(side * 1.8, -0.3);
                    for fast in [2.0, 5.0, 8.0] {
                        smoke.puff(Stuff::Dust, leg, DVec2::new(side * fast, -0.8), 1);
                    }
                }
            }
            if heard(Noise::Extend, foot) {
                fresh = Some(0.0);
                smoke.sparks(foot + part(16.0, 6.0), 26, 11.0, foot.y);
                for side in [-1.0, 1.0] {
                    let out = DVec2::new(side * 3.0, -2.5);
                    smoke.puff(Stuff::Steam, foot + part(16.0 + side * 5.0, 7.0), out, 1);
                }
            }
            if let Some(tip) = &mut fresh {
                // Slowly at first, so that it is seen to leave.
                *tip += (end / UNROLL * (0.25 + 1.5 * *tip / end.max(1.0))).max(0.25);
                long = long.max(*tip);
                let at = foot + DVec2::new(0.0, tip.min(end));
                for side in [-0.8, 0.8] {
                    smoke.sparks(at + DVec2::new(side, 0.0), 1, 4.0, at.y + 3.0);
                }
                if *tip >= end {
                    fresh = None;
                }
            } else if long < end {
                long += FOLLOW;
            }
            self.rails.push(Rails {
                at: station.at,
                long: long.min(end),
                fresh,
            });
            self.ride(station, end, smoke);
        }
        for event in &game.events {
            if event.noise == Noise::Stop {
                for side in [-1.0, 1.0] {
                    let from = event.at + DVec2::new(side * 0.8, 0.0);
                    smoke.puff(Stuff::Dust, from, DVec2::new(side * 1.6, -0.7), 2);
                    smoke.sparks(from, 3, 4.5, event.at.y + 0.25);
                }
            }
        }
    }

    /// Sparks off the rails behind a fast car, and dust where it meets the ground.
    fn ride(&self, station: &Station, end: f64, smoke: &mut Smoke) {
        let (Some(lift), Some(car)) = (&station.lift, station.car(1.0)) else {
            return;
        };
        let side = if self.tick % 34 < 17 { -1.0 } else { 1.0 };
        if lift.vel.abs() > 9.0 && self.tick.is_multiple_of(17) {
            let up = if lift.vel > 0.0 { f64::from(TALL) } else { 0.0 };
            smoke.sparks(car + DVec2::new(side * 0.9, -up), 2, 3.0, car.y + 4.0);
        }
        if lift.y == end && lift.prev != end {
            for side in [-1.0, 1.0] {
                let from = car + DVec2::new(side * 0.5, 0.0);
                smoke.puff(Stuff::Dust, from, DVec2::new(side * 2.4, -1.4), 1);
            }
        }
    }

    /// How far the rails of a winch go now.
    fn long(&self, game: &Mine, station: &Station) -> f64 {
        let known = self.rails.iter().find(|rails| rails.at == station.at);
        known.map_or(f64::from(game.bottom(station)), |rails| rails.long)
    }

    /// Whether the lamp on the frame shines.
    fn blinks(&self, station: &Station) -> bool {
        moves(station) && (self.tick / BLINK).is_multiple_of(2)
    }

    pub fn lamps(&self, game: &Mine, alpha: f64, lamps: &mut Vec<Lamp>) {
        for station in winches(game) {
            if let Some(car) = station.car(alpha) {
                lamps.push(Lamp {
                    pos: car - DVec2::new(0.0, 2.4),
                    color: [2.4, 1.45, 1.1],
                });
            }
            if self.blinks(station) {
                lamps.push(Lamp {
                    pos: station.foot() + part(2.5, 7.5),
                    color: [1.5, 0.85, 0.2],
                });
            }
        }
    }

    pub fn draw(&self, game: &Mine, alpha: f64, frame: &mut Frame<'_>) {
        for station in winches(game) {
            let Some(car) = station.car(alpha) else {
                continue;
            };
            let foot = station.foot();
            let long = self.long(game, station);
            self.rails(
                foot,
                [-25.0 * PIXEL, long],
                [0.7, 0.7, 0.7, 1.0],
                1.0,
                frame,
            );
            let end = f64::from(game.bottom(station));
            if long >= end {
                self.ends(foot, end, game.blocked(station), frame);
            }
            Self::cable(foot, car, frame);
            self.headframe(foot, car.y - foot.y, Sprite::default(), frame);
            let how = Sprite {
                lit: 0.0,
                ..Sprite::default()
            };
            let lamp = foot + part(2.5, 7.5);
            if self.blinks(station) {
                for size in [
                    Vec2::new(9.0, 5.0),
                    Vec2::new(7.0, 7.0),
                    Vec2::new(5.0, 9.0),
                ] {
                    dot(frame, lamp, size, [1.0, 0.55, 0.08, 0.2]);
                }
                frame.sprite(self.lamp[1], lamp, how);
            } else {
                frame.sprite(self.lamp[0], lamp, Sprite::default());
            }
            frame.sprite(self.car, car + CAR, Sprite::default());
            frame.sprite(self.glow, car - DVec2::new(0.0, 11.5) * PIXEL, how);
        }
    }

    /// What of the cars is in front of the robot.
    pub fn draw_front(&self, game: &Mine, alpha: f64, frame: &mut Frame<'_>) {
        for car in winches(game).filter_map(|station| station.car(alpha)) {
            frame.sprite(self.front, car + CAR, Sprite::default());
        }
    }

    /// The frame and its wheels, when the car is `down` tiles below its foot.
    fn headframe(&self, foot: DVec2, down: f64, how: Sprite, frame: &mut Frame<'_>) {
        let step = libm::floor(down / QUARTER * 4.0).rem_euclid(4.0) as usize;
        frame.sprite(self.frame, foot + part(16.0, 20.0), how);
        frame.sprite(self.wheel[step], foot + part(16.0, 7.0), how);
        frame.sprite(self.drum[step], foot + part(28.0, 25.0), how);
    }

    /// The cable from the wheel to the car's roof.
    fn cable(foot: DVec2, car: DVec2, frame: &mut Frame<'_>) {
        let (first, last) = frame.view.tiles();
        let top = foot + part(15.0, 13.0);
        let from = top.y.max(f64::from(first.y));
        let to = (car.y - 26.0 * PIXEL).min(f64::from(last.y) + 1.0);
        if from >= to {
            return;
        }
        let tall = DVec2::new(PIXEL, to - from);
        let min = DVec2::new(top.x, from);
        frame.rect(min, tall, srgb_rgb(0xb9, 0xc4, 0xd0), 1.0);
        frame.rect(
            min + DVec2::new(PIXEL, 0.0),
            tall,
            srgb_rgb(0x1c, 0x1a, 0x28),
            1.0,
        );
        // Its strands, which go along with the car.
        let strand = 4.0 * PIXEL;
        let mut y = car.y - libm::floor((car.y - from) / strand) * strand;
        while y + PIXEL < to {
            let color = srgb_rgb(0x7d, 0x88, 0x9a);
            frame.rect(DVec2::new(top.x, y), DVec2::splat(PIXEL), color, 1.0);
            y += strand;
        }
    }

    /// Both rails, from one height below the frame's foot to another.
    fn rails(
        &self,
        foot: DVec2,
        [top, long]: [f64; 2],
        tint: [f32; 4],
        lit: f32,
        frame: &mut Frame<'_>,
    ) {
        let (first, last) = frame.view.tiles();
        let from = (foot.y + top).max(f64::from(first.y));
        let to = (foot.y + long).min(f64::from(last.y) + 1.0);
        if from >= to {
            return;
        }
        let paint = |r, g, b| {
            let color = srgb_rgb(r, g, b);
            [0, 1, 2, 3].map(|i| color[i] * tint[i])
        };
        for (x, color) in [
            (1.0, paint(0x8a, 0x95, 0xa6)),
            (2.0, paint(0x34, 0x3a, 0x4a)),
            (13.0, paint(0x7d, 0x88, 0x9a)),
            (14.0, paint(0x34, 0x3a, 0x4a)),
        ] {
            let min = DVec2::new(foot.x + (x - 8.0) * PIXEL, from);
            frame.rect(min, DVec2::new(PIXEL, to - from), color, lit);
        }
        let ground = foot.y as i32;
        let near = (first.y - ground).max(0) / TIES;
        let far = (last.y - ground).min(long as i32) / TIES;
        for row in near..=far {
            let y = foot.y + f64::from(row * TIES) + 1.5;
            if y > foot.y + long {
                break;
            }
            for (x, flip) in [(1.5, false), (14.5, true)] {
                let how = Sprite {
                    flip,
                    tint,
                    lit,
                    ..Sprite::default()
                };
                let at = DVec2::new(foot.x + (x - 8.0) * PIXEL, y);
                frame.sprite(self.tie, at, how);
            }
        }
    }

    /// What stops the car where the rails end, on the ground or in open space.
    fn ends(&self, foot: DVec2, end: f64, ground: bool, frame: &mut Frame<'_>) {
        let at = foot + DVec2::new(0.0, end);
        if ground {
            for (x, flip) in [(2.0, false), (14.0, true)] {
                let how = Sprite {
                    flip,
                    ..Sprite::default()
                };
                let mid = at + DVec2::new(x - 8.0, -3.0) * PIXEL;
                frame.sprite(self.stop, mid, how);
            }
        } else {
            let mid = at + DVec2::new(0.0, 3.5) * PIXEL;
            frame.sprite(self.end, mid, Sprite::default());
        }
    }

    /// The winch in hand where it would stand, half there, and red where it
    /// can't.
    pub fn ghost(&self, game: &Mine, frame: &mut Frame<'_>) {
        let (at, fits) = game.site(Machine::Winch);
        let station = Station::winch(at, &game.lengths);
        let foot = station.foot();
        let how = Sprite {
            tint: if fits {
                [1.0, 1.0, 1.0, 0.6]
            } else {
                [1.0, 0.16, 0.12, 0.6]
            },
            lit: 0.0,
            ..Sprite::default()
        };
        if fits {
            let long = f64::from(game.bottom(&station));
            self.rails(foot, [2.0 * PIXEL, long], [1.0, 1.0, 1.0, 0.4], 0.0, frame);
        }
        self.headframe(foot, 0.0, how, frame);
        frame.sprite(self.lamp[0], foot + part(2.5, 7.5), how);
        frame.sprite(self.car, foot + CAR, how);
        frame.sprite(self.front, foot + CAR, how);
    }

    /// The small one in the robot's hand.
    pub fn small(&self) -> SpriteId {
        self.small
    }
}
