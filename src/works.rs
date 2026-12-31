//! What research stations, auto drills and the nodes below them, charging posts
//! and blasting charges look like.

mod boom;
mod heart;
mod rod;

use oxel_2d::glam::{DVec2, Vec2};
use oxel_2d::{Art, Frame, Sprite, SpriteId, srgb_rgb};
use oxel_core::libm;
use oxel_tiles::{Kind, Lamp, Noise as Dice, TilePos};

use overburden::base::{Machine, Station};
use overburden::blast::Charge;
use overburden::game::{Mine, Noise};
use overburden::node::Node;
use overburden::rig::{Bore, TANK};

use crate::smoke::{PIXEL, Smoke, Stuff, dot};
use boom::{Boom, ring};
use heart::Hearts;
use rod::Rod;

/// How far a blast shakes the picture, in tiles. Players can turn it off.
const JOLT: f64 = 5.0 * PIXEL;
/// Ticks since a discovery after which nothing of it shows any more, and when
/// the next sample comes up.
const STUDIED: u32 = 150;
const NEXT: u32 = 84;
/// Ticks a picture of the dish stays.
const DISH: u64 = 26;
/// Ticks that a piece takes from the node up into the auto drill at most. That
/// swallows it in a third of the time.
const LIFT: u32 = 42;
/// How deep the bit of an auto drill is in the node, in tiles: at first, and how
/// much deeper it goes for a piece.
const BITE: f64 = 0.6;
const DEEPER: f64 = 0.6;
/// Ticks that corners take to close around a node.
const CLOSE: f64 = 12.0;
/// How far from the robot smoke and sparks are worth it, in tiles.
const SEEN: DVec2 = DVec2::new(48.0, 32.0);

/// Light in a glass, and off a coil.
const CYAN: [f32; 3] = [0.42, 0.93, 1.0];
/// Light from burning coal.
const FIRE: [f32; 3] = [1.0, 0.55, 0.22];

/// A place on a station's picture, in its pixels, from its top left.
fn part(station: &Station, x: f64, y: f64) -> DVec2 {
    DVec2::new(f64::from(station.at.x), f64::from(station.at.y)) + DVec2::new(x, y) * PIXEL
}

fn lamp(pos: DVec2, bright: f64, color: [f32; 3]) -> Lamp {
    let color = color.map(|part| part * bright as f32);
    Lamp { pos, color }
}

/// A soft light around some pixels.
fn halo(frame: &mut Frame<'_>, at: DVec2, size: Vec2, [r, g, b]: [f32; 3], thin: f32) {
    for (x, y) in [(4.0, 0.0), (2.0, 2.0), (0.0, 4.0)] {
        dot(frame, at, size + Vec2::new(x, y), [r, g, b, thin]);
    }
}

/// What is drawn as it is, whatever the light.
fn shining() -> Sprite {
    Sprite {
        lit: 0.0,
        ..Sprite::default()
    }
}

/// What moves at one station.
struct Look {
    /// Where it stands.
    at: TilePos,
    /// How much it is at work, from 0 to 1. It starts and ends slowly.
    power: f64,
    /// The ticks it has worked, for all that turns.
    turned: u64,
    /// What an auto drill is up to, for its lamp.
    bore: Bore,
    rod: Rod,
    /// Ticks since the last discovery here.
    studied: u32,
    /// The colour of the sample in the glass.
    sample: usize,
    /// How far an auto drill was with a piece a tick ago, and the ticks since
    /// the last one was loose.
    done: u32,
    lift: u32,
    /// Ticks that one takes on its way up, and which item it is.
    way: u32,
    piece: usize,
}

/// A node that the auto drill in hand would go on.
struct Snap {
    at: TilePos,
    fits: bool,
    /// Ticks since it was found.
    age: u32,
}

impl Snap {
    /// How much it is there, from 0 to 1. It starts fast.
    fn near(&self) -> f64 {
        let left = 1.0 - (f64::from(self.age) / CLOSE).min(1.0);
        1.0 - left * left * left
    }
}

/// The pictures, and what moves in them.
pub struct Works {
    lab: SpriteId,
    /// The dish, turning from the front to the back.
    dish: [SpriteId; 5],
    arm: SpriteId,
    sample: SpriteId,
    check: SpriteId,
    rig: SpriteId,
    /// What of the auto drill shakes.
    engine: SpriteId,
    coal: SpriteId,
    beacon: SpriteId,
    wheel: [SpriteId; 4],
    auger: [SpriteId; 4],
    bit: [SpriteId; 3],
    post: SpriteId,
    fire: [SpriteId; 2],
    /// A charge, and the same as it blinks.
    charge: [SpriteId; 2],
    small: [SpriteId; 3],
    chunk: SpriteId,
    hearts: Hearts,
    snap: Option<Snap>,
    /// Bits that auto drills broke off: where, of which tile and how many.
    chips: Vec<(DVec2, Kind, u32)>,
    /// A colour for the pieces of each item.
    pieces: Vec<[f32; 4]>,
    /// One for every station, in the same order.
    looks: Vec<Look>,
    booms: Vec<Boom>,
    /// Whether blasts shake the picture and light it up.
    jolts: bool,
    dice: Dice,
    tick: u64,
}

