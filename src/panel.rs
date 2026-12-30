//! The one container that every part of the interface sits in, and the pieces
//! that go inside it: wells, item rows, slots, keys and tags.

use std::sync::LazyLock;

use oxel_2d::{Art, ArtError, Canvas, SpriteId, srgb_rgb};
use oxel_tiles::Noise;

pub const CREAM: u32 = 0xfbf1dc;
pub const GOLD: u32 = 0xffd75e;
pub const RED: u32 = 0xff6a55;
pub const WHITE: u32 = 0xffffff;
/// Text on ground that nothing can be done with.
const FADED: u32 = 0xa39a98;
const PIT: u32 = 0x0d0a12;

/// How tall an item's row is.
pub const ROW: i32 = 18;

/// The frame's colours.
pub struct Look {
    outline: u32,
    light: u32,
    mid: u32,
    dark: u32,
    /// The body, from top to bottom.
    body: [u32; 2],
    /// The corner plates, light to dark, if it has any.
    plates: Option<[u32; 3]>,
    /// Whether the frame has a wood grain.
    grain: bool,
}

/// The frames the player can pick from.
pub const LOOKS: [Look; 3] = [
    // Timber
    Look {
        outline: 0x1b100d,
        light: 0xc9965a,
        mid: 0x9a6635,
        dark: 0x68411f,
        body: [0x2b2023, 0x211a20],
        plates: Some([0xc3ccd8, 0x7f8a9c, 0x4a5162]),
        grain: true,
    },
    // Steel
    Look {
        outline: 0x11121a,
        light: 0x8f9ab0,
        mid: 0x5b657b,
        dark: 0x3a4256,
        body: [0x272a38, 0x1e202c],
        plates: Some([0xffc06a, 0xe0822f, 0x9a4a1a]),
        grain: false,
    },
    // Robot shell
    Look {
        outline: 0x1a1220,
        light: 0xffc878,
        mid: 0xee8f38,
        dark: 0xa9501d,
        body: [0x1b2c44, 0x142236],
        plates: None,
        grain: false,
    },
];

/// A layer's ground as a background: its colour and that of its edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ground {
    mid: u32,
    edge: u32,
    /// Whether grass grows on it.
    turf: bool,
}

impl Ground {
    /// Its colour from afar.
    pub fn color(self) -> u32 {
        self.mid
    }
}

/// The ground called `name` in `tiles.ron`.
pub fn ground(name: &str) -> Ground {
    let (mid, edge) = match name {
        "dirt" => (0x6f4a2c, 0x3a2415),
        "deepstone" => (0x53658c, 0x252f47),
        "granite" => (0x834d5f, 0x2c1720),
        "made" => (0x5c3628, 0x24120d),
        _ => (0x868d9c, 0x3f434f),
    };
    Ground {
        mid,
        edge,
        turf: name == "dirt",
    }
}

/// An `rrggbb` colour as the canvas takes it.
pub fn ink(color: u32) -> [f32; 4] {
    static LINEAR: LazyLock<Vec<f32>> =
        LazyLock::new(|| (0..=255).map(|byte| srgb_rgb(byte, 0, 0)[0]).collect());
    let [_, r, g, b] = color.to_be_bytes();
    let part = |byte: u8| LINEAR[usize::from(byte)];
    [part(r), part(g), part(b), 1.0]
}

/// `color` over whatever is there. The picture blends light and not colour
/// values, which makes shadows weaker and glows stronger than they are in a
/// drawing program, so this bends `alpha` back.
pub fn over(color: u32, alpha: f32) -> [f32; 4] {
    let [r, g, b, _] = ink(color);
    let clear = 1.0 - alpha.clamp(0.0, 1.0);
    let alpha = if color == 0 {
        1.0 - clear * clear
    } else {
        alpha * alpha.max(0.0).sqrt()
    };
    [r, g, b, alpha]
}

/// The sprites that panels are made of.
#[derive(Clone, Copy)]
pub struct Stuff {
    grain: SpriteId,
    turf: SpriteId,
}

