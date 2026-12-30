//! The boring rod of an auto drill: it leaves the ground below the machine
//! straight down and bends towards the tile it digs at.

use oxel_2d::glam::{DVec2, IVec2};
use oxel_2d::{Frame, srgb_rgb};

use crate::smoke::PIXEL;

/// How much of the way left the tip goes in a tick, and the least it goes, in
/// tiles.
const SHARE: f64 = 0.16;
const LEAST: f64 = 0.05;
/// Pixels of the rod from one joint to the next, and between the marks that
/// show it turn.
const JOINT: usize = 15;
const MARK: usize = 5;

/// A piece of the picture of a rod: its corner and size in pixels, and which
/// of the colours it has.
type Piece = (IVec2, IVec2, usize);

/// A rod, in tiles from where it enters the ground.
pub struct Rod {
    pub tip: DVec2,
    /// The way that the tip points.
    pub way: DVec2,
    /// Every pixel it runs through, from the machine to the tip.
    path: Vec<IVec2>,
    pieces: Vec<Piece>,
}

/// What `rgb` is in numbers, as the paint of a rod.
const PAINT: [[u8; 3]; 6] = [
    [0x1c, 0x1a, 0x28],
    [0x5a, 0x63, 0x76],
    [0xa8, 0xb3, 0xc2],
    [0xa1, 0x4a, 0x1c],
    [0xf7, 0xa6, 0x4c],
    [0x2e, 0x33, 0x44],
];

impl Rod {
    pub fn new(tip: DVec2) -> Self {
        let mut rod = Self {
            tip,
            way: DVec2::Y,
            path: Vec::new(),
            pieces: Vec::new(),
        };
        rod.lay();
        rod
    }

    /// Whether any of it is out.
    pub fn out(&self) -> bool {
        self.path.len() > 3
    }

    /// Moves the tip a tick's worth towards `to`. Without that the rod is
    /// pulled back in.
    pub fn reach(&mut self, to: Option<DVec2>) {
        let left = to.unwrap_or(DVec2::ZERO) - self.tip;
        let long = left.length();
        if long == 0.0 {
            return;
        }
        let step = (long * SHARE).max(LEAST).min(long);
        self.tip += left * (step / long);
        self.lay();
    }

    /// Finds the pixels it runs through, and puts its picture together.
    fn lay(&mut self) {
        // To something right above, it goes around the machine.
        let over = (-self.tip.y / 4.0).clamp(0.0, 1.0);
        let around = 7.5 * over * (1.0 - self.tip.x.abs() / 6.0).max(0.0);
        let bend = DVec2::new(around, (self.tip.length() * 0.42).clamp(0.4, 4.0));
        let at = |t: f64| bend * (2.0 * t * (1.0 - t)) + self.tip * (t * t);
        self.way = (self.tip - bend).normalize_or(DVec2::Y);
        self.path.clear();
        let long = bend.length() + (self.tip - bend).length();
        let steps = ((long / PIXEL * 1.6) as u32).max(1);
        for i in 0..=steps {
            let pixel = (at(f64::from(i) / f64::from(steps)) / PIXEL)
                .floor()
                .as_ivec2();
            if self.path.last() != Some(&pixel) {
                self.path.push(pixel);
            }
        }
        self.pieces.clear();
        // The dark casing, its steel, and the light along its edge.
        for (grow, wide, paint) in [(-1, 4, 0), (0, 2, 1), (0, 1, 2)] {
            for (from, to) in runs(&self.path) {
                let (min, max) = (from.min(to), from.max(to));
                let size = max - min + IVec2::splat(wide);
                self.pieces.push((min + IVec2::splat(grow), size, paint));
            }
        }
        for &pixel in self.path.iter().skip(JOINT).step_by(JOINT) {
            for (grow, wide, paint) in [(-2, 6, 0), (-1, 4, 3), (-1, 2, 4)] {
                self.pieces
                    .push((pixel + IVec2::splat(grow), IVec2::splat(wide), paint));
            }
        }
    }

    /// Draws it from `mouth`, where it enters the ground. `turned` counts up
    /// while it turns.
    pub fn draw(&self, mouth: DVec2, turned: u64, frame: &mut Frame<'_>) {
        if !self.out() {
            return;
        }
        // It is seen in the dark, a little.
        let lit = 0.75;
        let paint = PAINT.map(|[r, g, b]| srgb_rgb(r, g, b));
        for &(min, size, color) in &self.pieces {
            let min = mouth + min.as_dvec2() * PIXEL;
            frame.rect(min, size.as_dvec2() * PIXEL, paint[color], lit);
        }
        let first = (turned / 2 % MARK as u64) as usize;
        for (i, pixel) in self.path.iter().enumerate().skip(first).step_by(MARK) {
            // Not over a joint.
            if (i + 2) % JOINT > 4 || i < JOINT - 2 {
                let min = mouth + pixel.as_dvec2() * PIXEL;
                frame.rect(min, DVec2::splat(PIXEL * 2.0), paint[5], lit);
            }
        }
    }
}

/// The straight runs of a line of pixels, by their ends.
fn runs(path: &[IVec2]) -> Vec<(IVec2, IVec2)> {
    let mut runs: Vec<(IVec2, IVec2)> = Vec::new();
    for &pixel in path {
        match runs.last_mut() {
            Some((from, to))
                if (from.x == pixel.x && to.x == pixel.x)
                    || (from.y == pixel.y && to.y == pixel.y) =>
            {
                *to = pixel;
            }
            _ => runs.push((pixel, pixel)),
        }
    }
    runs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rod_eases_to_its_goal_and_back_in() {
        let mut rod = Rod::new(DVec2::ZERO);
        assert!(!rod.out());
        let goal = DVec2::new(-7.0, 5.5);
        let mut last = rod.tip;
        for _ in 0..80 {
            rod.reach(Some(goal));
            assert!(rod.tip.distance(last) < 2.0, "it doesn't jump");
            last = rod.tip;
        }
        assert_eq!(rod.tip, goal);
        assert!(rod.out());
        for _ in 0..80 {
            rod.reach(None);
        }
        assert!(!rod.out());
    }

    #[test]
    fn a_rod_is_drawn_without_gaps() {
        for goal in [(0.0, 9.0), (-9.0, -3.0), (6.0, 6.0), (15.5, 1.0)] {
            let rod = Rod::new(DVec2::from(goal));
            for pair in rod.path.windows(2) {
                let step = (pair[1] - pair[0]).abs();
                assert!(step.max_element() <= 1, "{goal:?}: {pair:?}");
            }
        }
    }
}
