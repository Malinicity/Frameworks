//! Where the candidates come from.

use super::{MAX_POINTS, Space};
use std::f64::consts::TAU;

/// The one way a query makes its points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Generator {
    /// Evenly around the asker, the first where it faces.
    Ring { radius: f64, count: u16 },
    /// Rings from `inner` to `outer`.
    Annulus {
        inner: f64,
        outer: f64,
        rings: u16,
        per_ring: u16,
    },
    /// A square of `half` steps of `spacing` each way.
    Grid { spacing: f64, half: u16 },
    /// Arcs within `half_angle` radians of where the asker faces.
    Cone {
        radius: f64,
        half_angle: f64,
        rings: u16,
        per_ring: u16,
    },
    /// Around each entity the query is about.
    Around { radius: f64, per_target: u16 },
}

fn positive(value: f64) -> bool {
    value.is_finite() && value > 0.0
}

/// A direction on the ground; what is as good as nothing is nothing, so that
/// points that mirror each other score exactly alike.
fn facing(angle: f64) -> (f64, f64) {
    let clean = |value: f64| if value.abs() < 1e-12 { 0.0 } else { value };
    (clean(angle.cos()), clean(angle.sin()))
}

fn placed(space: Space, center: [f64; 3], side: f64, ahead: f64) -> [f64; 3] {
    let [x, y, z] = center;
    match space {
        Space::Plane => [x + side, y + ahead, z],
        Space::Volume => [x + side, y, z + ahead],
    }
}

fn polar(space: Space, center: [f64; 3], radius: f64, angle: f64) -> [f64; 3] {
    let (side, ahead) = facing(angle);
    placed(space, center, side * radius, ahead * radius)
}

/// The ring and the place in it of point `index`.
fn split(index: u16, per_ring: u16) -> (u16, u16) {
    match (index.checked_div(per_ring), index.checked_rem(per_ring)) {
        (Some(ring), Some(at)) => (ring, at),
        _ => (0, 0),
    }
}

impl Generator {
    /// Its points, given so many entities; none when it is not one that can run.
    pub(super) fn count(self, targets: usize) -> Option<usize> {
        let count = match self {
            Self::Ring { radius, count } => positive(radius).then_some(usize::from(count))?,
            Self::Annulus {
                inner,
                outer,
                rings,
                per_ring,
            } => {
                let range = inner.is_finite() && inner >= 0.0 && positive(outer) && outer >= inner;
                range.then(|| usize::from(rings) * usize::from(per_ring))?
            }
            Self::Grid { spacing, half } => {
                let side = usize::from(half) * 2 + 1;
                positive(spacing).then(|| side.saturating_mul(side))?
            }
            Self::Cone {
                radius,
                half_angle,
                rings,
                per_ring,
            } => {
                let open = half_angle.is_finite() && (0.0..=TAU / 2.0).contains(&half_angle);
                (positive(radius) && open).then(|| usize::from(rings) * usize::from(per_ring))?
            }
            Self::Around { radius, per_target } => {
                let each = positive(radius).then_some(usize::from(per_target))?;
                each.saturating_mul(targets)
            }
        };
        let fixed = !matches!(self, Self::Around { .. });
        (!fixed || (1..=MAX_POINTS).contains(&count)).then_some(count)
    }

    /// Point `index` for an asker at `origin` facing `yaw`.
    pub(super) fn point(
        self,
        index: u16,
        space: Space,
        origin: [f64; 3],
        yaw: f64,
        targets: &[[f64; 3]],
    ) -> Option<[f64; 3]> {
        let turn = |at: u16, of: u16| TAU * f64::from(at) / f64::from(of.max(1));
        Some(match self {
            Self::Ring { radius, count } => polar(space, origin, radius, yaw + turn(index, count)),
            Self::Annulus {
                inner,
                outer,
                rings,
                per_ring,
            } => {
                let (ring, at) = split(index, per_ring);
                let step = f64::from(ring) / f64::from(rings.saturating_sub(1).max(1));
                let radius = inner + (outer - inner) * step;
                polar(space, origin, radius, yaw + turn(at, per_ring))
            }
            Self::Grid { spacing, half } => {
                let (row, column) = split(index, half.saturating_mul(2).saturating_add(1));
                let offset = |at: u16| (f64::from(at) - f64::from(half)) * spacing;
                placed(space, origin, offset(column), offset(row))
            }
            Self::Cone {
                radius,
                half_angle,
                rings,
                per_ring,
            } => {
                let (ring, at) = split(index, per_ring);
                let along = f64::from(at) / f64::from(per_ring.saturating_sub(1).max(1));
                let aside = if per_ring > 1 {
                    half_angle * (2.0 * along - 1.0)
                } else {
                    0.0
                };
                let reach = radius * f64::from(ring + 1) / f64::from(rings.max(1));
                polar(space, origin, reach, yaw + aside)
            }
            Self::Around { radius, per_target } => {
                let (target, at) = split(index, per_target);
                let center = *targets.get(usize::from(target))?;
                polar(space, center, radius, turn(at, per_target))
            }
        })
    }
}
