//! Cell occupancy: one word per row, so a grid is at most 64 cells wide.

/// Where an item sits in a grid.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Placement {
    pub x: u8,
    pub y: u8,
    /// Width and height swapped.
    pub turned: bool,
}

/// The shape of a grid inventory.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Grid {
    /// Cells across, at most 64.
    pub width: u8,
    pub height: u8,
    /// Whether items may be turned a quarter.
    pub may_turn: bool,
}

impl Grid {
    /// Whether the shape can be kept in one word per row.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        (1..=64).contains(&self.width) && self.height > 0
    }
}

/// The cells a stack takes: its corner and its size, not turned.
pub(crate) type Taken = (Placement, (u8, u8));

/// Whether a stack that takes `taken` covers the cell `x`, `y`.
pub(crate) fn covers((at, size): Taken, x: u8, y: u8) -> bool {
    let (width, height) = footprint(size, at.turned);
    x.checked_sub(at.x).is_some_and(|across| across < width)
        && y.checked_sub(at.y).is_some_and(|down| down < height)
}

/// The occupied cells of a grid.
#[derive(Debug, Default, Eq, PartialEq)]
pub(crate) struct Cells {
    rows: Vec<u64>,
}

impl Clone for Cells {
    fn clone(&self) -> Self {
        Self {
            rows: self.rows.clone(),
        }
    }

    /// Into the rows already held, without allocating.
    fn clone_from(&mut self, source: &Self) {
        self.rows.clone_from(&source.rows);
    }
}

fn mask(x: u8, width: u8) -> u64 {
    (u64::MAX >> (64 - u32::from(width))) << u32::from(x)
}

/// The cells a stack that takes `taken` has in the row `row`.
fn bits((at, size): Taken, row: u8) -> u64 {
    let (width, height) = footprint(size, at.turned);
    let inside = row.checked_sub(at.y).is_some_and(|down| down < height);
    if inside { mask(at.x, width) } else { 0 }
}

/// The size an item of `size` takes when it is `turned`.
pub(crate) fn footprint(size: (u8, u8), turned: bool) -> (u8, u8) {
    if turned { (size.1, size.0) } else { size }
}

impl Cells {
    pub(crate) fn new(grid: Option<Grid>) -> Self {
        Self {
            rows: vec![0; grid.map_or(0, |grid| usize::from(grid.height))],
        }
    }

    pub(crate) fn clear(&mut self) {
        self.rows.fill(0);
    }

    /// The number of occupied cells.
    pub(crate) fn occupied(&self) -> u32 {
        self.rows.iter().map(|row| row.count_ones()).sum()
    }

    /// Whether a stack of `size` can stand at `at`: inside the grid, turned only where the
    /// grid lets it, on free cells. The cells of `moving`, the stack that would leave them,
    /// count as free. This is the one rule of placement.
    pub(crate) fn is_free(
        &self,
        grid: Grid,
        at: Placement,
        size: (u8, u8),
        moving: Option<Taken>,
    ) -> bool {
        let (width, height) = footprint(size, at.turned);
        if at.turned && !grid.may_turn
            || width == 0
            || u16::from(at.x) + u16::from(width) > u16::from(grid.width)
            || u16::from(at.y) + u16::from(height) > u16::from(grid.height)
        {
            return false;
        }
        let wanted = mask(at.x, width);
        (at.y..at.y + height).all(|row| {
            let own = moving.map_or(0, |taken| bits(taken, row));
            self.rows
                .get(usize::from(row))
                .is_some_and(|held| held & !own & wanted == 0)
        })
    }

    pub(crate) fn mark(&mut self, at: Placement, size: (u8, u8), on: bool) {
        let (width, height) = footprint(size, at.turned);
        let bits = mask(at.x, width);
        for row in at.y..at.y.saturating_add(height) {
            if let Some(held) = self.rows.get_mut(usize::from(row)) {
                if on {
                    *held |= bits;
                } else {
                    *held &= !bits;
                }
            }
        }
    }

    /// The first free place, scanning rows then columns, turned last.
    pub(crate) fn find(&self, grid: Grid, size: (u8, u8)) -> Option<Placement> {
        let turns: &[bool] = if grid.may_turn && size.0 != size.1 {
            &[false, true]
        } else {
            &[false]
        };
        turns.iter().find_map(|turned| {
            (0..grid.height).find_map(|y| {
                (0..grid.width).find_map(|x| {
                    let at = Placement {
                        x,
                        y,
                        turned: *turned,
                    };
                    self.is_free(grid, at, size, None).then_some(at)
                })
            })
        })
    }
}
