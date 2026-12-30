//! Smoke, dust and sparks.

use oxel_2d::glam::{DVec2, Vec2};
use oxel_2d::{Art, Frame, Sprite, SpriteId, srgb_rgb};
use oxel_core::Rng;

/// One pixel of the art, in tiles.
pub const PIXEL: f64 = 0.125;

/// What a cloud of smoke is made of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stuff {
    /// What a rocket leaves behind: it burns at first, and then it is smoke.
    Burning,
    /// What hangs behind a falling pod.
    Trail,
    /// Grey smoke.
    Smoke,
    /// White steam.
    Steam,
    /// Dust off the ground.
    Dust,
    /// What a blast leaves: it glows at first, and then it is dark smoke.
    Fumes,
}

struct Puff {
    stuff: Stuff,
    pos: DVec2,
    vel: DVec2,
    age: u32,
    life: u32,
    /// The picture it grows to: 0 is the largest.
    size: usize,
}

struct Spark {
    /// The height of the ground, on which it bounces.
    floor: f64,
    pos: DVec2,
    vel: DVec2,
    age: u32,
    life: u32,
}

/// Everything that hangs in the air or flies through it, glowing.
pub struct Smoke {
    /// From the largest to the smallest.
    looks: [SpriteId; 4],
    puffs: Vec<Puff>,
    sparks: Vec<Spark>,
    rng: Rng,
}

impl Smoke {
    pub fn new(art: &Art, seed: u64) -> anyhow::Result<Self> {
        Ok(Self {
            looks: [
                art.sprite("smoke_0")?,
                art.sprite("smoke_1")?,
                art.sprite("smoke_2")?,
                art.sprite("smoke_3")?,
            ],
            puffs: Vec::new(),
            sparks: Vec::new(),
            rng: Rng::new(seed),
        })
    }

    /// A random number from -1 to 1.
    pub fn spread(&mut self) -> f64 {
        self.rng.unit_f64() * 2.0 - 1.0
    }

    /// Adds a cloud that grows to picture `size`, of which 0 is the largest.
    /// It moves about as fast as `vel`, in tiles a second, and slows down.
    pub fn puff(&mut self, stuff: Stuff, pos: DVec2, vel: DVec2, size: usize) {
        let life = match stuff {
            Stuff::Burning => 26,
            Stuff::Trail | Stuff::Smoke => 70,
            Stuff::Steam => 26,
            Stuff::Dust => 62,
            Stuff::Fumes => 58,
        } + self.rng.below(18);
        let vel = vel * (1.0 + 0.25 * self.spread());
        self.puffs.push(Puff {
            stuff,
            pos,
            vel,
            age: 0,
            life,
            size: size.min(self.looks.len() - 1),
        });
    }

    /// Adds sparks that fly from `pos` at up to `speed`, mostly up, and bounce
    /// on the ground at `floor`.
    pub fn sparks(&mut self, pos: DVec2, count: u32, speed: f64, floor: f64) {
        for _ in 0..count {
            let vel = DVec2::new(self.spread(), self.spread() * 0.6 - 0.7) * speed;
            let life = 16 + self.rng.below(24);
            self.sparks.push(Spark {
                floor,
                pos,
                vel,
                age: 0,
                life,
            });
        }
    }

    pub fn tick(&mut self) {
        for puff in &mut self.puffs {
            puff.age += 1;
            puff.pos += puff.vel / 60.0;
            puff.vel *= if puff.stuff == Stuff::Dust {
                0.95
            } else {
                0.93
            };
            // What is warm goes on rising.
            puff.vel.y -= match puff.stuff {
                Stuff::Dust => 0.0,
                Stuff::Smoke => 0.17,
                Stuff::Fumes => 0.12,
                _ => 0.08,
            };
        }
        self.puffs.retain(|puff| puff.age < puff.life);
        for spark in &mut self.sparks {
            spark.age += 1;
            spark.vel.y += 0.45;
            spark.pos += spark.vel / 60.0;
            if spark.pos.y > spark.floor {
                spark.pos.y = spark.floor;
                spark.vel *= DVec2::new(0.6, -0.4);
            }
        }
        self.sparks.retain(|spark| spark.age < spark.life);
    }

