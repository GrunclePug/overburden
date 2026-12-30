//! The drop pod: how it comes down, what it looks like at home, the rockets it
//! sends up and the cable that charges the robot.

use oxel_2d::glam::{DVec2, Vec2};
use oxel_2d::{Art, Frame, Sprite, SpriteId, srgb_rgb};
use oxel_core::libm;
use oxel_tiles::Lamp;

use overburden::base::{IMPACT, LANDING, Machine, Station};
use overburden::game::Mine;

use crate::smoke::{PIXEL, Smoke, Stuff, dot};

/// How fast the pod falls, and how fast it still is when it hits the ground,
/// in tiles a second.
const FALLS: f64 = 86.0;
const HITS: f64 = 17.0;
/// Seconds before the ground at which its rockets fire.
const BRAKE: f64 = 0.95;
/// Ticks left of the landing when the hatch begins to open, when it is open,
/// and when the robot rolls down its ramp.
const HATCH: u32 = 74;
const OPEN: u32 = 60;
const LEAVE: f64 = 36.0;
/// How high the hatch's floor is over the ground, in tiles.
const FLOOR: f64 = 7.0 * PIXEL;
/// Ticks a rocket stands in its tube with the engine lit.
const IGNITE: f64 = 20.0;

/// A place on the pod's picture, in its pixels, from the middle of its foot.
fn part(x: f64, y: f64) -> DVec2 {
    DVec2::new(x - 24.0, y - 56.0) * PIXEL
}

