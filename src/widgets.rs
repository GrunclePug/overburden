//! The pieces that menus and windows are made of, on the panels everything
//! else is on.

use oxel_2d::{Canvas, SpriteId};
use oxel_core::libm;

use overburden::game::Mine;

use crate::panel::{CREAM, GOLD, Panel, RED, WHITE, ink, over};

/// Text that isn't the point.
pub const DIM: u32 = 0xa99fae;
/// What sliders and countdowns fill up with.
const ACCENT: u32 = 0xf2a03c;
/// The dark that widgets are let into.
const HOLE: u32 = 0x15111c;
/// How tall a menu item is.
pub const ITEM: i32 = 28;
/// How wide a slider's groove is.
pub const SLIDE: i32 = 118;
/// The room for the number after a slider.
const NUMBER: i32 = 34;

/// Light, middle, low and bottom shades of something to press.
type Shades = [u32; 4];
const ORANGE: Shades = [0xffc46e, 0xec8f37, 0xc86d22, 0x7a3a12];
const GREY: Shades = [0x5f5a6c, 0x3d3948, 0x332f3d, 0x1a1720];
const RUST: Shades = [0xff9a86, 0xcf4a3c, 0xa8332a, 0x5a1512];
const BLUE: Shades = [0x7c86a0, 0x545d75, 0x454d63, 0x272c3b];

/// The mouse during one picture.
#[derive(Clone, Copy)]
pub struct Hand {
    pub at: [i32; 2],
    pub moved: bool,
    pub clicked: bool,
    pub let_go: bool,
    /// Whether a button held down does what it does once more.
    pub again: bool,
}

impl Hand {
    pub fn over(&self, [x, y, w, h]: [i32; 4]) -> bool {
        let [cx, cy] = self.at;
        (x..x + w).contains(&cx) && (y..y + h).contains(&cy)
    }

    /// A hand that is nowhere, while something else has the player's attention.
    pub fn away(self) -> Self {
        Self {
            at: [-1, -1],
            moved: false,
            clicked: false,
            again: false,
            ..self
        }
    }
}

/// A picture on a button and a number beside it.
#[derive(Clone, Debug, PartialEq)]
pub struct Extra {
    pub icon: SpriteId,
    /// How many pixels each side of the picture has.
    pub side: i32,
    pub text: String,
}

/// A button's kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    /// What the player came for.
    Main,
    /// Something else they can do.
    Other,
    /// Nothing to do right now.
    Off,
}

/// What a battery's ten cells look like.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cells {
    /// How full it is, from 0 to 1.
    pub power: f64,
    /// Whether that is little.
    pub low: bool,
    /// How many times as long it lasts as the first one.
    pub times: f64,
    /// Ticks for as long as it charges, or `None`.
    pub beat: Option<u32>,
}

impl Cells {
    /// Those of the robot.
    pub fn of(game: &Mine, beat: Option<u32>) -> Self {
        Self {
            power: game.power,
            low: game.low || game.power <= 0.25,
            times: game.perks.battery,
            beat: beat.filter(|_| game.power < 1.0),
        }
    }
}

/// `text` in lines that fit into `width`.
pub fn wrap(canvas: &Canvas<'_>, text: &str, width: i32) -> Vec<String> {
    wrap_by(|line| canvas.width(line), text, width)
}

/// As [`wrap`], where `wide` says how wide a line is.
pub fn wrap_by(wide: impl Fn(&str) -> i32, text: &str, width: i32) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split(' ') {
        let line = lines.last_mut().expect("there is a line from the start");
        let longer = if line.is_empty() {
            word.to_owned()
        } else {
            format!("{line} {word}")
        };
        if line.is_empty() || wide(&longer) <= width {
            *line = longer;
        } else {
            lines.push(word.to_owned());
        }
    }
    lines
}