impl Works {
    /// `pieces` holds a colour for every item.
    pub fn new(art: &Art, game: &Mine, pieces: Vec<[f32; 4]>) -> anyhow::Result<Self> {
        let one = |name: &str| art.sprite(name);
        Ok(Self {
            lab: one("lab")?,
            dish: [
                one("lab_dish_0")?,
                one("lab_dish_1")?,
                one("lab_dish_2")?,
                one("lab_dish_3")?,
                one("lab_dish_4")?,
            ],
            arm: one("lab_arm")?,
            sample: one("lab_sample")?,
            check: one("lab_check")?,
            rig: one("rig")?,
            engine: one("rig_engine")?,
            coal: one("rig_coal")?,
            beacon: one("rig_beacon")?,
            wheel: [
                one("rig_wheel_0")?,
                one("rig_wheel_1")?,
                one("rig_wheel_2")?,
                one("rig_wheel_3")?,
            ],
            auger: [
                one("rig_auger_0")?,
                one("rig_auger_1")?,
                one("rig_auger_2")?,
                one("rig_auger_3")?,
            ],
            bit: [one("rig_bit_0")?, one("rig_bit_1")?, one("rig_bit_2")?],
            post: one("post")?,
            fire: [one("post_fire_a")?, one("post_fire_b")?],
            charge: [one("charge")?, one("charge_lit")?],
            small: [one("lab_small")?, one("rig_small")?, one("post_small")?],
            chunk: one("chunk")?,
            hearts: Hearts::new(art, game)?,
            snap: None,
            chips: Vec::new(),
            pieces,
            looks: Vec::new(),
            booms: Vec::new(),
            jolts: true,
            dice: Dice::new(31),
            tick: 0,
        })
    }

    /// Whether blasts shake the picture and light it up.
    pub fn set_jolts(&mut self, on: bool) {
        self.jolts = on;
    }

    /// How far the picture is off its place now.
    pub fn jolt(&self, game: &Mine) -> DVec2 {
        if !self.jolts {
            return DVec2::ZERO;
        }
        let strong = self.booms.iter().map(|boom| boom.shake(game.body.pos));
        let strong = strong.fold(0.0, f64::max);
        let beat = self.tick as f64;
        DVec2::new(libm::sin(beat * 2.1), libm::sin(beat * 2.9 + 1.0)) * strong * JOLT
    }

    /// Follows the game, once after every tick. `hand` is the machine that the
    /// robot holds.
    pub fn tick(&mut self, game: &Mine, hand: Option<Machine>, smoke: &mut Smoke) {
        self.tick += 1;
        self.snap(game, hand);
        self.looks(game, smoke);
        for boom in &mut self.booms {
            boom.tick(smoke);
        }
        self.booms.retain(|boom| !boom.gone());
        for event in &game.events {
            if event.noise == Noise::Blast {
                self.booms.push(Boom::new(event.at, self.tick, smoke));
            }
        }
        for charge in &game.charges {
            let tip = fuse(charge);
            if self.tick.is_multiple_of(3) {
                smoke.sparks(tip, 1, 4.0, charge.at.center().y + 0.5);
            }
            if self.tick.is_multiple_of(14) {
                smoke.puff(Stuff::Smoke, tip, DVec2::new(0.4, -1.6), 3);
            }
        }
    }

    /// Hands over what auto drills broke off.
    pub fn chips(&mut self) -> Vec<(DVec2, Kind, u32)> {
        std::mem::take(&mut self.chips)
    }

    /// Finds the node that the auto drill in hand would go on.
    fn snap(&mut self, game: &Mine, hand: Option<Machine>) {
        let site = hand.filter(|&machine| machine == Machine::Rig);
        let site = site.map(|machine| game.site(machine));
        let found = site.and_then(|(at, fits)| {
            let node = game.nodes.iter().find(|node| node.seat() == at)?;
            Some((node.at, fits))
        });
        self.snap = found.map(|(at, fits)| {
            let last = self.snap.as_ref().filter(|snap| snap.at == at);
            let age = last.map_or(0, |snap| snap.age.saturating_add(1));
            Snap { at, fits, age }
        });
    }

    /// Moves everything at the stations.
    fn looks(&mut self, game: &Mine, smoke: &mut Smoke) {
        let mut old: Vec<_> = std::mem::take(&mut self.looks)
            .into_iter()
            .map(Some)
            .collect();
        let found_out = game.events.iter().any(|e| e.noise == Noise::Study);
        for (index, station) in game.base.stations.iter().enumerate() {
            let same = |look: &Option<Look>| look.as_ref().is_some_and(|l| l.at == station.at);
            // They stay in order, so most are found right where they were.
            let place = match old.get(index) {
                Some(look) if same(look) => Some(index),
                _ => old.iter().position(same),
            };
            let look = place.and_then(|place| old[place].take());
            let built = |noise: &Noise| *noise == Noise::Build;
            let mut events = game.events.iter();
            let placed = events.any(|e| built(&e.noise) && e.at == station.middle());
            let mut look = look.unwrap_or_else(|| Look::new(station, placed));
            let near = (station.middle() - game.body.pos).abs().cmplt(SEEN).all();
            // Each at its own time.
            let beat = self.tick + index as u64 * 17;
            let open = game.base.desk.is_some_and(|desk| desk.station == index);
            match station.machine {
                Machine::Lab => {
                    look.research(game, station, open, found_out && open, smoke);
                }
                Machine::Rig => {
                    look.drill(game, station, near.then_some(beat), smoke, &mut self.chips);
                }
                Machine::Post => look.charge(game, station, near.then_some(beat), smoke),
                Machine::Pod
                | Machine::Furnace
                | Machine::BlastFurnace
                | Machine::Winch
                | Machine::Loader
                | Machine::SteelLoader
                | Machine::Hatch
                | Machine::Door => {}
            }
            let mine = [Machine::Lab, Machine::Rig, Machine::Post];
            if placed && mine.contains(&station.machine) {
                let half = f64::from(station.machine.size()[0]) / 2.0 - 0.2;
                for side in [-1.0, 1.0] {
                    let foot = station.foot() + DVec2::new(side * half, -0.3);
                    for fast in [2.0, 5.0, 8.0] {
                        smoke.puff(Stuff::Dust, foot, DVec2::new(side * fast, -0.8), 1);
                    }
                }
            }
            self.looks.push(look);
        }
    }

