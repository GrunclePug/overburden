//! The pieces that menus are made of, on the panels everything else is on.

use oxel_2d::SpriteId;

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
const BLUE: Shades = [0x7c86a0, 0x545d75, 0x454d63, 0x272c3b];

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
        self.slab([x, y, w, 23], if main { ORANGE } else { BLUE });
        let wide = self.canvas().width(text) + self.canvas().width(key) + 13;
        let at = self.key(x + (w - wide) / 2, y + 4, key, false);
        self.text(at + 1, y + 6, text, CREAM);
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

    /// The time that is left, as a share of `w`.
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
