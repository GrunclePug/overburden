//! What a blast looks like: a flash, a ball of fire that turns to smoke, a
//! ring that runs outwards, and embers that trail smoke.

use oxel_2d::glam::{DVec2, Vec2};
use oxel_2d::{Frame, srgb_rgb};
use oxel_core::libm;
use oxel_tiles::{Lamp, Noise};

use overburden::blast::BLAST;

use crate::smoke::{PIXEL, Smoke, Stuff, dot};

/// How many ticks the fire burns, the ring runs and the light lasts.
const FIRE: u32 = 28;
const RING: u32 = 15;
const LIGHT: u32 = 34;
/// How many ticks a blast shakes the picture, and from how far away, in tiles.
const SHAKES: u32 = 26;
const FELT: f64 = 30.0;

/// The colours of the fire, from the hottest, each with the heat it needs.
const HEAT: [(f64, [u8; 3]); 7] = [
    (0.88, [0xff, 0xff, 0xff]),
    (0.66, [0xff, 0xf3, 0xb0]),
    (0.46, [0xff, 0xc8, 0x32]),
    (0.28, [0xff, 0x8f, 0x3a]),
    (0.12, [0xd8, 0x43, 0x2a]),
    (0.0, [0x8f, 0x2a, 0x22]),
    (-0.22, [0x3c, 0x33, 0x3a]),
];

/// A glowing lump that flies out of it.
struct Ember {
    pos: DVec2,
    vel: DVec2,
}

/// Pixels of one colour next to each other: the first, how many, and which.
struct Run {
    at: [i32; 2],
    long: i32,
    color: usize,
}

pub struct Boom {
    at: DVec2,
    age: u32,
    noise: Noise,
    fire: Vec<Run>,
    embers: Vec<Ember>,
}

impl Boom {
    pub fn new(at: DVec2, tick: u64, smoke: &mut Smoke) -> Self {
        let embers = (0..8).map(|i| {
            let turn = -0.1 - f64::from(i) * 0.42 + 0.2 * smoke.spread();
            let way = DVec2::new(libm::cos(turn), libm::sin(turn));
            Ember {
                pos: at + way,
                vel: way * (18.0 + 9.0 * smoke.spread()),
            }
        });
        let embers = embers.collect();
        smoke.sparks(at, 46, 24.0, at.y + BLAST);
        let mut boom = Self {
            at,
            age: 0,
            noise: Noise::new(tick),
            fire: Vec::new(),
            embers,
        };
        boom.burn();
        boom
    }

    /// Whether there is nothing left of it.
    pub fn gone(&self) -> bool {
        self.age >= FIRE.max(RING).max(LIGHT).max(SHAKES)
    }

    pub fn tick(&mut self, smoke: &mut Smoke) {
        self.age += 1;
        if self.age <= FIRE && self.age.is_multiple_of(2) {
            self.burn();
        }
        if (4..=13).contains(&self.age) {
            for _ in 0..4 {
                let way = DVec2::new(smoke.spread(), smoke.spread());
                let from = self.at + way * BLAST * 0.8;
                let size = usize::from(self.age > 9) + usize::from(smoke.spread() > 0.4);
                smoke.puff(Stuff::Fumes, from, way * 5.0 - DVec2::new(0.0, 2.0), size);
            }
        }
        for ember in &mut self.embers {
            ember.vel.y += 0.55;
            ember.pos += ember.vel / 60.0;
            if (8..FIRE).contains(&self.age) && smoke.spread() > 0.5 {
                let aside = DVec2::new(smoke.spread(), smoke.spread());
                let from = ember.pos + aside * 0.3;
                smoke.puff(Stuff::Smoke, from, ember.vel * 0.1 + aside, 3);
            }
        }
    }

    /// Paints the ball of fire for this moment.
    fn burn(&mut self) {
        self.fire.clear();
        if self.age >= FIRE {
            return;
        }
        let age = f64::from(self.age);
        let grown = 1.0 - (age / 10.0).min(1.0);
        let wide = 1.4 + (BLAST - 0.6) * (1.0 - grown * grown * grown) + age * 0.015;
        let far = (wide * 1.3 / PIXEL) as i32;
        let cool = age / f64::from(FIRE);
        for y in -far..far {
            let mut last: Option<Run> = None;
            for x in -far..far {
                let (px, py) = (f64::from(x) + 0.5, f64::from(y) + 0.5);
                let away = libm::hypot(px, py) * PIXEL / wide;
                // Lumps on its outside, and in it.
                let lump = |size: f64, salt: u64| {
                    let up = age * 0.05;
                    self.noise.fork(salt).layered(px / size, py / size + up, 2) - 0.5
                };
                let color = (away < 1.3)
                    .then(|| away + lump(13.0, 0) * 0.75)
                    .filter(|&edge| edge < 1.0)
                    .and_then(|edge| {
                        let heat = 1.3 - 0.6 * edge - 1.55 * cool + lump(9.0, 1) * 1.1;
                        HEAT.iter().position(|&(least, _)| heat > least)
                    });
                match (&mut last, color) {
                    (Some(run), Some(color)) if run.color == color => run.long += 1,
                    (_, color) => {
                        let next = color.map(|color| Run {
                            at: [x, y],
                            long: 1,
                            color,
                        });
                        self.fire.extend(std::mem::replace(&mut last, next));
                    }
                }
            }
            self.fire.extend(last);
        }
    }