    fn known<'a>(&'a self, game: &'a Mine) -> impl Iterator<Item = (&'a Station, &'a Look)> {
        let both = game.base.stations.iter().zip(&self.looks);
        both.filter(|(station, look)| station.at == look.at)
    }

    /// How a fire or a tube wavers, around 1.
    fn waver(&self, salt: f64) -> f64 {
        let beat = self.tick as f64 + salt * 13.0;
        1.0 + 0.08 * libm::sin(beat * 0.37) + 0.07 * libm::sin(beat * 0.93 + 1.0)
    }

    pub fn lamps(&self, game: &Mine, alpha: f64, lamps: &mut Vec<Lamp>) {
        for (station, look) in self.known(game) {
            let waver = self.waver(f64::from(station.at.x));
            match station.machine {
                Machine::Lab => {
                    let burst = (1.0 - f64::from(look.studied) / 45.0).max(0.0);
                    let bright = 0.42 + 0.75 * look.power + 2.6 * burst * burst;
                    lamps.push(lamp(part(station, 22.0, 11.0), bright * waver, CYAN));
                    lamps.push(lamp(part(station, 8.0, 10.0), 0.4 * waver, CYAN));
                }
                Machine::Rig => {
                    let fire = part(station, 17.0, 14.0);
                    lamps.push(lamp(fire, 0.95 * look.power * waver, FIRE));
                    let shines = if self.signals(look) { 0.45 } else { 0.1 };
                    let signal = part(station, 14.0, 5.0);
                    lamps.push(lamp(signal, shines, look.signal()));
                    if look.rod.out() {
                        let bright = 0.25 + 0.75 * look.power * waver;
                        let mouth = station.foot() - DVec2::new(0.0, 0.5);
                        lamps.push(lamp(mouth, bright, [1.0, 0.7, 0.38]));
                    }
                }
                Machine::Post if look.power > 0.02 => {
                    let power = look.power * waver;
                    lamps.push(lamp(part(station, 8.0, 17.0), 0.8 * power, FIRE));
                    lamps.push(lamp(part(station, 8.0, 3.0), 1.25 * power, CYAN));
                    let robot = game.body.drawn(alpha);
                    lamps.push(lamp(robot, 0.7 * power, CYAN));
                }
                _ => {}
            }
        }
        for charge in &game.charges {
            if blinks(charge) {
                lamps.push(lamp(charge.at.center(), 1.2, [1.0, 0.24, 0.14]));
            }
            lamps.push(lamp(fuse(charge), 0.45 * self.waver(0.0), FIRE));
        }
        lamps.extend(self.booms.iter().filter_map(|boom| boom.lamp(self.jolts)));
    }

    /// Draws the nodes over the ground.
    pub fn draw_nodes(&self, game: &Mine, frame: &mut Frame<'_>) {
        self.hearts.draw(game, frame);
    }

    /// Draws corners around a node that a tool points at.
    pub fn draw_target(&self, node: &Node, color: [f32; 4], frame: &mut Frame<'_>) {
        Hearts::frame(node, 1.0, color, frame);
    }

    /// Draws them behind the robot.
    pub fn draw(&self, game: &Mine, alpha: f64, frame: &mut Frame<'_>) {
        let (first, last) = frame.view.tiles();
        // A machine shows up to `margin` tiles around it.
        let shown = |station: &Station, margin: i32| {
            let [w, h] = station.machine.size();
            let (at, m) = (station.at, margin);
            at.x + w + m >= first.x
                && at.x - m <= last.x
                && at.y + h + m >= first.y
                && at.y - m <= last.y
        };
        for (station, look) in self.known(game) {
            if !shown(station, 2) {
                continue;
            }
            match station.machine {
                Machine::Lab => self.lab(station, look, frame),
                Machine::Rig => self.rig(station, look, frame),
                Machine::Post => self.post(game, station, look, alpha, frame),
                Machine::Pod
                | Machine::Furnace
                | Machine::BlastFurnace
                | Machine::Winch
                | Machine::Loader
                | Machine::SteelLoader
                | Machine::Hatch
                | Machine::Door => {}
            }
        }
        for charge in &game.charges {
            self.lit_charge(charge, frame);
        }
    }

    /// Draws what is in front of the robot.
    pub fn draw_front(&self, game: &Mine, alpha: f64, frame: &mut Frame<'_>) {
        for (station, look) in self.known(game) {
            if station.machine == Machine::Post && look.power > 0.05 {
                self.current(game, station, look, alpha, frame);
            }
        }
        for boom in &self.booms {
            boom.draw(self.jolts, frame);
        }
        let glare = self.booms.iter().map(|boom| boom.glare(game.body.pos));
        let glare = glare.fold(0.0, f32::max);
        if self.jolts && glare > 0.0 {
            let size = Vec2::new(frame.view.size.0 as f32, frame.view.size.1 as f32);
            frame.pixels(Vec2::ZERO, size, [1.0, 0.95, 0.82, glare]);
        }
    }

    /// The dish at one of eight steps around.
    fn dish(&self, station: &Station, step: u64, how: Sprite, frame: &mut Frame<'_>) {
        let step = (step % 8) as usize;
        let look = self.dish[if step > 4 { 8 - step } else { step }];
        let how = Sprite {
            flip: step > 4,
            ..how
        };
        frame.sprite(look, part(station, 35.5, 4.0), how);
    }

    fn lab(&self, station: &Station, look: &Look, frame: &mut Frame<'_>) {
        let at = |x: f64, y: f64| part(station, x, y);
        let power = look.power as f32;
        frame.sprite(self.lab, station.middle(), Sprite::default());
        self.dish(station, look.turned / DISH, Sprite::default(), frame);
        // The lamp on the tube.
        if self.tick % 96 < 12 {
            halo(
                frame,
                at(22.0, 1.5),
                Vec2::new(2.0, 1.0),
                [1.0, 0.1, 0.05],
                0.25,
            );
            dot(
                frame,
                at(22.0, 1.5),
                Vec2::new(2.0, 1.0),
                srgb_rgb(0xff, 0xb8, 0xa8),
            );
        } else {
            dot(
                frame,
                at(22.0, 1.5),
                Vec2::new(2.0, 1.0),
                srgb_rgb(0x8f, 0x2a, 0x22),
            );
        }
        self.glass(station, look, frame);
        // The arm rides up and down its rail and looks at the sample.
        let [r, g, b] = CYAN;
        let scan = 11.0 + 3.0 * libm::sin(self.tick as f64 * 0.052);
        let height = libm::floor(8.0 + (scan - 8.0) * look.power) + 0.5;
        if power > 0.6 && look.studied > NEXT {
            let beam = at(22.0, height);
            dot(frame, beam, Vec2::new(6.0, 3.0), [r, g, b, 0.28]);
            dot(frame, beam, Vec2::new(6.0, 1.0), [0.75, 1.0, 1.0, 0.9]);
        }
        frame.sprite(self.arm, at(28.5, height), Sprite::default());
        dot(
            frame,
            at(25.5, height),
            Vec2::ONE,
            [r, g, b, 0.4 + 0.6 * power],
        );
        self.screen(station, look, frame);
        // The little lamps on the box, and its dial.
        let beat = self.tick / 11;
        if beat % 5 < 3 {
            dot(frame, at(34.5, 15.5), Vec2::ONE, srgb_rgb(0xff, 0xd7, 0x5e));
        }
        if power > 0.5 && beat.is_multiple_of(2) {
            dot(frame, at(36.5, 15.5), Vec2::ONE, [r, g, b, 1.0]);
        }
        for x in 0..3 {
            let roll = self.dice.unit(x, (self.tick / 9) as i32);
            let tall = if roll > 0.75 - 0.35 * look.power {
                2.0
            } else {
                1.0
            };
            let foot = at(34.5 + f64::from(x), 14.0 - f64::from(tall) / 2.0);
            dot(
                frame,
                foot,
                Vec2::new(1.0, tall),
                srgb_rgb(0x8f, 0xdc, 0x55),
            );
        }
    }

    /// The sample in its glass, and what a discovery does to it.
    fn glass(&self, station: &Station, look: &Look, frame: &mut Frame<'_>) {
        let at = |x: f64, y: f64| part(station, x, y);
        let [r, g, b] = CYAN;
        let glow = 0.05 + 0.13 * look.power as f32;
        dot(frame, at(22.0, 11.0), Vec2::new(6.0, 8.0), [r, g, b, glow]);
        dot(
            frame,
            at(22.0, 11.0),
            Vec2::new(2.0, 8.0),
            [r, g, b, glow * 0.6],
        );
        let age = look.studied;
        // It floats, and after a discovery the next one comes up.
        let up = 1.0 - f64::from(age.saturating_sub(NEXT)) / 30.0;
        if age > NEXT {
            let bob = 0.8 * libm::sin(self.tick as f64 * 0.06);
            let mid = at(22.0, 11.0 + bob + 3.0 * up.max(0.0));
            let [r, g, b, _] = self.pieces[look.sample];
            let how = Sprite {
                tint: [r * 1.5 + 0.06, g * 1.5 + 0.06, b * 1.5 + 0.06, 1.0],
                lit: 0.0,
                ..Sprite::default()
            };
            frame.sprite(self.sample, mid, how);
        } else if age < 60 {
            // The old one comes apart and rises.
            for i in 0..12 {
                let roll = |salt: i32| self.dice.unit(i, salt);
                let start = f64::from(i) * 1.6;
                let t = (f64::from(age) - start) / 34.0;
                if !(0.0..1.0).contains(&t) {
                    continue;
                }
                let sway = 1.6 * libm::sin(t * 9.0 + roll(1) * 6.3);
                let x = 20.6 + 2.8 * roll(2) + sway * t;
                let y = 12.5 - 3.0 * roll(3) - 5.0 * t * t;
                let hot = [0.8, 1.0, 1.0, 1.0 - 0.6 * t as f32];
                dot(frame, at(x, y), Vec2::ONE, hot);
            }
        }
        if age < 24 {
            let t = age as f32 / 24.0;
            let left = (1.0 - t) * (1.0 - t);
            let white = [0.9, 1.0, 1.0, left];
            dot(frame, at(22.0, 11.0), Vec2::new(6.0, 8.0), white);
            for wide in [0.8, 1.1, 1.4, 1.7] {
                let wide = wide * (0.7 + f64::from(t));
                ring(
                    frame,
                    at(22.0, 11.0),
                    wide,
                    wide,
                    [0.7, 1.0, 1.0, 0.2 * left],
                );
            }
            // Rays, long and thin.
            let long = 18.0 + 26.0 * t;
            dot(
                frame,
                at(22.0, 11.0),
                Vec2::new(long, 1.0),
                [0.8, 1.0, 1.0, left],
            );
            dot(
                frame,
                at(22.0, 11.0),
                Vec2::new(1.0, long * 0.8),
                [0.8, 1.0, 1.0, left],
            );
        }
        // The shine of the glass, over all in it.
        dot(
            frame,
            at(20.5, 10.0),
            Vec2::new(1.0, 5.0),
            [0.9, 1.0, 1.0, 0.35],
        );
        dot(
            frame,
            at(23.5, 13.0),
            Vec2::new(1.0, 2.0),
            [0.9, 1.0, 1.0, 0.18],
        );
    }

    /// The screen: a slow trace, two quick ones while someone is at it, and a
    /// tick mark when something is found out.
    fn screen(&self, station: &Station, look: &Look, frame: &mut Frame<'_>) {
        let at = |x: f64, y: f64| part(station, x, y);
        let [r, g, b] = CYAN;
        if (4..STUDIED).contains(&look.studied) {
            if look.studied > 28 || (look.studied / 6).is_multiple_of(2) {
                frame.sprite(self.check, at(8.0, 10.5), shining());
            }
            return;
        }
        // It drops out for a moment now and then.
        if self.tick % 233 < 5 {
            return;
        }
        let glow = [r, g, b, 0.03 + 0.05 * look.power as f32];
        dot(frame, at(8.0, 10.5), Vec2::new(8.0, 5.0), glow);
        const BEAT: [f64; 16] = [
            2.0, 2.0, 2.0, 1.0, 2.0, 4.0, 0.0, 3.0, 2.0, 2.0, 2.0, 2.0, 2.0, 2.0, 2.0, 2.0,
        ];
        let busy = look.power > 0.5;
        let step = self.tick / if busy { 3 } else { 6 };
        for x in 0..8_u32 {
            let along = f64::from(x) + 4.5;
            if busy {
                let t = step as f64 + f64::from(x);
                let y = (2.0 + 1.9 * libm::sin(t * 0.8)).round();
                let z = (2.0 + 1.6 * libm::sin(t * 0.45 + 2.0)).round();
                dot(
                    frame,
                    at(along, z + 8.5),
                    Vec2::ONE,
                    srgb_rgb(0xd9, 0x72, 0x2b),
                );
                dot(frame, at(along, y + 8.5), Vec2::ONE, [r, g, b, 1.0]);
            } else {
                let y = BEAT[((step + u64::from(x)) % 16) as usize];
                // It fades away to the left.
                let thin = 0.35 + 0.08 * x as f32;
                dot(frame, at(along, y + 8.5), Vec2::ONE, [r, g, b, thin]);
            }
        }
        let line = at(8.0, 8.5 + (self.tick / 7 % 5) as f64);
        dot(frame, line, Vec2::new(8.0, 1.0), [r, g, b, 0.1]);
    }

    /// Whether the lamp on an auto drill is on: always while it digs, and
    /// blinking to call for coal or room.
    fn signals(&self, look: &Look) -> bool {
        match look.bore {
            Bore::Digging | Bore::Hard => true,
            Bore::Cold => self.tick % 40 < 22,
            Bore::Full => self.tick % 72 < 44,
        }
    }

    /// The rod in the node, and the bit at the end of it.
    fn rod(&self, station: &Station, look: &Look, frame: &mut Frame<'_>) {
        if !look.rod.out() {
            return;
        }
        let foot = station.foot();
        look.rod.draw(foot, look.turned, frame);
        let shiver = if look.power > 0.5 && look.turned / 2 % 2 == 1 {
            PIXEL
        } else {
            0.0
        };
        let deep = (look.rod.deep / PIXEL).round() * PIXEL;
        let tip = foot + DVec2::new(0.0, deep + shiver);
        let bright = look.power as f32;
        if bright > 0.05 {
            // The rock around it is hot, and flickers.
            let hot = bright * (0.35 + 0.3 * self.dice.unit(5, (self.tick / 3) as i32) as f32);
            for size in [
                Vec2::new(8.0, 4.0),
                Vec2::new(4.0, 8.0),
                Vec2::new(6.0, 6.0),
            ] {
                dot(frame, tip, size, [0.95, 0.36, 0.08, 0.6 * hot]);
            }
        }
        let bit = self.bit[(look.turned / 2 % 3) as usize];
        let how = Sprite {
            lit: 0.7 - 0.6 * bright,
            ..Sprite::default()
        };
        frame.sprite(bit, tip, how);
    }

    /// The piece that comes up from the node into the auto drill.
    fn piece(&self, station: &Station, look: &Look, frame: &mut Frame<'_>) {
        if look.lift >= look.way {
            return;
        }
        let t = f64::from(look.lift) / f64::from(look.way);
        let (from, to) = (station.foot().y + BITE, part(station, 0.0, 17.0).y);
        // It comes loose, and then it is pulled up faster and faster.
        let y = from + (to - from) * t * t * (1.6 - 0.6 * t);
        let sway = libm::sin(f64::from(look.lift) * 0.55) * (1.0 - t);
        let mid = DVec2::new(station.foot().x + sway * PIXEL, y);
        let [r, g, b, _] = self.pieces[look.piece];
        // A dark line around it, to tell it from the same ore behind it.
        let dark = srgb_rgb(0x17, 0x14, 0x1f);
        dot(frame, mid, Vec2::new(8.0, 5.0), dark);
        dot(frame, mid, Vec2::new(6.0, 7.0), dark);
        let how = Sprite {
            tint: [r * 1.25 + 0.04, g * 1.25 + 0.04, b * 1.25 + 0.04, 1.0],
            lit: 0.0,
            ..Sprite::default()
        };
        frame.sprite(self.chunk, mid, how);
        if look.lift < 12 {
            let white = [1.0, 0.98, 0.9, 1.0 - look.lift as f32 / 12.0];
            let long = 5.0 + look.lift as f32 / 2.0;
            dot(frame, mid, Vec2::new(long, 1.0), white);
            dot(frame, mid, Vec2::new(1.0, long), white);
        }
    }

    fn rig(&self, station: &Station, look: &Look, frame: &mut Frame<'_>) {
        let runs = look.power > 0.3;
        // It hops as it swallows a piece.
        let gulps = (look.way..look.way * 4 / 3).contains(&look.lift);
        let shake = if gulps {
            -2.0
        } else if runs && look.turned / 3 % 2 == 1 {
            -1.0
        } else {
            0.0
        };
        let at = |x: f64, y: f64| part(station, x, y + shake);
        let still = Sprite::default();
        self.rod(station, look, frame);
        let auger = self.auger[(look.turned / 3 % 4) as usize];
        frame.sprite(auger, part(station, 12.0, 25.5), still);
        self.piece(station, look, frame);
        frame.sprite(self.rig, station.middle(), still);
        if shake != 0.0 {
            frame.sprite(self.engine, at(12.0, 10.5), still);
        }
        let wheel = self.wheel[(look.turned / 4 % 4) as usize];
        frame.sprite(wheel, at(7.0, 15.0), still);
        if station.store.get(TANK).is_some() {
            frame.sprite(self.coal, at(6.5, 1.5), still);
        }
        self.burn(at(17.0, 13.0), look, frame);
        // Its lamp.
        let on = self.signals(look);
        let [r, g, b] = look.signal();
        let lamp = at(14.0, 6.0);
        if on {
            halo(frame, lamp, Vec2::new(4.0, 3.0), [r, g, b], 0.16);
        }
        let dim = if on { 1.0 } else { 0.25 };
        let how = Sprite {
            tint: [r * dim, g * dim, b * dim, 1.0],
            lit: if on { 0.0 } else { 0.8 },
            ..still
        };
        frame.sprite(self.beacon, lamp, how);
    }

    /// The fire behind a grate, `mid` its middle.
    fn burn(&self, mid: DVec2, look: &Look, frame: &mut Frame<'_>) {
        if look.power < 0.05 {
            return;
        }
        let how = Sprite {
            tint: [1.0, 1.0, 1.0, look.power as f32],
            ..shining()
        };
        let glow = [1.0, 0.35, 0.05, 0.25 * look.power as f32];
        dot(frame, mid, Vec2::new(6.0, 4.0), glow);
        frame.sprite(self.fire[(look.turned / 7 % 2) as usize], mid, how);
    }

    fn post(&self, game: &Mine, station: &Station, look: &Look, alpha: f64, frame: &mut Frame<'_>) {
        let at = |x: f64, y: f64| part(station, x, y);
        let power = look.power as f32;
        let flicker = 0.8 + 0.2 * self.dice.unit(3, (self.tick / 2) as i32) as f32;
        if power > 0.05 {
            // The air around the coil glows, behind it.
            let [r, g, b] = CYAN;
            for wide in [0.95, 1.15, 1.35, 1.55, 1.75, 1.95] {
                let glow = [r, g, b, 0.065 * power * flicker];
                ring(frame, at(8.0, 3.0), wide, wide, glow);
            }
        }
        frame.sprite(self.post, station.middle(), Sprite::default());
        self.burn(at(8.0, 17.0), look, frame);
        let [r, g, b] = CYAN;
        // It breathes a little even when nobody is there.
        let breath = 0.35 + 0.25 * libm::sin(self.tick as f64 * 0.05) as f32;
        let small = [r, g, b, breath.max(power)];
        dot(frame, at(12.5, 16.5), Vec2::ONE, small);
        if power < 0.05 {
            return;
        }
        // Power climbs the coil, winding by winding.
        for (row, y) in [10.5, 8.5, 6.5].into_iter().enumerate() {
            let t = (look.turned / 4 + 6 - row as u64) % 3;
            let thin = if t == 0 { 0.95 } else { 0.3 } * power;
            dot(
                frame,
                at(8.0, y),
                Vec2::new(6.0, 1.0),
                [1.0, 0.86, 0.6, thin],
            );
        }
        // Its edge shines.
        let shine = [0.8, 1.0, 1.0, 0.7 * power * flicker];
        dot(frame, at(7.5, 1.5), Vec2::new(9.0, 1.0), shine);
        dot(
            frame,
            at(8.0, 4.5),
            Vec2::new(8.0, 1.0),
            [r, g, b, 0.5 * power],
        );
        // Short sparks that lick around the coil, away from the robot.
        let away = if game.body.drawn(alpha).x > station.middle().x {
            -1.0
        } else {
            1.0
        };
        let turn = (self.tick / 5) as i32;
        for i in 0..3 {
            let roll = |salt: i32| self.dice.fork(30 + i).unit(salt, turn);
            if roll(0) > 0.45 * look.power {
                continue;
            }
            let from = at(8.0 + away * (2.0 + 5.0 * roll(1)), 1.0 + 3.0 * roll(2));
            let out = DVec2::new(away * (0.2 + 0.7 * roll(3)), -0.7 * roll(4) + 0.1);
            self.arc(from, from + out, 0.0, 2.5, i, 0.9 * power, frame);
        }
    }

    /// The light from a charging post to the robot.
    fn current(
        &self,
        game: &Mine,
        station: &Station,
        look: &Look,
        alpha: f64,
        frame: &mut Frame<'_>,
    ) {
        let robot = game.body.drawn(alpha);
        let coil = part(station, 8.0, 2.5);
        let side = (robot.x - coil.x).clamp(-1.0, 1.0);
        let from = coil + DVec2::new(side * 0.8, 0.0);
        let to = robot + DVec2::new(side * -0.5, 0.15);
        let power = look.power as f32;
        let [r, g, b] = CYAN;
        let bow = 0.35 + 0.12 * from.distance(to);
        self.arc(from, to, bow * 0.6, 3.5, 11, 0.4 * power, frame);
        self.arc(from, to, bow, 1.6, 7, power, frame);
        // Light on its way over, and where it arrives.
        let beat = (self.tick as f64 + alpha) / 26.0;
        for i in 0..2 {
            let t = (beat + f64::from(i) / 2.0).fract();
            let at = along(from, to, bow, t);
            dot(frame, at, Vec2::splat(4.0), [r, g, b, 0.3 * power]);
            dot(frame, at, Vec2::splat(2.0), [0.9, 1.0, 1.0, power]);
        }
        let pulse = 0.13 + 0.05 * libm::sin(self.tick as f64 * 0.21) as f32;
        halo(frame, to, Vec2::new(4.0, 4.0), CYAN, pulse * power);
    }

    /// A crooked line of light that changes all the time. It bows up by `bow`
    /// tiles and strays by up to `stray` pixels.
    #[expect(clippy::too_many_arguments, reason = "all of it is how one line looks")]
    fn arc(
        &self,
        from: DVec2,
        to: DVec2,
        bow: f64,
        stray: f64,
        salt: u64,
        thin: f32,
        frame: &mut Frame<'_>,
    ) {
        let long = from.distance(to) / PIXEL;
        let steps = (long * 1.2) as u32 + 1;
        let noise = self.dice.fork(20 + salt);
        let turn = (self.tick / 3) as f64 * 5.37;
        let across = (to - from).perp().normalize_or_zero();
        let [r, g, b] = CYAN;
        let mut last = DVec2::INFINITY;
        for i in 0..=steps {
            let t = f64::from(i) / f64::from(steps);
            let off = (noise.smooth(f64::from(i) / 4.5, turn) - 0.5) * 2.0 * stray;
            let still = (4.0 * t * (1.0 - t)).min(0.6) / 0.6;
            let at = along(from, to, bow, t) + across * off * still * PIXEL;
            let at = (at / PIXEL).floor() * PIXEL;
            if at == last {
                continue;
            }
            last = at;
            let mid = at + PIXEL / 2.0;
            dot(frame, mid, Vec2::splat(5.0), [r, g, b, 0.05 * thin]);
            dot(frame, mid, Vec2::splat(3.0), [r, g, b, 0.14 * thin]);
            dot(frame, mid, Vec2::ONE, [0.82, 1.0, 1.0, thin]);
        }
    }

    fn lit_charge(&self, charge: &Charge, frame: &mut Frame<'_>) {
        let mid = charge.at.center();
        let on = blinks(charge);
        // At the very end it swells.
        let near = 1.0 - f64::from(charge.left.min(8)) / 8.0;
        let how = Sprite {
            scale: 1.0 + 0.35 * near,
            ..if on { shining() } else { Sprite::default() }
        };
        if on {
            let size = Vec2::splat(9.0);
            halo(frame, mid, size, [1.0, 0.14, 0.06], 0.13);
        }
        frame.sprite(self.charge[usize::from(on)], mid, how);
        let tip = fuse(charge);
        let long = if (self.tick / 2).is_multiple_of(2) {
            Vec2::new(3.0, 1.0)
        } else {
            Vec2::new(1.0, 3.0)
        };
        halo(frame, tip, Vec2::ONE, [1.0, 0.6, 0.15], 0.25);
        dot(frame, tip, long, srgb_rgb(0xff, 0xd7, 0x5e));
        dot(frame, tip, Vec2::ONE, [1.0; 4]);
    }

    /// The machine in hand where it would stand, half there, and red where it
    /// can't.
    pub fn ghost(&self, game: &Mine, machine: Machine, frame: &mut Frame<'_>) {
        let (at, fits) = game.site(machine);
        let station = Station::new(machine, at, &game.items, &[]);
        let how = Sprite {
            tint: if fits {
                [1.0, 1.0, 1.0, 0.55]
            } else {
                [1.0, 0.16, 0.12, 0.55]
            },
            lit: 0.0,
            ..Sprite::default()
        };
        let mid = station.middle();
        let snap = self.snap.as_ref();
        if let Some((snap, node)) = snap.and_then(|snap| Some((snap, game.node_at(snap.at)?))) {
            // Corners close around the node, and then they breathe.
            let breath = 0.5 - 0.5 * libm::cos(f64::from(snap.age) * 0.11);
            let wide = 2.0 + 9.0 * (1.0 - snap.near()) + breath * 1.6;
            let [r, g, b] = if snap.fits {
                [1.0, 0.9, 0.5]
            } else {
                [1.0, 0.3, 0.22]
            };
            let color = [r, g, b, snap.near() as f32];
            Hearts::frame(node, wide, color, frame);
        }
        match machine {
            Machine::Lab => {
                frame.sprite(self.lab, mid, how);
                self.dish(&station, 1, how, frame);
                frame.sprite(self.arm, part(&station, 28.5, 8.5), how);
            }
            Machine::Rig => {
                // It drops onto the node.
                let high = self.snap.as_ref().map_or(0.0, |snap| 1.0 - snap.near());
                let up = DVec2::new(0.0, libm::floor(high * 7.0) * PIXEL);
                frame.sprite(self.auger[0], part(&station, 12.0, 25.5) - up, how);
                frame.sprite(self.rig, mid - up, how);
                frame.sprite(self.wheel[0], part(&station, 7.0, 15.0) - up, how);
            }
            Machine::Post => frame.sprite(self.post, mid, how),
            Machine::Pod
            | Machine::Furnace
            | Machine::BlastFurnace
            | Machine::Winch
            | Machine::Loader
            | Machine::SteelLoader
            | Machine::Hatch
            | Machine::Door => {}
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
        self.charge[0]
    }
}

