//! The gestures on a query: each one leaves it able to run, or changes nothing.

use super::{Measure, Query, QueryCurve, QueryGenerator, QueryPick, QueryTest, real};
use crate::graph::Float;
use crate::semantic::content::ContentError;

pub const SPACES: [&str; 2] = ["plane", "volume"];
pub const GENERATORS: [&str; 5] = ["ring", "annulus", "grid", "cone", "around"];
pub const MEASURES: [&str; 6] = ["distance", "height", "path", "visible", "free", "project"];
pub const CURVES: [&str; 4] = ["linear", "inverse", "square", "constant"];
pub const PICKS: [&str; 3] = ["best", "top", "random"];
/// Where a test measures from.
pub const FROM: [&str; 2] = ["asker", "target"];

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum TestPart {
    From,
    Low,
    High,
    Weight,
    Curve,
}

/// One thing of a query that can be set from text or from a word.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum QueryField {
    Space,
    Targets,
    Mask,
    Generator,
    /// The number at this place of the generator.
    Number(usize),
    Test(usize, TestPart),
    Pick,
    /// How many the pick keeps, or its percent.
    Amount,
}

/// A number of a generator, as it is written.
#[derive(Clone, Copy)]
enum Slot {
    Real(Float),
    Whole(u16),
}

fn held(word: &str, among: &[&str]) -> Result<usize, ContentError> {
    let found = among.iter().position(|held| *held == word);
    found.ok_or(ContentError::QueryTest)
}

fn number(text: &str) -> Result<Float, ContentError> {
    let parsed = text.trim().parse::<f64>().ok();
    parsed.and_then(Float::new).ok_or(ContentError::QueryTest)
}

fn whole<T: std::str::FromStr>(text: &str) -> Result<T, ContentError> {
    text.trim().parse().map_err(|_| ContentError::QueryTest)
}

const MEASURED: [Measure; 6] = [
    Measure::Distance,
    Measure::Height,
    Measure::Path,
    Measure::Visible,
    Measure::Free,
    Measure::Project,
];

const SHAPES: [QueryCurve; 4] = [
    QueryCurve::Linear,
    QueryCurve::Inverse,
    QueryCurve::Square,
    QueryCurve::Constant,
];

impl QueryGenerator {
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Ring { .. } => "ring",
            Self::Annulus { .. } => "annulus",
            Self::Grid { .. } => "grid",
            Self::Cone { .. } => "cone",
            Self::Around { .. } => "around",
        }
    }

    /// The generator of this word with numbers that make sense.
    pub fn of(word: &str) -> Result<Self, ContentError> {
        Ok(match GENERATORS.get(held(word, &GENERATORS)?) {
            Some(&"annulus") => Self::Annulus {
                inner: real(2.0),
                outer: real(6.0),
                rings: 3,
                per_ring: 8,
            },
            Some(&"grid") => Self::Grid {
                spacing: real(1.0),
                half: 3,
            },
            Some(&"cone") => Self::Cone {
                radius: real(6.0),
                degrees: real(45.0),
                rings: 3,
                per_ring: 5,
            },
            Some(&"around") => Self::Around {
                radius: real(1.5),
                per_target: 8,
            },
            _ => Self::Ring {
                radius: real(4.0),
                count: 8,
            },
        })
    }

    fn slots(self) -> [Option<(&'static str, Slot)>; 4] {
        use Slot::{Real, Whole};
        match self {
            Self::Ring { radius, count } => [
                Some(("Radius", Real(radius))),
                Some(("Points", Whole(count))),
                None,
                None,
            ],
            Self::Annulus {
                inner,
                outer,
                rings,
                per_ring,
            } => [
                Some(("Inner radius", Real(inner))),
                Some(("Outer radius", Real(outer))),
                Some(("Rings", Whole(rings))),
                Some(("Points a ring", Whole(per_ring))),
            ],
            Self::Grid { spacing, half } => [
                Some(("Spacing", Real(spacing))),
                Some(("Steps each way", Whole(half))),
                None,
                None,
            ],
            Self::Cone {
                radius,
                degrees,
                rings,
                per_ring,
            } => [
                Some(("Radius", Real(radius))),
                Some(("Half angle, degrees", Real(degrees))),
                Some(("Rings", Whole(rings))),
                Some(("Points a ring", Whole(per_ring))),
            ],
            Self::Around { radius, per_target } => [
                Some(("Radius", Real(radius))),
                Some(("Points each", Whole(per_target))),
                None,
                None,
            ],
        }
    }

    /// Its numbers in their order, each by the name it is shown with.
    pub fn numbers(self) -> impl Iterator<Item = (&'static str, String)> {
        self.slots().into_iter().flatten().map(|(name, slot)| {
            let text = match slot {
                Slot::Real(value) => value.get().to_string(),
                Slot::Whole(value) => value.to_string(),
            };
            (name, text)
        })
    }

    pub fn set(&mut self, at: usize, text: &str) -> Result<(), ContentError> {
        let (real_at, whole_at) = (number(text), whole::<u16>(text));
        match (self, at) {
            (Self::Ring { radius, .. } | Self::Cone { radius, .. }, 0)
            | (Self::Around { radius, .. }, 0) => *radius = real_at?,
            (Self::Ring { count, .. }, 1) => *count = whole_at?,
            (Self::Annulus { inner, .. }, 0) => *inner = real_at?,
            (Self::Annulus { outer, .. }, 1) => *outer = real_at?,
            (Self::Annulus { rings, .. } | Self::Cone { rings, .. }, 2) => *rings = whole_at?,
            (Self::Annulus { per_ring, .. } | Self::Cone { per_ring, .. }, 3) => {
                *per_ring = whole_at?;
            }
            (Self::Grid { spacing, .. }, 0) => *spacing = real_at?,
            (Self::Grid { half, .. }, 1) => *half = whole_at?,
            (Self::Cone { degrees, .. }, 1) => *degrees = real_at?,
            (Self::Around { per_target, .. }, 1) => *per_target = whole_at?,
            _ => return Err(ContentError::QueryTest),
        }
        Ok(())
    }
}

