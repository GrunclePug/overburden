//! The boring rod of an auto drill, which goes straight down into a node.

use oxel_2d::glam::{DVec2, Vec2};
use oxel_2d::{Frame, srgb_rgb};

use crate::smoke::{PIXEL, dot};

/// How much of the way left the tip goes in a tick, and the least it goes, in
/// tiles.
const SHARE: f64 = 0.12;
const LEAST: f64 = 0.012;
/// Pixels from one turn of its thread to the next.
const THREAD: u64 = 4;

/// A rod, by how deep its tip is, in tiles from where it enters the ground.
pub struct Rod {
    pub deep: f64,
}

impl Rod {
    /// Whether any of it is out.
    pub fn out(&self) -> bool {
        self.deep > 0.3
    }

    /// Moves the tip a tick's worth towards this depth.
    pub fn reach(&mut self, to: f64) {
        let left = to - self.deep;
        let step = (left.abs() * SHARE).max(LEAST).min(left.abs());
        self.deep += step * left.signum();
    }

    /// Draws it from `mouth`, where it enters the ground, in the hole it has
    /// made. `turned` counts up while it turns.
    pub fn draw(&self, mouth: DVec2, turned: u64, frame: &mut Frame<'_>) {
        if !self.out() {
            return;
        }
        let deep = (self.deep / PIXEL).round();
        let mut part = |x: f64, top: f64, wide: f64, long: f64, color: [f32; 4]| {
            let mid = mouth + DVec2::new(x, top + long / 2.0) * PIXEL;
            dot(frame, mid, Vec2::new(wide as f32, long as f32), color);
        };
        let hole = srgb_rgb(0x0c, 0x0a, 0x12);
        part(0.0, -1.0, 8.0, deep + 1.0, hole);
        part(0.0, deep, 6.0, 3.0, hole);
        // The dark casing, its steel, and the light along its edge.
        part(0.0, -2.0, 4.0, deep + 2.0, srgb_rgb(0x1c, 0x1a, 0x28));
        part(0.0, -2.0, 2.0, deep + 2.0, srgb_rgb(0x6d, 0x78, 0x8c));
        part(-0.5, -2.0, 1.0, deep + 2.0, srgb_rgb(0xb9, 0xc4, 0xd0));
        // Its thread runs down as it turns.
        let first = (turned / 3 % THREAD) as f64 - 2.0;
        for i in 0..=(deep as u64 / THREAD) {
            let y = first + (i * THREAD) as f64;
            if y < deep {
                part(-0.5, y, 1.0, 1.0, srgb_rgb(0x2e, 0x33, 0x44));
                part(0.5, y + 1.0, 1.0, 1.0, srgb_rgb(0x2e, 0x33, 0x44));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rod_eases_to_its_goal_and_back_in() {
        let mut rod = Rod { deep: 0.0 };
        assert!(!rod.out());
        let mut last = rod.deep;
        for _ in 0..80 {
            rod.reach(1.2);
            assert!(rod.deep >= last && rod.deep < last + 0.2, "it doesn't jump");
            last = rod.deep;
        }
        assert_eq!(rod.deep, 1.2);
        assert!(rod.out());
        for _ in 0..80 {
            rod.reach(0.0);
        }
        assert_eq!(rod.deep, 0.0);
    }
}