    /// The trails of rockets, which hang behind everything that stands.
    pub fn draw_behind(&self, frame: &mut Frame<'_>, alpha: f64) {
        self.puffs(frame, alpha, true);
    }

    /// The rest, in front.
    pub fn draw(&self, frame: &mut Frame<'_>, alpha: f64) {
        self.puffs(frame, alpha, false);
        for spark in &self.sparks {
            let t = f64::from(spark.age) / f64::from(spark.life);
            let color = if t < 0.35 {
                srgb_rgb(0xff, 0xf3, 0xb0)
            } else if t < 0.7 {
                srgb_rgb(0xff, 0xa2, 0x44)
            } else {
                srgb_rgb(0xd8, 0x43, 0x2a)
            };
            let at = spark.pos + spark.vel / 60.0 * alpha;
            dot(frame, at, Vec2::ONE, color);
        }
    }

    fn puffs(&self, frame: &mut Frame<'_>, alpha: f64, behind: bool) {
        let trails = [Stuff::Burning, Stuff::Trail];
        let shown = |puff: &&Puff| trails.contains(&puff.stuff) == behind;
        for puff in self.puffs.iter().filter(shown) {
            let at = puff.pos + puff.vel / 60.0 * alpha;
            let t = f64::from(puff.age) / f64::from(puff.life);
            // It swells, stays a while, and comes apart.
            let less = usize::from(t < 0.12) + usize::from(t > 0.6) + usize::from(t > 0.82);
            let size = (puff.size + less).min(self.looks.len() - 1);
            let hot = match puff.stuff {
                Stuff::Burning => t < 0.45,
                Stuff::Fumes => t < 0.15,
                _ => false,
            };
            let [r, g, b, _] = match puff.stuff {
                Stuff::Burning if t < 0.12 => srgb_rgb(0xff, 0xec, 0xa0),
                Stuff::Burning if t < 0.26 => srgb_rgb(0xff, 0xa8, 0x48),
                Stuff::Burning if hot => srgb_rgb(0xd8, 0x5a, 0x32),
                Stuff::Burning => srgb_rgb(0x86, 0x7e, 0x86),
                Stuff::Trail | Stuff::Smoke => srgb_rgb(0x9a, 0x98, 0xa4),
                Stuff::Steam => srgb_rgb(0xf4, 0xfb, 0xff),
                Stuff::Dust => srgb_rgb(0xc4, 0x9a, 0x70),
                Stuff::Fumes if t < 0.06 => srgb_rgb(0xff, 0xa8, 0x48),
                Stuff::Fumes if hot => srgb_rgb(0xb8, 0x48, 0x2c),
                Stuff::Fumes => srgb_rgb(0x7a, 0x72, 0x7c),
            };
            // Fire is brighter than what it is drawn with.
            let bright = if hot { 1.4 } else { 1.0 };
            let [r, g, b] = [r, g, b].map(|part| part * bright);
            // In steps, like the rest of the art.
            let thin = match t {
                t if t < 0.4 => 0.92,
                t if t < 0.6 => 0.75,
                t if t < 0.82 => 0.5,
                _ => 0.3,
            };
            let how = Sprite {
                tint: [r, g, b, thin],
                lit: if hot { 0.0 } else { 1.0 },
                ..Sprite::default()
            };
            frame.sprite(self.looks[size], at, how);
        }
    }
}

/// Some pixels of the art with their middle at `at`, unlit.
pub fn dot(frame: &mut Frame<'_>, at: DVec2, size: Vec2, color: [f32; 4]) {
    let size = size.as_dvec2() * PIXEL;
    let min = ((at - size / 2.0) / PIXEL).round() * PIXEL;
    frame.rect(min, size, color, 0.0);
}