/// A point on the way from one place to another, over a bow.
fn along(from: DVec2, to: DVec2, bow: f64, t: f64) -> DVec2 {
    from.lerp(to, t) - DVec2::new(0.0, bow * 4.0 * t * (1.0 - t))
}

/// Where a charge's fuse burns.
fn fuse(charge: &Charge) -> DVec2 {
    charge.at.center() + DVec2::new(2.5, -3.5) * PIXEL
}

/// Whether a charge's lamp is on. It blinks faster and faster.
fn blinks(charge: &Charge) -> bool {
    let left = f64::from(charge.left);
    left < 8.0 || (8.0 * libm::log(1.0 + left / 32.0)).fract() < 0.45
}

impl Look {
    fn new(station: &Station, placed: bool) -> Self {
        // One in a world that was just loaded may be at work already.
        let works = station.machine == Machine::Rig && station.works();
        let deep = if works && !placed { BITE } else { 0.0 };
        Self {
            at: station.at,
            power: if station.works() && !placed { 1.0 } else { 0.0 },
            turned: 0,
            bore: Bore::Digging,
            rod: Rod { deep },
            studied: STUDIED,
            sample: 0,
            done: station.done,
            lift: 2 * LIFT,
            way: LIFT,
            piece: 0,
        }
    }