impl Stuff {
    pub fn new(art: &Art) -> Result<Self, ArtError> {
        Ok(Self {
            grain: art.sprite("grain")?,
            turf: art.sprite("turf")?,
        })
    }
}

/// An item's row.
pub struct Row {
    pub icon: SpriteId,
    /// Left out when the player wants icons only.
    pub name: Option<String>,
    pub count: String,
    /// How far from the right edge the count ends.
    pub inset: i32,
    /// What it is worth, and how far from the right edge each price ends.
    pub prices: Vec<(String, i32)>,
    pub color: u32,
    pub ground: Ground,
    /// How far it has unfolded, from 0 to 1.
    pub open: f32,
    /// How brightly it still shines after getting more, from 0 to 1.
    pub glow: f32,
    /// How far its icon is off the ground.
    pub hop: i32,
    /// A key that does something with it, and what.
    pub key: Option<(String, &'static str)>,
    /// Whether to point it out.
    pub picked: bool,
    /// Whether it goes with what is open.
    pub mark: bool,
    /// Whether nothing can be done with it.
    pub dim: bool,
}

/// A place in the hotbar.
pub struct Slot {
    /// What is in it, or `None` if the robot doesn't have that yet.
    pub icon: Option<SpriteId>,
    /// The number of its key, if it has one.
    pub number: Option<usize>,
    /// Whether it is in hand.
    pub picked: bool,
    /// How far it has opened, from 0 to 1.
    pub open: f32,
    /// How brightly it still shines after getting more, from 0 to 1.
    pub glow: f32,
    /// How far its icon is off the ground.
    pub hop: i32,
    /// How many there are, if they run out.
    pub count: Option<String>,
    /// Whether none are left.
    pub none: bool,
}

/// How tall rows of items are together, each `tall` when it is unfolded.
pub fn rows_height(rows: &[Row], tall: i32) -> i32 {
    groups(rows, tall).iter().map(|group| group.height).sum()
}

/// Where the top left corner of each row's icon is in a list at `(x, y)`.
pub fn places(rows: &[Row], x: i32, y: i32, tall: i32) -> Vec<[i32; 2]> {
    let mut places = Vec::new();
    let mut top = y as f32;
    for (i, group) in groups(rows, tall).iter().enumerate() {
        let rows = &rows[group.rows.clone()];
        let open: f32 = rows.iter().map(|row| row.open).sum();
        let spare = group.height as f32 - open * tall as f32;
        // Above the rows is grass, and below them a little ground.
        let above = if i == 0 && group.ground.turf {
            spare * 0.6
        } else {
            0.0
        };
        let mut at = top + above;
        for row in rows {
            places.push([x + 5, at.round() as i32 + 1]);
            at += row.open * tall as f32;
        }
        top += group.height as f32;
    }
    places
}

/// Rows that share a ground.
struct Group {
    ground: Ground,
    rows: std::ops::Range<usize>,
    height: i32,
}

fn groups(rows: &[Row], tall: i32) -> Vec<Group> {
    let mut groups = Vec::new();
    let mut at = 0;
    for part in rows.chunk_by(|a, b| a.ground == b.ground) {
        let open: f32 = part.iter().map(|row| row.open).sum();
        let most = part.iter().map(|row| row.open).fold(0.0, f32::max);
        let turf = if at == 0 && part[0].ground.turf {
            3.0
        } else {
            0.0
        };
        groups.push(Group {
            ground: part[0].ground,
            rows: at..at + part.len(),
            height: (open * tall as f32 + most * (2.0 + turf)).round() as i32,
        });
        at += part.len();
    }
    groups
}

/// Draws panels on a canvas.
pub struct Panel<'a> {
    canvas: Canvas<'a>,
    look: &'static Look,
    stuff: Stuff,
}

impl<'a> Panel<'a> {
    pub fn new(canvas: Canvas<'a>, look: &'static Look, stuff: Stuff) -> Self {
        Self {
            canvas,
            look,
            stuff,
        }
    }

