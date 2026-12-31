//! The engine's `Curve` as Godot 4.8 samples it, in single precision, and the row of values
//! by level of a table, which keeps the precision it was written with.

const EPSILON: f32 = 0.000_01;

/// A point with its tangents already resolved: a linear tangent arrives as
/// the slope the engine computed for it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CurvePoint {
    pub offset: f32,
    pub value: f32,
    pub left_tangent: f32,
    pub right_tangent: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Curve {
    points: Vec<CurvePoint>,
    /// The values by level; a curve that has them has no points.
    levels: Vec<f64>,
}

impl Curve {
    /// Points in the order the engine holds them, which is by offset.
    pub fn new(points: Vec<CurvePoint>) -> Self {
        Self {
            points,
            levels: Vec::new(),
        }
    }

    /// Entry `n` is the value at level `n`: a straight line joins two levels, and a level
    /// before the first or past the last holds that entry.
    pub fn by_level(levels: Vec<f64>) -> Self {
        Self {
            points: Vec::new(),
            levels,
        }
    }

    fn sample_level(&self, level: f64) -> f64 {
        let last = self.levels.len().saturating_sub(1);
        let place = (level - 1.0).max(0.0).min(last as f64);
        let below = place as usize;
        let entry = |at: usize| self.levels.get(at).copied();
        match (entry(below), entry(below + 1)) {
            (Some(low), Some(high)) => low + (high - low) * (place - below as f64),
            (Some(low), None) => low,
            _ => 0.0,
        }
    }

    /// The segment that holds `offset`.
    fn segment(&self, offset: f32) -> usize {
        let starts = |index: usize| self.points.get(index).map(|point| point.offset);
        let (mut low, mut high) = (0, self.points.len().saturating_sub(1));
        while high - low > 1 {
            let middle = (low + high) / 2;
            let (Some(left), Some(right)) = (starts(middle), starts(middle + 1)) else {
                break;
            };
            if left < offset && right < offset {
                low = middle;
            } else if left > offset {
                high = middle;
            } else {
                return middle;
            }
        }
        if starts(high).is_some_and(|last| offset > last) {
            high
        } else {
            low
        }
    }

    pub fn sample(&self, offset: f64) -> f64 {
        if self.levels.is_empty() {
            f64::from(self.sample_single(offset as f32))
        } else {
            self.sample_level(offset)
        }
    }

    fn sample_single(&self, offset: f32) -> f32 {
        if let [only] = self.points.as_slice() {
            return only.value;
        }
        let index = self.segment(offset);
        let Some(start) = self.points.get(index) else {
            return 0.0;
        };
        let local = offset - start.offset;
        match self.points.get(index + 1) {
            Some(end) if index > 0 || local > 0.0 => between(start, end, local),
            _ => start.value,
        }
    }
}

/// A cubic Bézier whose control points sit at equal thirds.
fn between(start: &CurvePoint, end: &CurvePoint, local: f32) -> f32 {
    let width = end.offset - start.offset;
    if width.abs() < EPSILON {
        return end.value;
    }
    let weight = local / width;
    let third = width / 3.0;
    let out = start.value + third * start.right_tangent;
    let back = end.value - third * end.left_tangent;
    let rest = 1.0 - weight;
    let (rest_squared, weight_squared) = (rest * rest, weight * weight);
    let (rest_cubed, weight_cubed) = (rest_squared * rest, weight_squared * weight);
    start.value * rest_cubed
        + out * rest_squared * weight * 3.0
        + back * rest * weight_squared * 3.0
        + end.value * weight_cubed
}
