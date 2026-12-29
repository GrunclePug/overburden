//! Which parts of the world the robot has been near, for its map.

use anyhow::ensure;
use oxel_tiles::TilePos;

use crate::world::{HEIGHT, WIDTH};

/// How many tiles across and down one part of the map covers.
pub const CELL: i32 = 4;
/// How far the robot sees, in parts of the map.
const SIGHT: i32 = 3;

const ACROSS: i32 = WIDTH as i32 / CELL;
const DOWN: i32 = HEIGHT as i32 / CELL;

/// What the robot has seen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen(Vec<bool>);

impl Default for Seen {
    fn default() -> Self {
        Self(vec![false; (ACROSS * DOWN) as usize])
    }
}

fn index(x: i32, y: i32) -> Option<usize> {
    let inside = (0..ACROSS).contains(&x) && (0..DOWN).contains(&y);
    inside.then_some((y * ACROSS + x) as usize)
}

impl Seen {
    /// Looks around from `pos`.
    pub(crate) fn look(&mut self, pos: TilePos) {
        let (x, y) = (pos.x.div_euclid(CELL), pos.y.div_euclid(CELL));
        for dy in -SIGHT..=SIGHT {
            for dx in -SIGHT..=SIGHT {
                if dx * dx + dy * dy <= SIGHT * SIGHT + 1
                    && let Some(i) = index(x + dx, y + dy)
                {
                    self.0[i] = true;
                }
            }
        }
    }

    /// How much was seen around a tile, from 0 to 1. It fades at the edges.
    pub fn around(&self, pos: TilePos) -> f32 {
        // Between the middles of the four nearest parts.
        let place = |at: i32| {
            let at = f64::from(at) + 0.5 - f64::from(CELL) / 2.0;
            let part = at / f64::from(CELL);
            (part.floor() as i32, part.fract().rem_euclid(1.0) as f32)
        };
        let ((x, right), (y, below)) = (place(pos.x), place(pos.y));
        let at = |x, y| f32::from(u8::from(index(x, y).is_some_and(|i| self.0[i])));
        let row = |y| at(x, y) * (1.0 - right) + at(x + 1, y) * right;
        row(y) * (1.0 - below) + row(y + 1) * below
    }

    /// One character for each part, row by row.
    pub(crate) fn rows(&self) -> Vec<String> {
        let mark = |&seen: &bool| if seen { '#' } else { '.' };
        self.0
            .chunks(ACROSS as usize)
            .map(|row| row.iter().map(mark).collect())
            .collect()
    }

    pub(crate) fn from_rows(rows: &[String]) -> anyhow::Result<Self> {
        let seen: Vec<bool> = rows
            .iter()
            .flat_map(|row| row.bytes().map(|mark| mark == b'#'))
            .collect();
        ensure!(
            rows.len() == DOWN as usize && seen.len() == (ACROSS * DOWN) as usize,
            "the map isn't {ACROSS} by {DOWN}"
        );
        Ok(Self(seen))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_sees_around_the_robot_and_no_farther() {
        let mut seen = Seen::default();
        seen.look(TilePos::new(100, 200));
        // A look past the edge of the world is fine.
        seen.look(TilePos::new(0, 0));
        for (x, y, some) in [(100, 200, true), (108, 200, true), (125, 200, false)] {
            assert_eq!(seen.around(TilePos::new(x, y)) > 0.0, some, "{x} {y}");
        }
        assert_eq!(seen.around(TilePos::new(101, 201)), 1.0);
        assert_eq!(Seen::from_rows(&seen.rows()).unwrap(), seen);
        assert!(Seen::from_rows(&seen.rows()[1..]).is_err());
    }
}
