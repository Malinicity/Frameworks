//! A spatial query: where its points come from, what each one is tested for
//! and how many are kept. The compiler writes it as the Rust of the query
//! runtime; nothing here is run.

mod bound;
mod edit;
mod identity;

pub use edit::{CURVES, FROM, GENERATORS, MEASURES, PICKS, QueryField, SPACES, TestPart};

use super::{CellRef, ContentError};
use crate::graph::Float;

/// Points one query may make, the same the runtime holds.
pub const MAX_QUERY_POINTS: usize = 256;
pub const MAX_QUERY_TESTS: usize = 16;
const MAX_GROUP: usize = 64;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Query {
    /// Points on the ground of a 3D world, or on the plane of a 2D one.
    pub volume: bool,
    /// The group of the nodes the query is about: the target, and what points
    /// are made around.
    pub targets: Box<str>,
    /// The layers its rays and overlaps meet.
    pub mask: u32,
    pub generator: QueryGenerator,
    pub tests: Vec<QueryTest>,
    pub pick: QueryPick,
    /// The counter the identities of the tests are given from.
    pub issued: u32,
    /// The numbers read from table cells, in the order of their fields. What a
    /// bound field holds itself is not read.
    pub bound: Vec<(QueryField, CellRef)>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum QueryGenerator {
    Ring {
        radius: Float,
        count: u16,
    },
    Annulus {
        inner: Float,
        outer: Float,
        rings: u16,
        per_ring: u16,
    },
    Grid {
        spacing: Float,
        half: u16,
    },
    Cone {
        radius: Float,
        degrees: Float,
        rings: u16,
        per_ring: u16,
    },
    Around {
        radius: Float,
        per_target: u16,
    },
}

/// What a test reads of a point.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Measure {
    Distance,
    Height,
    /// The length of the way there, over the navigation of the world.
    Path,
    Visible,
    /// Room around it of this radius.
    Free,
    /// Move it to the nearest place to stand.
    Project,
}