    /// Moves `power` towards what it is now.
    fn runs(&mut self, on: bool) {
        self.power += (f64::from(u8::from(on)) - self.power) * 0.12;
        if on {
            self.turned += 1;
        }
    }

    /// The colour of an auto drill's lamp.
    fn signal(&self) -> [f32; 3] {
        let [r, g, b, _] = match self.bore {
            Bore::Digging => srgb_rgb(0x8f, 0xff, 0x55),
            Bore::Cold => srgb_rgb(0xff, 0x4a, 0x38),
            Bore::Full | Bore::Hard => srgb_rgb(0xff, 0xc8, 0x32),
        };
        [r, g, b]
    }

    fn research(
        &mut self,
        game: &Mine,
        station: &Station,
        open: bool,
        found_out: bool,
        smoke: &mut Smoke,
    ) {
        self.runs(open);
        // The dish turns all the time, and faster while someone is there.
        self.turned += 1;
        self.studied = (self.studied + 1).min(STUDIED);
        if found_out {
            self.studied = 0;
            let glass = part(station, 22.0, 11.0);
            smoke.sparks(glass, 26, 11.0, station.foot().y);
            for side in [-1.0, 1.0] {
                let out = DVec2::new(side * 3.0, -2.5);
                smoke.puff(Stuff::Steam, part(station, 22.0 + side * 3.0, 3.0), out, 2);
            }
        }
        // What is in the glass changes only while it is empty, or at once
        // with the topic that is picked.
        let topic = game.base.desk.filter(|_| open).map(|desk| desk.plan);
        let topic = topic.and_then(|plan| game.topics.get(plan));
        if let Some((item, _)) = topic.and_then(|topic| topic.takes.first())
            && (self.studied >= STUDIED || self.studied == NEXT)
        {
            self.sample = item.0 as usize;
        }
    }