/// 0 up to `from`, 1 from `to` on, and smoothly up in between.
pub fn ease(from: f64, to: f64, at: f64) -> f64 {
    let t = ((at - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How high the pod is over its pad with `left` ticks of the landing to go.
fn height(left: u32) -> f64 {
    let s = f64::from(left.saturating_sub(IMPACT)) / 60.0;
    let brake = s.min(BRAKE);
    let slows = (FALLS - HITS) / BRAKE;
    HITS * brake + slows / 2.0 * brake * brake + FALLS * (s - brake)
}

/// How high it is `alpha` of the way from the last tick to this one.
fn drop(left: u32, alpha: f64) -> f64 {
    let before = height((left + 1).min(LANDING));
    before + (height(left) - before) * alpha
}

/// How high a rocket is over the tube after `age` ticks.
fn climb(age: f64) -> f64 {
    let t = (age - IGNITE).max(0.0) / 60.0;
    15.0 * t * t * libm::sqrt(t)
}

/// Where the camera looks while the pod comes down. In the end that is `to`,
/// where it looks once the robot is out.
pub fn camera(game: &Mine, to: DVec2) -> Option<DVec2> {
    let left = game.base.landing;
    let pod = game.base.stations.first().filter(|_| left > 0)?;
    let up = height(left);
    let middle = pod.foot() - DVec2::new(0.0, 3.0);
    // Ahead of the pod, to see where it goes.
    let ahead = DVec2::new(0.0, 4.0 * ease(0.0, 60.0, up) - up);
    let home = 1.0 - ease(f64::from(OPEN), f64::from(IMPACT) - 10.0, f64::from(left));
    // It hits hard enough to shake the picture by three pixels of the art.
    let hit = f64::from(left.saturating_sub(IMPACT - 26)) / 26.0;
    let hit = if left <= IMPACT { hit * hit } else { 0.0 };
    let beat = f64::from(left);
    let shake = DVec2::new(libm::sin(beat * 2.1), libm::sin(beat * 2.9 + 1.0)) * hit * 3.0 * PIXEL;
    Some(middle.lerp(to, home) + ahead + shake)
}

/// How the robot leaves the pod: how high over the ground it is, and how much
/// of the light outside reaches it. Nothing while it is behind the hatch.
pub fn step_out(game: &Mine, alpha: f64) -> Option<(f64, f32)> {
    let left = game.base.landing;
    if left == 0 {
        return Some((0.0, 1.0));
    }
    let in_it = ease(0.0, LEAVE, f64::from(left) + 1.0 - alpha);
    (left < OPEN).then_some((FLOOR * in_it, 1.0 - 0.3 * in_it as f32))
}

pub struct Pod {
    shut: SpriteId,
    open: SpriteId,
    /// The hatch on its way down.
    hatch: [SpriteId; 2],
    /// The lid of the launch tube, and the two halves of it when it is open.
    cap: SpriteId,
    flaps: SpriteId,
    /// What shines on it in the dark.
    lights: SpriteId,
    inside: SpriteId,
    /// The air that burns under it.
    heat: [SpriteId; 3],
    retro: [SpriteId; 3],
    jet: [SpriteId; 3],
    rocket: SpriteId,
    /// How far the cable is out, now and a tick ago. At 1 it is plugged in.
    cable: [f64; 2],
    tick: u64,
}

impl Pod {
    pub fn new(art: &Art) -> anyhow::Result<Self> {
        let three = |name: &str| -> anyhow::Result<[SpriteId; 3]> {
            Ok([
                art.sprite(&format!("{name}_a"))?,
                art.sprite(&format!("{name}_b"))?,
                art.sprite(&format!("{name}_c"))?,
            ])
        };
        Ok(Self {
            shut: art.sprite("pod_shut")?,
            open: art.sprite("pod_open")?,
            hatch: [art.sprite("hatch_a")?, art.sprite("hatch_b")?],
            cap: art.sprite("pod_cap")?,
            flaps: art.sprite("pod_flaps")?,
            lights: art.sprite("pod_lights")?,
            inside: art.sprite("pod_inside")?,
            heat: three("heat")?,
            retro: three("retro")?,
            jet: three("jet")?,
            rocket: art.sprite("rocket")?,
            cable: [0.0; 2],
            tick: 0,
        })
    }

    pub fn tick(&mut self, game: &Mine, smoke: &mut Smoke) {
        self.tick += 1;
        self.cable[0] = self.cable[1];
        // A charging post needs no cable.
        let mut stations = game.base.stations.iter();
        let post = stations.any(|s| s.machine == Machine::Post && s.works());
        let step = if game.base.charging && !post {
            0.1
        } else {
            -0.14
        };
        self.cable[1] = (self.cable[1] + step).clamp(0.0, 1.0);
        let Some(pod) = game.base.stations.first() else {
            return;
        };
        let foot = pod.foot();
        let left = game.base.landing;
        if left > IMPACT {
            Self::fall(foot, left, smoke);
        } else if left > 0 {
            Self::settle(foot, left, smoke);
        }
        if let Some(rocket) = game.base.rocket {
            let age = f64::from(rocket.age);
            let up = climb(age);
            let tail = foot + part(24.0, 25.0) - DVec2::new(0.0, up);
            let mouth = foot + part(24.0, 3.0);
            if rocket.age.is_multiple_of(3) && up < 5.0 {
                // It wells up out of the tube around the rocket.
                let side = smoke.spread();
                let from = mouth + DVec2::new(side * 0.7, 0.0);
                let out = DVec2::new(side * 7.0, -0.6 - 1.6 * smoke.spread().abs());
                let size = usize::from(rocket.age.is_multiple_of(2));
                smoke.puff(Stuff::Trail, from, out, size);
            }
            let end = tail + DVec2::new(0.0, 1.8);
            if end.y < mouth.y && up < 60.0 {
                let drift = DVec2::new(smoke.spread() * 1.6, 1.0);
                let size = usize::from(!rocket.age.is_multiple_of(4));
                smoke.puff(Stuff::Burning, end, drift, size);
            }
        }
        if self.cable[1] >= 1.0 && self.tick.is_multiple_of(38) {
            smoke.sparks(plug(game, 1.0), 3, 5.0, game.body.feet().y);
        }
    }

    /// The trail it draws across the sky, and the dust its rockets blow away.
    fn fall(foot: DVec2, left: u32, smoke: &mut Smoke) {
        let up = height(left);
        let speed = (height(left) - height(left - 1)) * 60.0;
        let at = foot - DVec2::new(0.0, up);
        let brakes = f64::from(left - IMPACT) < BRAKE * 60.0;
        // Fire and smoke stream off its shoulders, all across its width.
        for i in 0..7 {
            let side = f64::from(i) / 3.0 - 1.0;
            let from = at + DVec2::new(side * 2.3 + smoke.spread() * 0.5, -3.6 - smoke.spread());
            let vel = DVec2::new(side + smoke.spread(), speed * (0.4 + 0.05 * smoke.spread()));
            if !brakes {
                let size = if i % 2 == 0 { 0 } else { 1 };
                smoke.puff(Stuff::Burning, from, vel, size);
                if i % 6 == 0 && left.is_multiple_of(2) {
                    smoke.sparks(from, 1, 9.0, foot.y);
                }
            } else if (left + i).is_multiple_of(6) {
                smoke.puff(Stuff::Trail, from, vel, 1);
            }
        }
        for side in [-1.0, 1.0] {
            if up < 9.0 && left.is_multiple_of(2) {
                let ground = foot + DVec2::new(side * 1.5, -0.3);
                let out = DVec2::new(side * (13.0 + 5.0 * smoke.spread()), -0.8);
                smoke.puff(Stuff::Dust, ground, out, 1);
            }
        }
    }

    /// Dust from the hit, then smoke off the hot shield, and steam at the hatch.
    fn settle(foot: DVec2, left: u32, smoke: &mut Smoke) {
        if left == IMPACT {
            // A low wave to both sides, and a cloud thrown up between.
            for i in 0..56 {
                let side = if i % 2 == 0 { -1.0 } else { 1.0 };
                let fast = 2.0 + f64::from(i) * 0.36;
                let low = i % 5 < 3;
                let from = foot + DVec2::new(side * (1.8 + smoke.spread()), -0.4);
                let rise = if low { 1.2 } else { 9.0 } * smoke.spread().abs();
                let vel = DVec2::new(side * if low { fast } else { fast * 0.5 }, -0.6 - rise);
                smoke.puff(Stuff::Dust, from, vel, usize::from(i % 4 == 3));
            }
            smoke.sparks(foot + DVec2::new(-1.6, -0.5), 9, 14.0, foot.y);
            smoke.sparks(foot + DVec2::new(1.6, -0.5), 9, 14.0, foot.y);
        }
        let side = if left.is_multiple_of(2) { -1.0 } else { 1.0 };
        if (HATCH..IMPACT).contains(&left) && left.is_multiple_of(7) {
            let from = foot + DVec2::new(side * (2.4 + 0.4 * smoke.spread()), -0.9);
            smoke.puff(Stuff::Trail, from, DVec2::new(side * 0.8, -2.2), 1);
        }
        if (HATCH - 8..HATCH + 4).contains(&left) {
            let from = foot + DVec2::new(side * 1.1, -0.9 - 1.2 * smoke.spread().abs());
            let out = DVec2::new(side * (6.0 + 2.0 * smoke.spread()), -0.5);
            smoke.puff(Stuff::Steam, from, out, 2);
        }
    }

    /// The light of the pod and everything around it.
    pub fn lamps(&self, game: &Mine, alpha: f64, lamps: &mut Vec<Lamp>) {
        let Some(pod) = game.base.stations.first() else {
            return;
        };
        let (foot, left) = (pod.foot(), game.base.landing);
        let flicker = self.flicker() as f32;
        let mut lamp = |pos: DVec2, bright: f32, [r, g, b]: [f32; 3]| {
            let color = [r * bright, g * bright, b * bright];
            lamps.push(Lamp { pos, color });
        };
        const FIRE: [f32; 3] = [1.0, 0.58, 0.24];
        if left > IMPACT {
            let at = foot - DVec2::new(0.0, drop(left, alpha));
            lamp(at, 2.6 + 0.4 * flicker, FIRE);
            return;
        }
        // The hit flashes, and the shield glows for a while.
        let glow = ease(f64::from(OPEN), f64::from(IMPACT), f64::from(left)) as f32;
        if glow > 0.0 {
            lamp(foot + part(24.0, 50.0), 2.2 * glow, FIRE);
        }
        const WARM: [f32; 3] = [1.0, 0.76, 0.44];
        lamp(foot + part(24.0, 24.0), 1.15, WARM);
        lamp(foot + part(24.0, 15.0), 0.9, WARM);
        if left < OPEN {
            lamp(foot + part(24.0, 42.0), 1.45, WARM);
        }
        if let Some(rocket) = game.base.rocket {
            let up = climb(f64::from(rocket.age) - 1.0 + alpha);
            let at = foot + part(24.0, 26.0) - DVec2::new(0.0, up);
            lamp(at, 2.3 + 0.4 * flicker, [1.0, 0.72, 0.4]);
        }
        let out = self.reach(alpha);
        if out > 0.0 {
            let pulse = 0.5 + 0.25 * libm::sin(self.tick as f64 * 0.21) as f32;
            lamp(plug(game, alpha), pulse * out as f32, [0.42, 0.93, 1.0]);
        }
    }

    /// How a fire's light wavers, from -1 to 1.
    fn flicker(&self) -> f64 {
        let beat = self.tick as f64;
        0.5 * libm::sin(beat * 0.71) + 0.5 * libm::sin(beat * 1.93 + 0.6)
    }

    fn reach(&self, alpha: f64) -> f64 {
        ease(
            0.0,
            1.0,
            self.cable[0] + (self.cable[1] - self.cable[0]) * alpha,
        )
    }

    /// The middle of its foot, wherever it is on its way down.
    fn foot(&self, game: &Mine, pod: &Station, alpha: f64) -> DVec2 {
        let left = game.base.landing;
        let foot = pod.foot();
        if left < IMPACT {
            return foot;
        }
        // The air tears at it.
        let shake = ease(20.0, 70.0, height(left)) * PIXEL;
        let beat = self.tick as f64;
        let tear = DVec2::new(libm::sin(beat * 2.3), libm::sin(beat * 1.7)) * shake;
        foot + tear - DVec2::new(0.0, drop(left, alpha))
    }

    /// The flames of the rockets that brake it. They go behind the ground.
    pub fn draw_brakes(&self, game: &Mine, alpha: f64, frame: &mut Frame<'_>) {
        let to_go = f64::from(game.base.landing) + 1.0 - alpha - f64::from(IMPACT);
        if let Some(pod) = game.base.stations.first()
            && to_go > 0.0
            && to_go < BRAKE * 60.0
        {
            let foot = self.foot(game, pod, alpha);
            let how = Sprite {
                lit: 0.0,
                ..Sprite::default()
            };
            for (x, turn) in [(12.0, 0), (35.0, 1)] {
                let look = (self.tick / 3 + turn) as usize % 3;
                frame.sprite(self.retro[look], foot + part(x, 70.0), how);
            }
        }
    }

    pub fn draw(&self, game: &Mine, alpha: f64, frame: &mut Frame<'_>) {
        let Some(pod) = game.base.stations.first() else {
            return;
        };
        let left = game.base.landing;
        let glow = Sprite {
            lit: 0.0,
            ..Sprite::default()
        };
        let foot = self.foot(game, pod, alpha);
        if let Some(rocket) = game.base.rocket {
            self.launch(foot, f64::from(rocket.age) - 1.0 + alpha, frame);
        }
        let open = left < OPEN;
        let body = if open { self.open } else { self.shut };
        frame.sprite(body, foot + part(24.0, 28.0), Sprite::default());
        // While a rocket leaves, the lid of its tube stands open.
        match game.base.rocket {
            Some(rocket) if rocket.age < 90 => {
                frame.sprite(self.flaps, foot + part(24.0, 3.0), Sprite::default());
            }
            _ => frame.sprite(self.cap, foot + part(24.0, 2.0), Sprite::default()),
        }
        if open {
            frame.sprite(self.inside, foot + part(24.0, 38.5), glow);
        } else if left < HATCH {
            // Behind the hatch, as it comes down, is the light inside.
            frame.sprite(self.inside, foot + part(24.0, 38.5), glow);
            let half = (HATCH + OPEN) / 2;
            let (hatch, tall) = if left >= half {
                (self.hatch[0], 15.0)
            } else {
                (self.hatch[1], 7.0)
            };
            let at = foot + part(24.0, 49.0 - tall / 2.0);
            frame.sprite(hatch, at, Sprite::default());
        }
        frame.sprite(self.lights, foot + part(24.0, 19.0), glow);
        // The lamp on its antenna blinks.
        if self.tick % 96 < 12 {
            let tip = foot + part(36.5, 4.0);
            for size in [
                Vec2::new(5.0, 2.0),
                Vec2::new(3.0, 4.0),
                Vec2::new(1.0, 6.0),
            ] {
                dot(frame, tip, size, [1.0, 0.1, 0.05, 0.28]);
            }
            dot(frame, tip, Vec2::new(1.0, 2.0), srgb_rgb(0xff, 0xd8, 0xc8));
        }
        if left > 0 {
            self.burn(foot, left, alpha, frame);
        }
        self.charge(game, foot, alpha, frame);
    }

    /// The fire of the landing: the air that burns, and the shield that still
    /// glows on the ground.
    fn burn(&self, foot: DVec2, left: u32, alpha: f64, frame: &mut Frame<'_>) {
        let look = (self.tick / 3 % 3) as usize;
        let to_go = f64::from(left) + 1.0 - alpha - f64::from(IMPACT);
        let brakes = BRAKE * 60.0;
        let air = ease(brakes - 14.0, brakes + 16.0, to_go) as f32;
        if air > 0.0 {
            let how = Sprite {
                tint: [1.0, 1.0, 1.0, 0.95 * air],
                lit: 0.0,
                ..Sprite::default()
            };
            frame.sprite(self.heat[look], foot + part(24.0, 36.0), how);
        }
        // Its hot edge, to the left and the right of the hatch.
        let hot = ease(24.0, f64::from(IMPACT), f64::from(left)) as f32;
        for (x, wide) in [(10.5, 7.0), (37.0, 6.0)] {
            let color = [1.0, 0.26 + 0.3 * hot, 0.05 + 0.2 * hot, hot];
            dot(frame, foot + part(x, 48.5), Vec2::new(wide, 1.0), color);
        }
    }

    fn launch(&self, foot: DVec2, age: f64, frame: &mut Frame<'_>) {
        let up = DVec2::new(0.0, climb(age));
        // The engine shakes it in its tube.
        let shake = if up.y < 2.0 {
            self.flicker() * 0.06
        } else {
            0.0
        };
        let mid = foot + part(24.0, 14.0) - up + DVec2::new(shake, 0.0);
        let glow = Sprite {
            lit: 0.0,
            ..Sprite::default()
        };
        let look = (self.tick / 2 % 3) as usize;
        frame.sprite(self.jet[look], mid + DVec2::new(0.0, 19.0 * PIXEL), glow);
        frame.sprite(self.rocket, mid, Sprite::default());
    }

    /// The cable from the pod's socket to the robot.
    fn charge(&self, game: &Mine, foot: DVec2, alpha: f64, frame: &mut Frame<'_>) {
        let cyan = srgb_rgb(0x6c, 0xec, 0xff);
        let out = self.reach(alpha);
        if out <= 0.0 {
            return;
        }
        let from = foot + SOCKET;
        let to = from.lerp(plug(game, alpha), out);
        let sag = DVec2::new(0.0, 1.3 * out);
        let along = |t: f64| from.lerp(to, t) + sag * (4.0 * t * (1.0 - t));
        let steps = ((from.distance(to) + 2.0) / PIXEL) as u32;
        let mut last = DVec2::INFINITY;
        let dark = srgb_rgb(0x1c, 0x1a, 0x28);
        for i in 0..=steps {
            let at = (along(f64::from(i) / f64::from(steps)) / PIXEL).floor() * PIXEL;
            if at != last {
                frame.rect(at, DVec2::new(PIXEL, PIXEL * 2.0), dark, 0.6);
                frame.rect(at, DVec2::splat(PIXEL), srgb_rgb(0xb9, 0xc4, 0xd0), 0.6);
                last = at;
            }
        }
        dot(frame, to, Vec2::new(3.0, 3.0), dark);
        dot(frame, to, Vec2::ONE, cyan);
        // The socket pulses along.
        let pulse = 0.3 + 0.2 * libm::sin(self.tick as f64 * 0.21) as f32;
        let halo = [cyan[0], cyan[1], cyan[2], pulse * out as f32];
        for size in [Vec2::new(6.0, 1.0), Vec2::new(4.0, 3.0)] {
            dot(frame, from, size, halo);
        }
        if out >= 1.0 {
            // Power on its way.
            let beat = (self.tick as f64 + alpha) / 34.0;
            for i in 0..3 {
                let t = (beat + f64::from(i) / 3.0).fract();
                dot(frame, along(t), Vec2::splat(2.0), cyan);
                dot(frame, along(t), Vec2::ONE, [1.0; 4]);
            }
        }
    }
}

/// Where the cable comes out of the pod.
const SOCKET: DVec2 = DVec2::new(1.625, -3.3125);

/// Where it plugs into the robot: its side towards the socket.
fn plug(game: &Mine, alpha: f64) -> DVec2 {
    let body = game.body.drawn(alpha);
    let pod = game.base.stations.first();
    let away = pod.map_or(0.0, |pod| pod.foot().x + SOCKET.x - body.x);
    body + DVec2::new(away.clamp(-1.0, 1.0) * 0.5, 0.42)
}