impl Measure {
    /// Whether it gives a number that is kept in a range and can score.
    #[must_use]
    pub const fn is_measured(self) -> bool {
        matches!(self, Self::Distance | Self::Height | Self::Path)
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum QueryCurve {
    #[default]
    Linear,
    Inverse,
    Square,
    Constant,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct QueryTest {
    /// Its identity in the query; zero until it is given one.
    pub id: u32,
    pub what: Measure,
    /// Measured from the target instead of from who asks.
    pub from_target: bool,
    /// The range a measured value must stay in; the radius for room; the height
    /// of the point and of who looks for sight.
    pub low: Float,
    pub high: Float,
    /// How much the value counts in the score; nothing only filters.
    pub weight: Float,
    pub curve: QueryCurve,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum QueryPick {
    Best,
    Top(u16),
    /// One drawn among the best so many percent.
    Random(u8),
}

/// A constant of the model, which is finite.
fn real(value: f64) -> Float {
    if let Some(held) = Float::new(value) {
        return held;
    }
    Float::default()
}

impl QueryTest {
    #[must_use]
    pub fn new(what: Measure) -> Self {
        let (low, high) = match what {
            Measure::Free => (0.5, 1.0),
            // Unreal's trace test: the height of the point and of who looks.
            Measure::Visible => (1.0, 1.0),
            _ => (0.0, 10.0),
        };
        Self {
            id: 0,
            what,
            from_target: matches!(what, Measure::Distance | Measure::Visible),
            low: real(low),
            high: real(high),
            weight: real(if what.is_measured() { 1.0 } else { 0.0 }),
            curve: QueryCurve::default(),
        }
    }
}

impl Default for Query {
    fn default() -> Self {
        Self {
            volume: true,
            targets: "targets".into(),
            mask: 1,
            generator: QueryGenerator::Ring {
                radius: real(4.0),
                count: 8,
            },
            tests: vec![QueryTest::new(Measure::Distance)],
            pick: QueryPick::Best,
            issued: 0,
            bound: Vec::new(),
        }
    }
}

impl QueryGenerator {
    /// Its points; none when its numbers do not make sense.
    #[must_use]
    pub fn count(self) -> Option<usize> {
        let positive = |value: Float| value.get() > 0.0;
        let pair = |a: u16, b: u16| usize::from(a) * usize::from(b);
        match self {
            Self::Ring { radius, count } => positive(radius).then_some(usize::from(count)),
            Self::Annulus {
                inner,
                outer,
                rings,
                per_ring,
            } => {
                let range = inner.get() >= 0.0 && positive(outer) && outer.get() >= inner.get();
                range.then(|| pair(rings, per_ring))
            }
            Self::Grid { spacing, half } => {
                let side = usize::from(half) * 2 + 1;
                positive(spacing).then(|| side.saturating_mul(side))
            }
            Self::Cone {
                radius,
                degrees,
                rings,
                per_ring,
            } => {
                let open = (0.0..=180.0).contains(&degrees.get());
                (positive(radius) && open).then(|| pair(rings, per_ring))
            }
            // How many depends on who is there; the runtime refuses too many.
            Self::Around { radius, per_target } => {
                positive(radius).then_some(usize::from(per_target))
            }
        }
    }
}

impl Measure {
    /// What a test costs, by the kind of work the engine does for it: nothing but
    /// arithmetic, room, a ray or a way.
    #[must_use]
    pub const fn class(self) -> u8 {
        match self {
            Self::Distance | Self::Height | Self::Project => 0,
            Self::Free => 1,
            Self::Visible => 2,
            Self::Path => 3,
        }
    }
}

impl Query {
    /// The tests in the order they run, each with its class. A projection moves
    /// the point, so nothing crosses it; between two of them the cheap ones go
    /// first, and a filter before a score of the same cost.
    pub fn effective(&self) -> impl Iterator<Item = (&QueryTest, u8)> {
        let mut out: Vec<&QueryTest> = Vec::with_capacity(self.tests.len());
        for block in self
            .tests
            .split_inclusive(|test| test.what == Measure::Project)
        {
            let (last, rest) = match block.split_last() {
                Some((last, rest)) if last.what == Measure::Project => (Some(last), rest),
                _ => (None, block),
            };
            let mut rest: Vec<&QueryTest> = rest.iter().collect();
            rest.sort_by_key(|test| (test.what.class(), test.weight.get() > 0.0));
            out.extend(rest);
            out.extend(last);
        }
        out.into_iter()
            .map(|test: &QueryTest| (test, test.what.class()))
    }

    pub fn admit(&self) -> Result<(), ContentError> {
        let points = self.generator.count();
        let counted = points.is_some_and(|count| (1..=MAX_QUERY_POINTS).contains(&count));
        // The compiler checks again with the numbers of the cells in place.
        if !counted && !self.shape_is_bound() {
            return Err(ContentError::QueryPoints);
        }
        let named =
            |text: &str| text.chars().count() <= MAX_GROUP && !text.chars().any(char::is_control);
        if self.tests.len() > MAX_QUERY_TESTS || !named(&self.targets) {
            return Err(ContentError::QueryTest);
        }
        let around = matches!(self.generator, QueryGenerator::Around { .. });
        if around && self.targets.is_empty() {
            return Err(ContentError::QueryTest);
        }
        for (at, test) in self.tests.iter().enumerate() {
            let (low, high) = (test.low.get(), test.high.get());
            let waits = self.range_is_bound(at);
            let ranged = waits || !test.what.is_measured() || high > low;
            let room = match test.what {
                _ if waits => true,
                Measure::Free => low > 0.0,
                Measure::Visible => low >= 0.0 && high >= 0.0,
                _ => true,
            };
            let flat = test.what == Measure::Height && !self.volume;
            if !ranged || !room || flat || test.weight.get() < 0.0 {
                return Err(ContentError::QueryTest);
            }
        }
        if !self.admit_identities() {
            return Err(ContentError::QueryId);
        }
        match self.pick {
            _ if self.cell(QueryField::Amount).is_some() => Ok(()),
            QueryPick::Top(0) => Err(ContentError::QueryPick),
            QueryPick::Random(percent) if !(1..=100).contains(&percent) => {
                Err(ContentError::QueryPick)
            }
            _ => Ok(()),
        }
    }
}