    pub fn canvas(&self) -> &Canvas<'a> {
        &self.canvas
    }

    /// Draws in the colours of another frame from here on.
    pub fn set_look(&mut self, look: &'static Look) {
        self.look = look;
    }

    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: u32) {
        self.canvas.rect([x, y, w, h], ink(color));
    }

    /// A see-through rectangle.
    pub fn veil(&mut self, x: i32, y: i32, w: i32, h: i32, color: u32, alpha: f32) {
        self.canvas.rect([x, y, w, h], over(color, alpha));
    }

    pub fn sprite(&mut self, sprite: SpriteId, x: i32, y: i32) {
        self.canvas.sprite(sprite, [x, y], [1.0; 4]);
    }

    /// A sprite with only `light` on it, from 0 to 1.
    pub fn lit_sprite(&mut self, sprite: SpriteId, x: i32, y: i32, light: f32) {
        let tint = [light, light, light, 1.0];
        self.canvas.sprite(sprite, [x, y], tint);
    }

    /// A rectangle with its corners cut to a radius of up to 5.
    pub fn round(&mut self, [x, y, w, h]: [i32; 4], radius: usize, color: [f32; 4]) {
        let cuts: &[i32] = match radius {
            0 => &[],
            1 | 2 => &[1],
            3 => &[2, 1],
            4 => &[3, 1, 1],
            _ => &[3, 2, 1],
        };
        let deep = cuts.len() as i32;
        for (row, cut) in (0..).zip(cuts) {
            self.canvas.rect([x + cut, y + row, w - 2 * cut, 1], color);
            self.canvas
                .rect([x + cut, y + h - 1 - row, w - 2 * cut, 1], color);
        }
        self.canvas.rect([x, y + deep, w, h - 2 * deep], color);
    }

    /// Text whose capitals have their top at `y`, with a shadow.
    pub fn text(&mut self, x: i32, y: i32, text: &str, color: u32) {
        self.canvas.text([x + 1, y - 1], text, ink(0x0e0b14));
        self.canvas.text([x, y - 2], text, ink(color));
    }

    /// As [`Panel::text`], see-through. An `alpha` of 1 covers.
    pub fn faint_text(&mut self, x: i32, y: i32, text: &str, color: u32, alpha: f32) {
        self.canvas
            .text([x + 1, y - 1], text, over(0x0e0b14, alpha));
        self.canvas.text([x, y - 2], text, over(color, alpha));
    }

    /// As [`Panel::text`], ending at `x`.
    pub fn text_to(&mut self, x: i32, y: i32, text: &str, color: u32) {
        self.text(x - self.canvas.width(text), y, text, color);
    }

    /// Dark text without a shadow, for something bright.
    pub fn dark_text(&mut self, x: i32, y: i32, text: &str) {
        self.canvas.text([x, y - 2], text, ink(0x2a2028));
    }

    /// The container, with 5 pixels of frame on each side.
    pub fn frame(&mut self, x: i32, y: i32, w: i32, h: i32) {
        self.plain_frame(x, y, w, h);
        let look = self.look;
        if let Some([light, mid, dark]) = look.plates {
            for (x, y) in [
                (x - 1, y - 1),
                (x + w - 8, y - 1),
                (x - 1, y + h - 8),
                (x + w - 8, y + h - 8),
            ] {
                self.round([x, y, 9, 9], 2, ink(look.outline));
                self.rect(x + 1, y + 1, 7, 7, mid);
                self.rect(x + 1, y + 1, 7, 1, light);
                self.rect(x + 1, y + 1, 1, 7, light);
                self.rect(x + 1, y + 7, 7, 1, dark);
                self.rect(x + 7, y + 1, 1, 7, dark);
                // A rivet.
                self.rect(x + 3, y + 3, 3, 3, dark);
                self.rect(x + 3, y + 3, 2, 2, light);
            }
        } else {
            for (x, y) in [
                (x + 3, y + 2),
                (x + w - 5, y + 2),
                (x + 3, y + h - 4),
                (x + w - 5, y + h - 4),
            ] {
                self.rect(x, y, 2, 2, look.dark);
                self.rect(x, y, 1, 1, look.light);
            }
        }
    }

    /// The container without its corners.
    fn plain_frame(&mut self, x: i32, y: i32, w: i32, h: i32) {
        let look = self.look;
        self.round([x - 1, y + 1, w + 2, h + 3], 5, over(0, 0.27));
        self.round([x, y + 2, w, h + 1], 4, over(0, 0.35));
        let radius = if look.plates.is_some() { 2 } else { 4 };
        self.round([x, y, w, h], radius + 1, ink(look.outline));
        self.round([x + 1, y + 1, w - 2, h - 2], radius, ink(look.mid));
        let cut = 1 + radius as i32;
        self.rect(x + cut, y + 1, w - 2 * cut, 1, look.light);
        self.rect(x + 1, y + cut, 1, h - 2 * cut, look.light);
        self.rect(x + cut, y + h - 2, w - 2 * cut, 1, look.dark);
        self.rect(x + w - 2, y + cut, 1, h - 2 * cut, look.dark);
        if look.grain {
            let noise = Noise::new(3);
            let mut streaks = |long: i32, side: i32, across: bool| {
                for at in (4..long - 4).step_by(5) {
                    for (id, line) in [(0, 2), (1, side - 4)] {
                        let long = 5.min(long - 4 - at);
                        if noise.fork(id).unit(at / 5, side) > 0.62 {
                            let rect = if across {
                                [x + at, y + line, long, 1]
                            } else {
                                [x + line, y + at, 1, long]
                            };
                            self.canvas.rect(rect, over(look.dark, 0.7));
                        }
                    }
                }
            };
            streaks(w, h, true);
            streaks(h, w, false);
        }
        self.rect(x + 4, y + 4, w - 8, h - 8, look.outline);
        // The body darkens in steps.
        let (w, h) = (w - 10, h - 10);
        for step in 0..5 {
            let (from, to) = (h * step / 5, h * (step + 1) / 5);
            let [top, bottom] = look.body.map(ink);
            let part = step as f32 / 4.0;
            let mut color = [1.0; 4];
            for i in 0..3 {
                color[i] = top[i] + (bottom[i] - top[i]) * part;
            }
            self.canvas.rect([x + 5, y + 5 + from, w, to - from], color);
        }
        self.veil(x + 5, y + 5, w, 1, WHITE, 0.07);
        self.veil(x + 4, y + h + 6, w + 2, 1, look.light, 0.35);
    }

    /// Something let into the panel.
    pub fn well(&mut self, x: i32, y: i32, w: i32, h: i32, color: u32) {
        self.rect(x - 1, y - 1, w + 2, h + 2, self.look.outline);
        self.veil(x, y + h + 1, w, 1, WHITE, 0.11);
        self.rect(x, y, w, h, color);
    }

    /// The shadow that a well's rim throws on what is in it.
    pub fn inset(&mut self, x: i32, y: i32, w: i32, h: i32) {
        self.veil(x, y, w, 1, 0, 0.47);
        self.veil(x, y + 1, w, 1, 0, 0.24);
        self.veil(x, y, 1, h, 0, 0.31);
        self.veil(x + w - 1, y, 1, h, 0, 0.2);
    }

    /// Ground at `bright` of its colour, starting `from` pixels down its grain.
    pub fn ground(&mut self, rect: [i32; 4], ground: Ground, from: i32, bright: f32) {
        // The grain is grey, a little under white on average.
        let light = bright * bright * 1.18;
        let mut tint = ink(ground.mid).map(|part| part * light);
        tint[3] = 1.0;
        self.canvas
            .tiled(self.stuff.grain, rect, [rect[0], from], tint);
    }

    /// Grass along the top of some ground.
    pub fn turf(&mut self, x: i32, y: i32, w: i32) {
        let turf = self.stuff.turf;
        self.canvas.tiled(turf, [x, y, w, 6], [x, 0], [1.0; 4]);
    }

    /// Layers of ground from the top down, each with its height and at `bright`
    /// of its colour.
    pub fn layers(&mut self, [x, y, w]: [i32; 3], layers: &[(Ground, i32, f32)]) {
        let full: i32 = layers.iter().map(|&(_, height, _)| height).sum();
        let mut top = y;
        for (i, &(ground, height, bright)) in (0..).zip(layers) {
            self.ground([x, top, w, height], ground, 20 + i * 44, bright);
            top += height;
        }
        // Each ground overhangs the next along a ragged line.
        let mut edge = y;
        let above = layers.len().max(1) - 1;
        for (i, &(ground, height, bright)) in (0..).zip(layers).take(above) {
            edge += height;
            for at in (0..w).step_by(4) {
                let wide = 4.min(w - at);
                let drop = (Noise::new(9).unit(at / 4, i) * 4.0) as i32;
                let room = y + full - edge;
                let below = drop.min(room);
                let grain = 20 + i * 44 + height;
                self.ground([x + at, edge, wide, below], ground, grain, bright);
                if below < room {
                    self.rect(x + at, edge + below - 1, wide, 1, ground.edge);
                    for (down, alpha) in [(0, 0.47), (1, 0.27), (2, 0.12)] {
                        self.veil(x + at, edge + below + down, wide, 1, 0, alpha);
                    }
                }
            }
        }
    }

    /// Items on the ground they come from, let into the panel, with their
    /// icons at [`places`].
    pub fn rows(&mut self, x: i32, y: i32, w: i32, rows: &[Row], tall: i32) {
        let groups = groups(rows, tall);
        let full: i32 = groups.iter().map(|group| group.height).sum();
        self.well(x, y, w, full, 0x100d16);
        let layers = groups.iter().map(|group| {
            let bright = if group.ground.turf { 0.72 } else { 0.58 };
            (group.ground, group.height, bright)
        });
        self.layers([x, y, w], &layers.collect::<Vec<_>>());
        if groups.first().is_some_and(|group| group.ground.turf) {
            self.turf(x, y, w);
        }
        for (row, [_, top]) in rows.iter().zip(places(rows, x, y, tall)) {
            if row.open > 0.95 {
                self.row([x, top - 1, w, tall], row);
            }
        }
        self.inset(x, y, w, full);
    }

    fn row(&mut self, [x, y, w, h]: [i32; 4], row: &Row) {
        if row.glow > 0.0 {
            self.veil(x, y + 1, w, h - 1, row.color, row.glow * 0.6);
            self.veil(x, y + 1, 2, h - 1, WHITE, row.glow);
        }
        if row.picked {
            self.veil(x, y + 1, w, h - 1, WHITE, 0.2);
        }
        if row.picked || row.mark {
            self.rect(x, y + 1, 2, h - 1, GOLD);
        }
        let (color, price) = if row.dim {
            (FADED, FADED)
        } else if row.picked || row.glow > 0.3 {
            (WHITE, GOLD)
        } else {
            (CREAM, GOLD)
        };
        // The text sits in the middle of the row.
        let line = y + (h - 8) / 2;
        let light = if row.dim { 0.45 } else { 1.0 };
        self.lit_sprite(row.icon, x + 5, y + 1 - row.hop, light);
        self.text_to(x + w - row.inset, line, &row.count, color);
        for (text, inset) in &row.prices {
            self.text_to(x + w - inset, line, text, price);
        }
        let mut at = x + 25;
        if let Some(name) = &row.name {
            self.text(at, line, name, color);
            at += 7 + self.canvas.width(name);
        }
        if let Some((key, does)) = &row.key {
            at = self.key(at, line - 2, key, row.picked);
            if row.name.is_some() {
                let color = if row.picked { GOLD } else { 0xc9b092 };
                self.text(at - 1, line, does, color);
            }
        }
    }

    /// A key of the keyboard. Returns where to go on after it.
    pub fn key(&mut self, x: i32, y: i32, key: &str, bright: bool) -> i32 {
        self.key_in(x, y, key, if bright { GOLD } else { 0xf3e7cf })
    }

    /// As [`Panel::key`], in any colour.
    pub fn key_in(&mut self, x: i32, y: i32, key: &str, cap: u32) -> i32 {
        let w = self.canvas.width(key) + 8;
        self.round([x, y - 1, w, 15], 2, ink(0x120e16));
        self.round([x + 1, y, w - 2, 13], 2, ink(cap));
        self.rect(x + 1, y + 11, w - 2, 1, 0xc9b999);
        self.rect(x + 2, y + 12, w - 4, 1, 0xa8977c);
        self.canvas.text([x + 4, y - 1], key, ink(0x2a2028));
        x + w + 4
    }

    /// A square for something in the hotbar, 26 pixels wide. It is dark if
    /// the robot has nothing there.
    pub fn slot(&mut self, x: i32, y: i32, slot: &Slot) {
        const SIDE: i32 = 26;
        if slot.open < 1.0 {
            // Only its hole, for as long as it opens or closes.
            let w = (SIDE as f32 * slot.open).round() as i32;
            if w > 2 {
                self.well(x, y, w, SIDE, PIT);
                self.inset(x, y, w, SIDE);
            }
            return;
        }
        let picked = slot.picked;
        if picked {
            let around = |by: i32| [x - by, y - by, SIDE + 2 * by, SIDE + 2 * by];
            self.round(around(4), 4, over(GOLD, 0.3));
            self.round(around(3), 3, ink(self.look.outline));
            self.round(around(2), 2, ink(GOLD));
            self.rect(x - 1, y - 2, SIDE + 2, 1, 0xfff3b0);
            self.rect(x - 1, y + SIDE + 1, SIDE + 2, 1, 0xc98a1e);
        }
        let hole = match (slot.icon, picked) {
            (_, true) => 0x3a3040,
            (Some(_), false) => 0x15111c,
            (None, false) => PIT,
        };
        self.well(x, y, SIDE, SIDE, hole);
        if slot.glow > 0.0 {
            self.veil(x, y, SIDE, SIDE, GOLD, slot.glow * 0.6);
        }
        self.inset(x, y, SIDE, SIDE);
        let color = match (slot.icon, picked) {
            (_, true) => GOLD,
            (Some(_), false) => 0x8d8496,
            (None, false) => 0x3f3a48,
        };
        if let Some(number) = slot.number {
            self.digit(x + 2, y + 3, number, color);
        }
        let Some(icon) = slot.icon else {
            return;
        };
        match &slot.count {
            Some(count) => {
                let light = if slot.none { 0.3 } else { 1.0 };
                self.lit_sprite(icon, x + 6, y + 5 - slot.hop, light);
                let color = if slot.none { 0x6f687a } else { CREAM };
                // On top of a picture it needs an edge of its own.
                let (left, line) = (x + SIDE - 1 - self.canvas.width(count), y + SIDE - 10);
                for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1), (1, 1)] {
                    let at = [left + dx, line - 2 + dy];
                    self.canvas.text(at, count, ink(0x0e0b14));
                }
                self.canvas.text([left, line - 2], count, ink(color));
            }
            None => self.sprite(icon, x + 6, y + 5 - slot.hop),
        }
    }

    /// A digit, 3 pixels wide.
    fn digit(&mut self, x: i32, y: i32, digit: usize, color: u32) {
        const DIGITS: [&str; 10] = [
            "####.##.##.####",
            ".#.##..#..#.###",
            "##...#.#.#..###",
            "##...#.#...###.",
            "#.##.####..#..#",
            "####..##...###.",
            "####..####.####",
            "###..#.#..#..#.",
            "####.#####.####",
            "####.####..####",
        ];
        let dots = DIGITS.get(digit).copied().unwrap_or("");
        for (i, dot) in (0..).zip(dots.bytes()) {
            if dot == b'#' {
                self.rect(x + i % 3, y + i / 3, 1, 1, color);
            }
        }
    }

    /// A bar filled with `(colour, amount)` parts out of `most`.
    pub fn bar(&mut self, x: i32, y: i32, w: i32, parts: &[(u32, u64)], most: u64, full: bool) {
        const TALL: i32 = 9;
        self.well(x, y, w, TALL, PIT);
        let place = |amount: u64| {
            let share = amount as f64 / most.max(1) as f64;
            (share.min(1.0) * f64::from(w)).round() as i32
        };
        let mut sum = 0;
        for &(color, amount) in parts {
            let from = place(sum);
            sum += amount;
            let wide = place(sum) - from;
            self.rect(x + from, y, wide, TALL, color);
            self.veil(x + from, y, wide, 2, WHITE, 0.3);
            self.veil(x + from, y + 7, wide, 2, 0, 0.24);
            if wide > 2 {
                self.veil(x + from + wide - 1, y, 1, TALL, 0, 0.47);
            }
        }
        if full {
            for (x, y, w, h) in [
                (x - 1, y - 1, w + 2, 1),
                (x - 1, y + TALL, w + 2, 1),
                (x - 1, y, 1, TALL),
                (x + w, y, 1, TALL),
            ] {
                self.rect(x, y, w, h, RED);
            }
        } else {
            for tenth in 1..10 {
                self.veil(x + w * tenth / 10, y + 7, 1, 2, WHITE, 0.2);
            }
        }
    }

    /// A small label around `x`.
    pub fn tag(&mut self, x: i32, y: i32, text: &str) {
        self.tag_in(x, y, text, CREAM);
    }

    /// As [`Panel::tag`], in any colour. It stays on the screen.
    pub fn tag_in(&mut self, x: i32, y: i32, text: &str, color: u32) {
        let w = self.canvas.width(text) + 14;
        let most = self.canvas.size()[0] - w - 2;
        let x = (x - w / 2).min(most).max(2);
        self.plate([x, y, w, 16]);
        self.text(x + 7, y + 3, text, color);
    }

    /// The plate of a small label.
    pub fn plate(&mut self, [x, y, w, h]: [i32; 4]) {
        let look = self.look;
        self.round([x, y + 1, w, h], 2, over(0, 0.35));
        self.round([x, y, w, h], 2, ink(look.outline));
        self.round([x + 1, y + 1, w - 2, h - 2], 2, ink(look.mid));
        self.rect(x + 2, y + 1, w - 4, 1, look.light);
        self.rect(x + 2, y + 2, w - 4, h - 4, look.body[1]);
    }

    /// A label that points left at `(x, y)`.
    pub fn pointer_tag(&mut self, x: i32, y: i32, text: &str) {
        let look = self.look;
        let w = self.canvas.width(text) + 14;
        self.round([x, y - 9, w, 19], 2, over(0, 0.35));
        for i in 0..5 {
            self.rect(x - 5 + i, y - i, 1, 2 * i + 1, look.outline);
        }
        self.round([x, y - 10, w, 19], 2, ink(look.outline));
        self.round([x + 1, y - 9, w - 2, 17], 2, ink(look.mid));
        for i in 0..4 {
            self.rect(x - 3 + i, y - i, 1, 2 * i + 1, look.mid);
        }
        self.rect(x + 2, y - 9, w - 4, 1, look.light);
        self.rect(x + 3, y - 7, w - 6, 13, look.body[1]);
        self.text(x + 7, y - 5, text, CREAM);
    }

    /// A warning around `x`, with hazard stripes.
    pub fn warning(&mut self, x: i32, y: i32, text: &str) {
        let w = self.canvas.width(text) + 34;
        let x = x - w / 2;
        self.plain_frame(x, y, w, 24);
        self.rect(x + 5, y + 5, 10, 14, GOLD);
        for down in 0..14 {
            for across in 0..10 {
                if (across + down) % 6 < 3 {
                    self.rect(x + 5 + across, y + 5 + down, 1, 1, 0x1b1418);
                }
            }
        }
        self.text(x + 23, y + 7, text, GOLD);
    }

    /// News around `x`: a title and something smaller beside it.
    pub fn news(&mut self, x: i32, y: i32, ground: Ground, title: &str, more: &str) {
        let (first, second) = (self.canvas.width(title), self.canvas.width(more));
        let w = first + second + 42;
        let x = x - w / 2;
        self.frame(x, y, w, 32);
        self.well(x + 8, y + 8, w - 16, 16, PIT);
        self.ground([x + 8, y + 8, w - 16, 16], ground, 0, 0.62);
        self.inset(x + 8, y + 8, w - 16, 16);
        self.text(x + 16, y + 11, title, CREAM);
        self.text(x + 26 + first, y + 11, more, GOLD);
    }

    /// The colour of the frame's outline.
    pub fn outline(&self) -> u32 {
        self.look.outline
    }
}
