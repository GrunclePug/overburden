//! Grass: dirt under the open sky turns green, soonest beside other grass.

use oxel_core::Rng;
use oxel_tiles::{Cell, Grid, Kind, Shape, TilePos, TileSet};

use crate::world;

/// How many tiles of shaft daylight still grows grass under.
const DEEP: usize = 8;
/// One in this many tries takes beside other grass. Each column gets a try
/// about every five seconds.
const BESIDE: u32 = 4;
/// One in this many takes where no grass is near.
const ALONE: u32 = 24;

/// The two tiles it turns into each other.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Grass {
    pub(crate) grass: Kind,
    pub(crate) dirt: Kind,
}

impl Grass {
    pub(crate) fn new(tiles: &TileSet) -> anyhow::Result<Self> {
        Ok(Self {
            grass: world::kind(tiles, "grass")?,
            dirt: world::kind(tiles, "dirt")?,
        })
    }

    /// What breaking a tile leaves to pick up.
    pub(crate) fn piece(self, broken: Kind) -> Kind {
        if broken == self.grass {
            self.dirt
        } else {
            broken
        }
    }

    /// Tries to grow on one column, picked at random. Call it once a tick.
    pub(crate) fn grow(self, grid: &mut Grid, tiles: &TileSet, rng: &mut Rng) {
        let x = rng.range_i32(0, grid.width() - 1);
        let Some(pos) = sunlit(grid, tiles, x) else {
            return;
        };
        if grid.get(pos).is_none_or(|cell| cell.front != self.dirt) {
            return;
        }
        let near = (-1..=1).any(|dx| {
            (-1..=1).any(|dy| {
                grid.get(pos.offset(dx, dy))
                    .is_some_and(|cell| cell.front == self.grass)
            })
        });
        if rng.below(if near { BESIDE } else { ALONE }) == 0 {
            grid.set_front(pos, self.grass);
        }
    }
}

/// The topmost ground in column `x`, unless a shaft is too deep for daylight.
fn sunlit(grid: &Grid, tiles: &TileSet, x: i32) -> Option<TilePos> {
    let column = || (0..grid.height()).map(|y| TilePos { x, y });
    let ground = column().find(|&pos| grid.solid(tiles, pos))?;
    // The ground's own wall is still there where it was dug away.
    let shaft = column().take_while(|&pos| pos != ground).filter(|&pos| {
        let wall = |cell: Cell| tiles.get(cell.back).shape != Shape::Open;
        grid.get(pos).is_some_and(wall)
    });
    (shaft.count() <= DEEP).then_some(ground)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Seven columns with the sky down to row 10, all dirt with a wall behind.
    fn field() -> (Grid, TileSet, Grass) {
        let tiles = world::tiles().unwrap();
        let grass = Grass::new(&tiles).unwrap();
        let grid = Grid::generate(7, 40, |p| {
            let kind = if p.y < 10 { Kind::AIR } else { grass.dirt };
            Cell {
                front: kind,
                back: kind,
            }
        });
        (grid, tiles, grass)
    }

    fn at(grid: &Grid, x: i32, y: i32) -> Kind {
        grid.get(TilePos { x, y }).unwrap().front
    }

    #[test]
    fn only_dirt_in_daylight_turns_green() {
        let (mut grid, tiles, grass) = field();
        let stone = tiles.find("stone").unwrap();
        let mut dig = |x, rows: std::ops::Range<i32>| {
            for y in rows {
                grid.set_front(TilePos { x, y }, Kind::AIR);
            }
        };
        dig(1, 10..18);
        dig(3, 10..19);
        dig(5, 12..14);
        grid.set_front(TilePos { x: 6, y: 10 }, stone);
        let mut rng = Rng::new(3);
        for _ in 0..20_000 {
            grass.grow(&mut grid, &tiles, &mut rng);
        }
        assert_eq!(at(&grid, 0, 10), grass.grass, "open ground");
        assert_eq!(at(&grid, 1, 18), grass.grass, "a shaft of 8");
        assert_eq!(at(&grid, 3, 19), grass.dirt, "a shaft of 9");
        assert_eq!(at(&grid, 5, 10), grass.grass, "over a cave");
        assert_eq!(at(&grid, 5, 14), grass.dirt, "the floor of a cave");
        assert_eq!(at(&grid, 6, 10), stone);
        assert_eq!(at(&grid, 0, 11), grass.dirt, "below the top");
    }

    #[test]
    fn grass_beside_it_makes_it_quicker() {
        let ticks = |beside: bool, seed| {
            let (mut grid, tiles, grass) = field();
            let stone = tiles.find("stone").unwrap();
            for x in 0..7 {
                let kind = if beside { grass.grass } else { stone };
                grid.set_front(TilePos { x, y: 10 }, kind);
            }
            grid.set_front(TilePos { x: 3, y: 10 }, grass.dirt);
            let mut rng = Rng::new(seed);
            (0..)
                .take_while(|_| {
                    grass.grow(&mut grid, &tiles, &mut rng);
                    at(&grid, 3, 10) == grass.dirt
                })
                .count()
        };
        let sum = |beside| (0..40).map(|seed| ticks(beside, seed)).sum::<usize>();
        assert!(sum(true) * 3 < sum(false), "{} {}", sum(true), sum(false));
    }
}