    /// `beat` counts the ticks if it is near enough to be seen.
    fn drill(
        &mut self,
        game: &Mine,
        station: &Station,
        beat: Option<u64>,
        smoke: &mut Smoke,
        chips: &mut Vec<(DVec2, Kind, u32)>,
    ) {
        let works = station.works();
        self.runs(works);
        self.bore = game.bore(station);
        self.lift = (self.lift + 1).min(2 * LIFT);
        // The bit goes deeper with every piece, and comes up with it.
        let mut goal = 0.0;
        if let Some((item, ticks)) = game.yields(station) {
            if station.done < self.done && station.done > 0 {
                self.lift = 0;
                // A fast one is done with it before the next is loose.
                self.way = LIFT.min(ticks * 2 / 3);
                self.piece = item.0 as usize;
            }
            let part = f64::from(station.done) / f64::from(ticks);
            goal = BITE + DEEPER * if self.lift < self.way / 2 { 0.0 } else { part };
        }
        self.done = station.done;
        self.rod.reach(goal);
        let Some(beat) = beat.filter(|_| works) else {
            return;
        };
        if beat.is_multiple_of(19) {
            let rise = DVec2::new(1.4 + smoke.spread(), -3.2);
            let size = if beat.is_multiple_of(2) { 1 } else { 2 };
            smoke.puff(Stuff::Smoke, part(station, 18.5, 2.0), rise, size);
        }
        // Bits of the ore fly out of the hole.
        let mouth = station.foot() - DVec2::new(0.0, 0.2);
        if let Some(node) = game.node_under(station) {
            if self.lift == 0 {
                chips.push((mouth, node.ore, 9));
            } else if beat.is_multiple_of(8) {
                chips.push((mouth, node.ore, 1));
            }
        }
        if beat.is_multiple_of(11) {
            smoke.sparks(mouth, 1, 5.0, station.foot().y);
        }
        if beat.is_multiple_of(41) {
            let side = if beat.is_multiple_of(2) { -1.0 } else { 1.0 };
            let foot = station.foot() + DVec2::new(side * 0.5, -0.2);
            smoke.puff(Stuff::Dust, foot, DVec2::new(side * 2.0, -0.8), 3);
        }
        if self.lift == self.way {
            let out = DVec2::new(-1.6, -2.6);
            smoke.puff(Stuff::Steam, part(station, 9.0, 3.0), out, 2);
        }
    }

    fn charge(&mut self, game: &Mine, station: &Station, beat: Option<u64>, smoke: &mut Smoke) {
        self.runs(station.works());
        let Some(beat) = beat.filter(|_| station.works()) else {
            return;
        };
        if beat.is_multiple_of(24) {
            let rise = DVec2::new(1.4 + smoke.spread(), -2.8);
            smoke.puff(Stuff::Smoke, part(station, 13.0, 7.5), rise, 2);
        }
        if beat.is_multiple_of(33) {
            smoke.sparks(part(station, 8.0, 2.0), 2, 4.0, station.foot().y);
            smoke.sparks(game.body.pos, 1, 4.0, game.body.feet().y);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use overburden::blast::FUSE;

    #[test]
    fn a_charge_blinks_faster_towards_the_end() {
        let on = |left| {
            let at = TilePos::new(0, 0);
            blinks(&Charge { at, left })
        };
        let turns = |from: u32, to: u32| (from..to).filter(|&n| on(n) != on(n + 1)).count();
        let (late, early) = (turns(8, FUSE / 2), turns(FUSE / 2, FUSE));
        assert!(late > early, "{late} and {early}");
        assert!(early >= 4);
    }
}
