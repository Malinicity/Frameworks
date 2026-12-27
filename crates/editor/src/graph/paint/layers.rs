//! Painter-order planning for node projections.
//!
//! iced_wgpu draws one layer as quads, then meshes, then text. A node that
//! covers the text of a node below it therefore needs a higher layer. Levels
//! are assigned in world space, so a plan stays valid for any camera and is
//! rebuilt only when the projection or its outlines change. There is no level
//! cap: the number of levels is the longest chain of partially covered text.
//! Text that a body covers completely is not drawn and adds no level: a body
//! lets too little through for it to be read.
//!
//! Cost is `O(n log n)` for indexing plus at most `OCCLUDER_BUDGET` and
//! `SCAN_BUDGET` comparisons per node and cell. Exhausting a budget only
//! yields a more conservative plan, never a wrong order.
use visual::graph::{GraphError, NodeId};

const CELL: f32 = 256.0;
const OCCLUDER_BUDGET: usize = 96;
const SCAN_BUDGET: usize = 128;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Extent {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl Extent {
    pub fn intersects(self, other: Self) -> bool {
        self.left < other.right
            && other.left < self.right
            && self.top < other.bottom
            && other.top < self.bottom
    }

    fn contains(self, other: Self) -> bool {
        self.left <= other.left
            && self.top <= other.top
            && self.right >= other.right
            && self.bottom >= other.bottom
    }

    fn cells(self) -> impl Iterator<Item = u64> {
        let (top, bottom) = (cell(self.top), cell(self.bottom));
        (cell(self.left)..=cell(self.right))
            .flat_map(move |x| (top..=bottom).map(move |y| key(x, y)))
    }
}

fn cell(value: f32) -> i32 {
    (value / CELL).floor() as i32
}

fn key(x: i32, y: i32) -> u64 {
    (u64::from(x as u32) << 32) | u64::from(y as u32)
}

/// A rounded body solid enough to hide what was painted below it.
#[derive(Clone, Copy, Debug)]
pub struct Cover {
    pub body: Extent,
    pub radius: f32,
}

impl Cover {
    fn hides(self, target: Extent) -> bool {
        if !self.body.contains(target) {
            return false;
        }
        let (body, radius) = (self.body, self.radius);
        let left = target.left < body.left + radius;
        let right = target.right > body.right - radius;
        let top = target.top < body.top + radius;
        let bottom = target.bottom > body.bottom - radius;
        !((left || right) && (top || bottom))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Surface {
    pub paint: Extent,
    pub text: Extent,
    pub cover: Option<Cover>,
    pub outlined: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Text {
    Shown,
    Covered,
}

#[derive(Clone, Copy, Debug)]
pub struct Placed {
    pub id: NodeId,
    pub paint: Extent,
    pub text: Text,
    pub level: u32,
    order: u32,
}

#[derive(Clone, Copy, Debug)]
struct Cell {
    key: u64,
    start: usize,
    /// Highest level of any earlier surface touching the cell.
    floor: u32,
    /// Lowest level that is above every earlier blocking surface in the cell.
    clear: u32,
}

#[derive(Default)]
pub struct Planner {
    surfaces: Vec<Surface>,
    entries: Vec<(u64, usize)>,
    cells: Vec<Cell>,
    placed: Vec<Placed>,
}

impl Planner {
    /// Rebuild from nodes in bottom-to-top painter order. `count` bounds the
    /// iterator and is reserved before any entry is read.
    pub fn rebuild(
        &mut self,
        count: usize,
        nodes: impl Iterator<Item = (NodeId, Surface)>,
    ) -> Result<(), GraphError> {
        self.surfaces.clear();
        self.entries.clear();
        self.cells.clear();
        self.placed.clear();
        reserve(&mut self.surfaces, count)?;
        reserve(&mut self.placed, count)?;
        for (id, surface) in nodes {
            let index = self.surfaces.len();
            let order = u32::try_from(index).map_err(|_| GraphError::Capacity)?;
            reserve(&mut self.surfaces, 1)?;
            reserve(&mut self.placed, 1)?;
            self.surfaces.push(surface);
            self.placed.push(Placed {
                id,
                paint: surface.paint,
                text: Text::Shown,
                level: 0,
                order,
            });
            for key in surface.paint.cells() {
                reserve(&mut self.entries, 1)?;
                self.entries.push((key, index));
            }
        }
        self.index()?;
        self.occlude();
        self.level();
        self.placed
            .sort_unstable_by_key(|placed| (placed.level, placed.order));
        Ok(())
    }

    /// Surfaces grouped by ascending level, in painter order within a level.
    pub fn placed(&self) -> &[Placed] {
        &self.placed
    }

    #[cfg(test)]
    pub fn capacities(&self) -> [usize; 4] {
        [
            self.surfaces.capacity(),
            self.entries.capacity(),
            self.cells.capacity(),
            self.placed.capacity(),
        ]
    }

    fn index(&mut self) -> Result<(), GraphError> {
        self.entries.sort_unstable();
        // One cell per entry is the upper bound.
        reserve(&mut self.cells, self.entries.len())?;
        for (start, (key, _)) in self.entries.iter().enumerate() {
            if self.cells.last().is_none_or(|cell| cell.key != *key) {
                self.cells.push(Cell {
                    key: *key,
                    start,
                    floor: 0,
                    clear: 0,
                });
            }
        }
        Ok(())
    }

    fn occlude(&mut self) {
        for (index, (placed, surface)) in self.placed.iter_mut().zip(&self.surfaces).enumerate() {
            // A body containing the text contains its corner, hence its cell.
            let anchor = key(cell(surface.text.left), cell(surface.text.top));
            let Some(members) = members(&self.cells, &self.entries, anchor) else {
                continue;
            };
            let above = members.partition_point(|(_, other)| *other <= index);
            let hidden = members
                .iter()
                .skip(above)
                .take(OCCLUDER_BUDGET)
                .filter_map(|(_, other)| self.surfaces.get(*other)?.cover)
                .any(|cover| cover.hides(surface.text));
            if hidden {
                placed.text = Text::Covered;
            }
        }
    }

    fn level(&mut self) {
        for index in 0..self.surfaces.len() {
            let Some(surface) = self.surfaces.get(index).copied() else {
                return;
            };
            let mut level = 0;
            for key in surface.paint.cells() {
                let Some(cell) = find(&self.cells, key) else {
                    continue;
                };
                level = level.max(cell.floor);
                if cell.clear > level {
                    level = level.max(self.above_blockers(index, key, surface.paint, level));
                }
            }
            let Some(placed) = self.placed.get_mut(index) else {
                return;
            };
            placed.level = level;
            let blocks = blocker(&surface, placed.text).is_some();
            for key in surface.paint.cells() {
                if let Ok(slot) = self.cells.binary_search_by_key(&key, |cell| cell.key)
                    && let Some(cell) = self.cells.get_mut(slot)
                {
                    cell.floor = cell.floor.max(level);
                    if blocks {
                        cell.clear = cell.clear.max(level.saturating_add(1));
                    }
                }
            }
        }
    }

    fn above_blockers(&self, index: usize, key: u64, paint: Extent, mut level: u32) -> u32 {
        let Some(members) = members(&self.cells, &self.entries, key) else {
            return level;
        };
        let Some(clear) = find(&self.cells, key).map(|cell| cell.clear) else {
            return level;
        };
        let below = members.partition_point(|(_, other)| *other < index);
        for (scanned, (_, other)) in members.iter().take(below).rev().enumerate() {
            if level >= clear {
                break;
            }
            if scanned == SCAN_BUDGET {
                return clear;
            }
            let (Some(surface), Some(placed)) =
                (self.surfaces.get(*other), self.placed.get(*other))
            else {
                continue;
            };
            if blocker(surface, placed.text).is_some_and(|area| area.intersects(paint)) {
                level = level.max(placed.level.saturating_add(1));
            }
        }
        level
    }
}

/// The region that later surfaces must not share a level with: visible text,
/// or the whole projection when a selection outline is drawn over it.
fn blocker(surface: &Surface, text: Text) -> Option<Extent> {
    if surface.outlined {
        Some(surface.paint)
    } else {
        (text == Text::Shown).then_some(surface.text)
    }
}

fn find(cells: &[Cell], key: u64) -> Option<Cell> {
    let slot = cells.binary_search_by_key(&key, |cell| cell.key).ok()?;
    cells.get(slot).copied()
}

fn members<'a>(
    cells: &[Cell],
    entries: &'a [(u64, usize)],
    key: u64,
) -> Option<&'a [(u64, usize)]> {
    let slot = cells.binary_search_by_key(&key, |cell| cell.key).ok()?;
    let start = cells.get(slot)?.start;
    match cells.get(slot + 1) {
        Some(next) => entries.get(start..next.start),
        None => entries.get(start..),
    }
}

fn reserve<T>(items: &mut Vec<T>, additional: usize) -> Result<(), GraphError> {
    items
        .try_reserve(additional)
        .map_err(|_| GraphError::Capacity)
}

#[cfg(test)]
#[path = "layers/tests.rs"]
mod tests;