    /// Its light. Without `bright` it is no more than a fire's.
    pub fn lamp(&self, bright: bool) -> Option<Lamp> {
        let left = 1.0 - self.age as f32 / LIGHT as f32;
        let strong = left * left * if bright { 6.0 } else { 1.5 };
        (left > 0.0).then_some(Lamp {
            pos: self.at,
            color: [strong, 0.74 * strong, 0.42 * strong],
        })
    }

    /// How hard it shakes the picture of someone at `from`, from 0 to 1.
    pub fn shake(&self, from: DVec2) -> f64 {
        let left = 1.0 - f64::from(self.age) / f64::from(SHAKES);
        let near = 1.0 - from.distance(self.at) / FELT;
        left.max(0.0) * left.max(0.0) * near.max(0.0)
    }

    /// Draws it. Without `bright` there is no white flash.
    pub fn draw(&self, bright: bool, frame: &mut Frame<'_>) {
        let hottest = usize::from(!bright) * 2;
        for run in &self.fire {
            let [r, g, b] = HEAT[run.color.max(hottest)].1;
            let min = self.at + DVec2::new(f64::from(run.at[0]), f64::from(run.at[1])) * PIXEL;
            let size = DVec2::new(f64::from(run.long), 1.0) * PIXEL;
            // What has burned out is smoke, in the light of what still burns.
            let thin = if run.color == HEAT.len() - 1 {
                0.8
            } else {
                1.0
            };
            let [r, g, b, _] = srgb_rgb(r, g, b);
            frame.rect(min, size, [r, g, b, thin], 0.0);
        }
        if bright && self.age < 3 {
            self.flash(frame);
        }
        if self.age < RING {
            let t = f64::from(self.age) / f64::from(RING);
            let wide = 2.5 + 7.5 * (1.0 - (1.0 - t) * (1.0 - t));
            let thick = if t < 0.4 { 2.0 } else { 1.0 } * PIXEL;
            let thin = 0.75 * (1.0 - t) as f32 * if bright { 1.0 } else { 0.5 };
            ring(frame, self.at, wide, thick, [1.0, 0.93, 0.72, thin]);
        }
        if (4..FIRE).contains(&self.age) {
            for ember in &self.embers {
                // It cools down along its tail.
                for (back, size, [r, g, b]) in [
                    (0.05, 1.0, [0xd8, 0x43, 0x2a]),
                    (0.034, 2.0, [0xd8, 0x43, 0x2a]),
                    (0.018, 2.0, [0xff, 0x8f, 0x3a]),
                    (0.0, 3.0, [0xff, 0xc8, 0x32]),
                    (0.0, 1.0, [0xff, 0xff, 0xff]),
                ] {
                    let at = ember.pos - ember.vel * back;
                    dot(frame, at, Vec2::splat(size), srgb_rgb(r, g, b));
                }
            }
        }
    }

    /// White all over the middle, with rays, for a few ticks.
    fn flash(&self, frame: &mut Frame<'_>) {
        let age = f64::from(self.age);
        let white = [1.0, 1.0, 0.94, 1.0 - 0.22 * self.age as f32];
        ring(frame, self.at, 3.0 + age * 0.5, 3.0 + age * 0.5, white);
        for (long, thick) in [(17.0, 1.0), (13.0, 3.0), (9.0, 7.0)] {
            let long = (long - 2.0 * age) as f32 * 8.0;
            dot(frame, self.at, Vec2::new(long, thick), white);
            dot(frame, self.at, Vec2::new(thick, long * 0.7), white);
        }
    }

    /// The light of it on the whole picture, as an overlay's strength.
    pub fn glare(&self, from: DVec2) -> f32 {
        let near = (1.0 - from.distance(self.at) / FELT).max(0.0) as f32;
        let left = (1.0 - self.age as f32 / 5.0).max(0.0);
        0.1 * left * near
    }
}

/// A ring of pixels `wide` tiles from its middle and `thick` tiles across.
pub fn ring(frame: &mut Frame<'_>, mid: DVec2, wide: f64, thick: f64, color: [f32; 4]) {
    let (out, inside) = (wide / PIXEL, (wide - thick) / PIXEL);
    let rows = out.ceil() as i32;
    let half = |far: f64, y: f64| libm::sqrt((far * far - y * y).max(0.0)).round();
    for row in -rows..rows {
        let y = f64::from(row) + 0.5;
        let (to, from) = (half(out, y), half(inside, y));
        let mut span = |x: f64, long: f64| {
            let min = mid + DVec2::new(x, f64::from(row)) * PIXEL;
            frame.rect(min, DVec2::new(long, 1.0) * PIXEL, color, 0.0);
        };
        if from == 0.0 {
            span(-to, 2.0 * to);
        } else if to > from {
            span(-to, to - from);
            span(from, to - from);
        }
    }
}