impl Measure {
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Distance => "distance",
            Self::Height => "height",
            Self::Path => "path",
            Self::Visible => "visible",
            Self::Free => "free",
            Self::Project => "project",
        }
    }

    pub fn of(word: &str) -> Result<Self, ContentError> {
        let at = held(word, &MEASURES)?;
        MEASURED.get(at).copied().ok_or(ContentError::QueryTest)
    }
}

impl QueryCurve {
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Linear => "linear",
            Self::Inverse => "inverse",
            Self::Square => "square",
            Self::Constant => "constant",
        }
    }

    pub fn of(word: &str) -> Result<Self, ContentError> {
        let at = held(word, &CURVES)?;
        SHAPES.get(at).copied().ok_or(ContentError::QueryTest)
    }
}

impl QueryPick {
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Best => "best",
            Self::Top(_) => "top",
            Self::Random(_) => "random",
        }
    }

    /// The pick of this word, keeping a number that makes sense.
    pub fn of(word: &str) -> Result<Self, ContentError> {
        Ok(match PICKS.get(held(word, &PICKS)?) {
            Some(&"top") => Self::Top(3),
            Some(&"random") => Self::Random(25),
            _ => Self::Best,
        })
    }

    #[must_use]
    pub const fn amount(self) -> Option<u16> {
        match self {
            Self::Best => None,
            Self::Top(count) => Some(count),
            Self::Random(percent) => Some(percent as u16),
        }
    }

    pub fn set_amount(&mut self, text: &str) -> Result<(), ContentError> {
        match self {
            Self::Best => return Err(ContentError::QueryPick),
            Self::Top(count) => *count = whole(text)?,
            Self::Random(percent) => *percent = whole(text)?,
        }
        Ok(())
    }
}

impl QueryTest {
    pub(crate) fn set(&mut self, part: TestPart, text: &str) -> Result<(), ContentError> {
        match part {
            TestPart::From => self.from_target = held(text, &FROM)? == 1,
            TestPart::Low => self.low = number(text)?,
            TestPart::High => self.high = number(text)?,
            TestPart::Weight => self.weight = number(text)?,
            TestPart::Curve => self.curve = QueryCurve::of(text)?,
        }
        Ok(())
    }
}

impl Query {
    /// Set one field; nothing changes when the query could not run so.
    pub fn set(&mut self, field: QueryField, text: &str) -> Result<(), ContentError> {
        let mut next = self.clone();
        let cell = text.trim().starts_with('@') && field != QueryField::Targets;
        match field {
            _ if cell => next.bind(field, text)?,
            QueryField::Space => next.volume = held(text, &SPACES)? == 1,
            QueryField::Targets => next.targets = text.into(),
            QueryField::Mask => next.mask = whole(text)?,
            QueryField::Generator => {
                next.generator = QueryGenerator::of(text)?;
                next.bound
                    .retain(|(held, _)| !matches!(held, QueryField::Number(_)));
            }
            QueryField::Number(at) => next.generator.set(at, text)?,
            QueryField::Test(at, part) => {
                let test = next.tests.get_mut(at).ok_or(ContentError::QueryTest)?;
                test.set(part, text)?;
            }
            QueryField::Pick => {
                next.pick = QueryPick::of(text)?;
                next.unbind(QueryField::Amount);
            }
            QueryField::Amount => next.pick.set_amount(text)?,
        }
        if !cell {
            next.unbind(field);
        }
        next.admit()?;
        *self = next;
        Ok(())
    }

    pub fn add_test(&mut self, word: &str) -> Result<(), ContentError> {
        let mut next = self.clone();
        next.tests.push(QueryTest::new(Measure::of(word)?));
        next.admit()?;
        *self = next;
        Ok(())
    }

    pub fn remove_test(&mut self, at: usize) -> Result<(), ContentError> {
        if at >= self.tests.len() {
            return Err(ContentError::QueryTest);
        }
        self.tests.remove(at);
        self.moved_cells(at, None);
        Ok(())
    }

    /// Change places with the test before or after it.
    pub fn shift_test(&mut self, at: usize, earlier: bool) -> Result<(), ContentError> {
        let other = if earlier {
            at.checked_sub(1)
        } else {
            at.checked_add(1)
        };
        let other = other.filter(|other| *other < self.tests.len() && at < self.tests.len());
        let other = other.ok_or(ContentError::QueryTest)?;
        self.tests.swap(at, other);
        self.moved_cells(at, Some(other));
        Ok(())
    }
}