/// As [`wrap_by`], but the last line isn't much shorter than the others, if
/// that takes no more lines.
pub fn wrap_even(wide: impl Fn(&str) -> i32, text: &str, width: i32) -> Vec<String> {
    let mut best = wrap_by(&wide, text, width);
    loop {
        let most = best.iter().map(|line| wide(line)).max().unwrap_or(0);
        let last = best.last().map_or(0, |line| wide(line));
        let lines = wrap_by(&wide, text, most - 1);
        let wider = lines.iter().any(|line| wide(line) >= most);
        if 2 * last >= most || lines.len() > best.len() || wider {
            return best;
        }
        best = lines;
    }
}

impl Panel<'_> {
    /// Darkens everything drawn so far.
    pub fn shade(&mut self, alpha: f32) {
        let [w, h] = self.canvas().size();
        // One more than fits, for windows that don't divide evenly.
        self.veil(0, 0, w + 1, h + 1, 0, alpha);
    }

    /// A line across a panel.
    pub fn groove(&mut self, x: i32, y: i32, w: i32) {
        let outline = self.outline();
        self.rect(x, y, w, 1, outline);
        self.veil(x, y + 1, w, 1, WHITE, 0.2);
    }

    /// Text around `x`.
    pub fn text_mid(&mut self, x: i32, y: i32, text: &str, color: u32) {
        let half = self.canvas().width(text) / 2;
        self.text(x - half, y, text, color);
    }

    fn slab(&mut self, [x, y, w, h]: [i32; 4], [light, mid, low, bottom]: Shades) {
        let outline = self.outline();
        self.round([x, y, w, h], 3, ink(outline));
        self.round([x + 1, y + 1, w - 2, h - 2], 2, ink(bottom));
        self.round([x + 1, y + 1, w - 2, h - 5], 2, ink(mid));
        let half = (h - 5) / 2 + 2;
        self.veil(x + 2, y + half, w - 4, h - 5 - half, low, 0.75);
        self.rect(x + 3, y + 1, w - 6, 1, light);
    }

    /// Something to pick in a menu.
    pub fn item(&mut self, x: i32, y: i32, w: i32, icon: SpriteId, text: &str, picked: bool) {
        self.slab([x, y, w, ITEM], if picked { ORANGE } else { GREY });
        self.sprite(icon, x + 11, y + 8);
        self.text(x + 31, y + 9, text, if picked { WHITE } else { CREAM });
    }

    /// A page to turn to.
    pub fn tab(&mut self, [x, y, w]: [i32; 3], text: &str, on: bool, near: bool) {
        if on {
            self.slab([x, y, w, ITEM], ORANGE);
        } else {
            self.round([x, y, w, ITEM], 3, over(0, 0.3));
            if near {
                self.round([x, y, w, ITEM], 3, over(WHITE, 0.09));
            }
        }
        self.text(x + 28, y + 9, text, if on { WHITE } else { CREAM });
    }

    /// Something to press that has a key.
    pub fn button(&mut self, x: i32, y: i32, w: i32, text: &str, key: &str, main: bool) {
        let press = if main { Press::Main } else { Press::Other };
        self.press([x, y, w], text, Some(key), &[], press, false);
    }

    /// As [`Panel::button`], with a sum of money after its text.
    pub fn press(
        &mut self,
        [x, y, w]: [i32; 3],
        text: &str,
        key: Option<&str>,
        extras: &[Extra],
        press: Press,
        near: bool,
    ) {
        let shades = match press {
            Press::Main => ORANGE,
            Press::Other => BLUE,
            Press::Off => GREY,
        };
        self.slab([x, y, w, 23], shades);
        let live = press != Press::Off;
        if live && near {
            self.veil(x + 2, y + 1, w - 4, 18, WHITE, 0.16);
        }
        let mut wide = self.canvas().width(text);
        if let Some(key) = key {
            wide += self.canvas().width(key) + 13;
        }
        for extra in extras {
            wide += extra.side + 11 + self.canvas().width(&extra.text);
        }
        let mut at = x + (w - wide) / 2;
        if let Some(key) = key {
            let cap = if live { 0xf3e7cf } else { 0x8d8496 };
            at = self.key_in(at, y + 4, key, cap) + 1;
        }
        self.text(at, y + 6, text, if live { CREAM } else { DIM });
        at += self.canvas().width(text);
        for extra in extras {
            at += 8;
            self.sprite(extra.icon, at, y + 10 - extra.side / 2);
            at += extra.side + 3;
            self.text(at, y + 6, &extra.text, 0xfff3b0);
            at += self.canvas().width(&extra.text);
        }
    }

    /// Something small to press, 17 pixels tall and ending at `x`. Returns how
    /// wide it is.
    pub fn chip(&mut self, x: i32, y: i32, text: &str, sure: bool, near: bool) -> i32 {
        let w = self.canvas().width(text) + 14;
        self.slab([x - w, y, w, 19], if sure { RUST } else { GREY });
        if near {
            self.veil(x - w + 2, y + 1, w - 4, 14, WHITE, 0.14);
        }
        self.text(x - w + 7, y + 4, text, CREAM);
        w
    }

    /// A small square to click, 13 pixels wide, with a sign on it.
    pub fn tick(&mut self, x: i32, y: i32, sign: &str, on: bool, near: bool) {
        self.round([x, y, 13, 13], 2, ink(if on { 0x54496a } else { 0x2b2532 }));
        if on {
            self.rect(x + 1, y, 11, 1, 0x7a6d92);
        }
        if near && on {
            self.veil(x, y, 13, 13, WHITE, 0.25);
        }
        let half = self.canvas().width(sign) / 2;
        self.text(x + 7 - half, y + 2, sign, if on { CREAM } else { 0x6d6478 });
    }

    /// A page of a window to turn to, 19 pixels tall.
    pub fn page(&mut self, [x, y, w]: [i32; 3], text: &str, on: bool, near: bool) {
        if on {
            self.slab([x, y, w, 19], ORANGE);
        } else {
            self.round([x, y, w, 18], 3, over(0, 0.35));
            if near {
                self.round([x, y, w, 18], 3, over(WHITE, 0.1));
            }
        }
        let color = match (on, near) {
            (true, _) => WHITE,
            (false, true) => CREAM,
            (false, false) => 0xcdc4d2,
        };
        self.text_mid(x + w / 2, y + 4, text, color);
    }

    /// A section to turn to, 22 pixels wide and tall.
    pub fn rack(&mut self, [x, y]: [i32; 2], icon: SpriteId, on: bool, near: bool) {
        if on {
            self.slab([x, y, 22, 22], ORANGE);
        } else {
            self.round([x, y, 22, 21], 3, over(0, 0.35));
            if near {
                self.round([x, y, 22, 21], 3, over(WHITE, 0.1));
            }
        }
        let light = if on || near { 1.0 } else { 0.72 };
        self.lit_sprite(icon, x + 3, y + 2, light);
    }

    /// Where a list of `all` rows stands of which `most` show, from `first`.
    pub fn scrollbar(&mut self, [x, y, h]: [i32; 3], first: usize, most: usize, all: usize) {
        self.rect(x, y, 4, h, 0x0d0a12);
        let knob = (h * most as i32 / all.max(1) as i32).max(8);
        let down = (h - knob) * first as i32 / (all - most).max(1) as i32;
        self.rect(x, y + down, 4, knob, 0x7c86a0);
        self.rect(x, y + down, 1, knob, 0xb9c4d0);
    }

    /// What a key does to something in the world, around `x` and standing on
    /// `y`. It unfolds from its key as `part` goes from 0 to 1.
    pub fn prompt(&mut self, x: i32, y: i32, key: Option<&str>, name: &str, part: f32) -> [i32; 4] {
        let cap = key.map_or(0, |key| self.canvas().width(key) + 13);
        let full = cap + self.canvas().width(name) + 12;
        let least = if cap > 0 { cap + 7 } else { 16 };
        let w = least + ((full - least) as f32 * part).round() as i32;
        let y = y - 20 + ((1.0 - part) * 7.0).round() as i32;
        let x = x - w / 2;
        self.plate([x, y, w, 21]);
        if let Some(key) = key {
            self.key(x + 6, y + 4, key, false);
        }
        if part > 0.9 {
            self.text(x + cap + 6, y + 6, name, CREAM);
        }
        [x, y, w, 21]
    }

    /// A key with an arrow before it for the way that it moves something. It
    /// is dark if that `goes` no farther.
    pub fn drive_key(&mut self, [x, y]: [i32; 2], key: &str, up: bool, goes: bool) {
        let (arrow, cap) = if goes {
            (GOLD, 0xf3e7cf)
        } else {
            (0x6f687a, 0x8d8496)
        };
        for (drop, color) in [(1, 0x0e0b14), (0, arrow)] {
            for i in 0..4 {
                let down = if up { 4 + i } else { 8 - i };
                self.rect(x + 3 - i, y + down + drop, 2 * i + 1, 1, color);
            }
        }
        self.key_in(x + 10, y, key, cap);
    }

    /// A battery whose first cell is at `(x, y)`. A bigger one has two rows of
    /// cells, and the biggest is made of crystal.
    pub fn battery(&mut self, [x, y]: [i32; 2], [wide, tall]: [i32; 2], cells: Cells) {
        let outline = self.outline();
        // Half pixels between the cells.
        let place = |cell: i32| (cell * (2 * wide + 3) + 1) / 2;
        let long = place(9) + wide;
        self.rect(x - 2, y - 1, long + 5, tall + 2, outline);
        self.rect(x - 1, y - 2, long + 3, tall + 4, outline);
        self.rect(x + long + 3, y + 2, 3, tall - 4, outline);
        self.rect(x + long + 3, y + 3, 2, tall - 6, 0x8d8496);
        let (light, dark) = if cells.low {
            (0xff6a55, 0xc43c33)
        } else if cells.times > 2.0 {
            (0xdcb0ff, 0x9a5fe0)
        } else {
            (0x6cecff, 0x2fa9cf)
        };
        let rows = if cells.times > 1.0 {
            let half = (tall - 1) / 2;
            vec![(y, half), (y + half + 1, tall - half - 1)]
        } else {
            vec![(y, tall)]
        };
        let full = (cells.power * 10.0).ceil() as i32;
        for cell in 0..10 {
            let x = x + place(cell);
            for &(y, tall) in &rows {
                if cell < full {
                    let top = tall - tall * 5 / 11;
                    self.rect(x, y, wide, top, light);
                    self.rect(x, y + top, wide, tall - top, dark);
                    self.veil(x, y, wide, 1, WHITE, 0.6);
                } else {
                    self.rect(x, y, wide, tall, 0x2a2533);
                    self.veil(x, y, wide, 2, 0, 0.35);
                }
            }
        }
        // The cell that fills up now.
        if let Some(beat) = cells.beat {
            let glow = libm::sinf(beat as f32 * 0.13) * 0.5 + 0.5;
            let x = x + place(full.min(9));
            for (y, tall) in rows {
                self.veil(x, y, wide, tall, light, 0.15 + 0.5 * glow);
            }
        }
    }

    /// A small sun around `(x, y)`. Its rays change places as `beat` goes on.
    pub fn sun(&mut self, x: i32, y: i32, beat: u32) {
        const RAY: u32 = 0xffb52e;
        let turned = beat % 48 < 24;
        for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
            let from = if turned { 4 } else { 5 };
            for far in from..=5 {
                self.rect(x + dx * far, y + dy * far, 1, 1, RAY);
            }
        }
        for (dx, dy) in [(1, -1), (1, 1), (-1, 1), (-1, -1)] {
            let to = if turned { 3 } else { 4 };
            for far in 3..=to {
                self.rect(x + dx * far, y + dy * far, 1, 1, RAY);
            }
        }
        self.round([x - 2, y - 2, 5, 5], 1, ink(GOLD));
        self.rect(x - 1, y - 1, 2, 2, 0xfff3b0);
    }

    /// A small lock, 9 pixels wide and 11 tall.
    pub fn lock(&mut self, x: i32, y: i32, [light, mid, dark]: [u32; 3]) {
        const BLACK: u32 = 0x0d0a12;
        self.round([x + 1, y - 1, 7, 7], 2, ink(BLACK));
        self.round([x + 2, y, 5, 6], 1, ink(light));
        self.rect(x + 3, y + 1, 3, 5, BLACK);
        self.rect(x - 1, y + 4, 11, 8, BLACK);
        self.rect(x, y + 5, 9, 6, mid);
        self.rect(x, y + 5, 9, 1, light);
        self.rect(x, y + 10, 9, 1, dark);
        self.rect(x + 4, y + 7, 1, 2, BLACK);
    }

    /// A word on a small gold label with its left edge at `x`. Returns how
    /// wide it is.
    pub fn badge(&mut self, x: i32, y: i32, text: &str, shine: f32) -> i32 {
        let w = self.canvas().width(text) + 7;
        self.round([x, y - 3, w, 16], 2, ink(0x120e16));
        self.round([x + 1, y - 2, w - 2, 14], 1, ink(GOLD));
        self.veil(x + 1, y - 2, w - 2, 13, WHITE, shine);
        self.rect(x + 2, y + 11, w - 4, 1, 0xc98a1e);
        self.dark_text(x + 4, y, text);
        w
    }

    /// A sign for what has no end, 12 pixels wide and 5 tall.
    pub fn endless(&mut self, x: i32, y: i32, color: u32) {
        const LOOPS: [&str; 5] = [
            ".####..####.",
            "##..####..##",
            "##...##...##",
            "##..####..##",
            ".####..####.",
        ];
        for (drop, color) in [(1, 0x0e0b14), (0, color)] {
            for (down, row) in (y + drop..).zip(LOOPS) {
                for (across, _) in row.bytes().enumerate().filter(|&(_, dot)| dot == b'#') {
                    self.rect(x + across as i32, down, 1, 1, color);
                }
            }
        }
    }

    /// A small light.
    pub fn lamp(&mut self, x: i32, y: i32, [light, dark]: [u32; 2]) {
        let outline = self.outline();
        self.rect(x, y, 6, 6, outline);
        self.rect(x + 1, y + 1, 4, 4, dark);
        self.rect(x + 1, y + 1, 3, 3, light);
    }

    /// A switch that ends at `x`.
    pub fn switch(&mut self, x: i32, y: i32, on: bool) {
        let x = x - 28;
        let outline = self.outline();
        self.round([x, y, 28, 14], 3, ink(outline));
        let back = if on { 0x3f8f47 } else { 0x2a2533 };
        self.round([x + 1, y + 1, 26, 12], 2, ink(back));
        self.veil(x + 2, y + 1, 24, 1, 0, 0.35);
        let knob = if on { x + 15 } else { x + 2 };
        let (top, bottom) = if on {
            (0xf3e7cf, 0xa8977c)
        } else {
            (0x8d8496, 0x5f5a6c)
        };
        self.round([knob, y + 1, 11, 12], 2, ink(0x120e16));
        self.round([knob + 1, y + 2, 9, 10], 1, ink(top));
        self.rect(knob + 2, y + 10, 7, 1, bottom);
        let (text, color) = if on { ("On", CREAM) } else { ("Off", DIM) };
        self.text_to(x - 7, y + 2, text, color);
    }

    /// One of several values with an arrow on each side, ending at `x`.
    /// `near` lights up the left or right arrow.
    pub fn picker(&mut self, x: i32, y: i32, w: i32, text: &str, near: [bool; 2]) {
        let x = x - w;
        self.well(x + 17, y, w - 34, 15, HOLE);
        self.inset(x + 17, y, w - 34, 15);
        self.text_mid(x + w / 2, y + 2, text, CREAM);
        for (left, at, near) in [(true, x, near[0]), (false, x + w - 15, near[1])] {
            let [light, mid, _, bottom] = if near { ORANGE } else { BLUE };
            let outline = self.outline();
            self.round([at, y - 1, 15, 17], 2, ink(outline));
            self.round([at + 1, y, 13, 15], 2, ink(mid));
            self.rect(at + 2, y, 11, 1, light);
            self.rect(at + 2, y + 13, 11, 1, bottom);
            for i in 0..4 {
                let across = if left { 6 + i } else { 8 - i };
                self.rect(at + across, y + 7 - i, 1, 2 * i + 1, CREAM);
            }
        }
    }

    /// A slider with its number, ending at `x`.
    pub fn slider(&mut self, x: i32, y: i32, share: f32) {
        self.text_to(x, y + 2, &format!("{}%", percent(share)), CREAM);
        let x = slide_from(x);
        self.well(x, y + 4, SLIDE, 7, HOLE);
        let full = (SLIDE as f32 * share).round() as i32;
        self.rect(x, y + 4, full, 7, ACCENT);
        self.veil(x, y + 4, full, 2, WHITE, 0.4);
        self.veil(x, y + 10, full, 1, 0, 0.27);
        self.inset(x, y + 4, SLIDE, 7);
        let knob = x + full.clamp(5, SLIDE - 5) - 5;
        self.round([knob, y, 10, 15], 2, ink(0x120e16));
        self.round([knob + 1, y + 1, 8, 13], 1, ink(0xf3e7cf));
        self.rect(knob + 2, y + 12, 6, 1, 0xa8977c);
        self.rect(knob + 4, y + 4, 2, 6, 0xc9b999);
    }

    /// The time that is left or how far something is, as a share of `w`.
    pub fn countdown(&mut self, x: i32, y: i32, w: i32, share: f32) {
        self.well(x, y, w, 5, HOLE);
        self.rect(x, y, (w as f32 * share).round() as i32, 5, ACCENT);
    }

    /// The row the player is at.
    pub fn picked(&mut self, x: i32, y: i32, w: i32, h: i32) {
        // On a dark well, so much fainter than on the hold's ground.
        self.veil(x, y, w, h, WHITE, 0.09);
        self.rect(x, y, 2, h, GOLD);
    }

    /// A line around something that is picked, on its edge.
    pub fn ring(&mut self, [x, y, w, h]: [i32; 4], color: u32) {
        self.rect(x, y, w, 1, color);
        self.rect(x, y + h - 1, w, 1, color);
        self.rect(x, y, 1, h, color);
        self.rect(x + w - 1, y, 1, h, color);
    }

    /// A key around `x`, red if something else has it too.
    pub fn cap(&mut self, x: i32, y: i32, key: &str, picked: bool, clash: bool) {
        let x = x - (self.canvas().width(key) + 8) / 2;
        let color = match (clash, picked) {
            (true, _) => RED,
            (false, true) => GOLD,
            (false, false) => 0xf3e7cf,
        };
        self.key_in(x, y, key, color);
    }

    /// An empty key around `x` that waits for a press.
    pub fn waiting(&mut self, x: i32, y: i32, text: &str) {
        let w = self.canvas().width(text) + 10;
        let x = x - w / 2;
        self.round([x, y, w, 17], 2, ink(GOLD));
        self.round([x + 1, y + 1, w - 2, 15], 2, ink(0x2a2028));
        self.text(x + 5, y + 3, text, GOLD);
    }
}

/// Where the groove of a slider that ends at `x` begins.
pub fn slide_from(x: i32) -> i32 {
    x - NUMBER - SLIDE
}

/// A share in whole percent.
pub fn percent(share: f32) -> i32 {
    (share * 100.0).round() as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_word_is_left_alone_on_the_last_line() {
        let wide = |line: &str| line.len() as i32;
        for (text, width, want) in [
            ("one line", 20, vec!["one line"]),
            (
                "the hold takes 800 kg.",
                18,
                vec!["the hold takes", "800 kg."],
            ),
            ("lack 26 bricks", 8, vec!["lack 26", "bricks"]),
            ("extraordinary as is", 13, vec!["extraordinary", "as is"]),
            ("", 10, vec![""]),
        ] {
            assert_eq!(wrap_even(wide, text, width), want);
        }
    }
}
