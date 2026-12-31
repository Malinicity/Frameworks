//! Spatial queries: generate candidate points, filter and score them, and pick.
//!
//! What a query tests is Rust it writes as a `match` over its stages; this
//! module owns the requests, the points and what a step may spend. The engine
//! is behind [`Probe`], so a query runs the same against a mock.

mod generate;
mod job;
mod replay;
mod service;

pub use generate::Generator;
pub use replay::{MIXER, Replay, SealError, request_seed, seal, unseal};
pub use service::{Handle, Poll, Queries, Refusal, TakeError};

use snapshot::splitmix;

/// Candidates one query may make.
pub const MAX_POINTS: usize = 256;
/// Entities a query may ring its points around.
pub const MAX_TARGETS: usize = 64;

/// Where the points of a query lie.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Space {
    /// The first two coordinates, as a 2D game has them.
    Plane,
    /// Three coordinates with the second up: points spread on the ground.
    Volume,
}

/// A candidate.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub at: [f64; 3],
    pub yaw: f64,
    pub score: f64,
    /// The order in which it was made, which breaks ties.
    pub index: u16,
}

/// One point a query made and the test that dropped it, if one did.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Candidate {
    pub point: Point,
    pub dropped: Option<u8>,
}

/// What is asked, fixed when the query is admitted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Asked {
    /// Who asks; its requests go when it does.
    pub owner: u64,
    pub origin: [f64; 3],
    /// Where the asker faces, in radians on the ground.
    pub yaw: f64,
    pub target: [f64; 3],
    pub seed: u64,
}

/// The work each kind of operation costs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Costs {
    pub point: u32,
    pub overlap: u32,
    pub ray: u32,
    pub path: u32,
    /// Moving a point to where one can stand. No stage declares it, so a step
    /// pays what it cost over the declared work after the operation.
    pub project: u32,
    /// Asking where the entities a query is about are.
    pub targets: u32,
}

impl Costs {
    /// The costs of the tests and fixtures. A game publishes measured ones.
    pub const FIXTURE: Self = Self {
        point: 1,
        overlap: 8,
        ray: 32,
        path: 64,
        project: 1,
        targets: 1,
    };
}

/// How much a service may hold and spend. A replay needs the same one.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Profile {
    /// Requests in flight.
    pub slots: u16,
    /// Work units of one step.
    pub budget: u32,
    pub costs: Costs,
}

/// The part of the engine that did not answer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Unavailable {
    Physics,
    Navigation,
    Targets,
    /// The world is not made yet: the request waits and asks again.
    NotYet,
}

/// What a query asks the engine. Each call is one indivisible operation.
pub trait Probe {
    /// Who the next operation is for and which query it is, so a host finds
    /// the world and the nodes that query looks at.
    fn serve(&mut self, owner: u64, query: &'static str) {
        let _ = (owner, query);
    }

    /// Whether nothing of `mask` stands between the two places.
    fn visible(&mut self, mask: u32, from: [f64; 3], to: [f64; 3]) -> Result<bool, Unavailable>;
    /// Whether something on `mask` is in the room of this radius that stands on
    /// `at`.
    fn overlaps(&mut self, mask: u32, at: [f64; 3], radius: f64) -> Result<bool, Unavailable>;
    /// The nearest place to stand, or none.
    fn project(&mut self, at: [f64; 3]) -> Result<Option<[f64; 3]>, Unavailable>;
    /// The length of the way between two places, or none when there is no way.
    fn path_cost(&mut self, from: [f64; 3], to: [f64; 3]) -> Result<Option<f64>, Unavailable>;
    /// Where the entities a query is about are, in an order that does not change
    /// between calls. Writes as many as `found` holds and returns how many
    /// there are, so that the caller knows when some did not fit.
    fn targets(&mut self, found: &mut [[f64; 3]]) -> Result<usize, Unavailable>;
    /// Which entity each place the last `targets` wrote is of, in the same
    /// order: writes as many as `ids` holds and returns how many it wrote. A
    /// host that cannot say writes none, and no answer then names an entity.
    fn target_ids(&mut self, ids: &mut [i64]) -> usize {
        let _ = ids;
        0
    }
}

/// What a stage says of a point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Verdict {
    Keep,
    Drop,
    /// A weight and a value from nothing to one, for the weighted mean.
    Score(f64, f64),
    Failed(Unavailable),
}

/// What a stage reads while it judges a point.
pub struct Context<'a> {
    pub asked: &'a Asked,
    /// The layers the rays and overlaps of this query meet.
    pub mask: u32,
    pub probe: &'a mut dyn Probe,
}

impl Context<'_> {
    /// Keep the points that see `from`.
    pub fn seen(&mut self, from: [f64; 3], at: [f64; 3]) -> Verdict {
        match self.probe.visible(self.mask, from, at) {
            Ok(true) => Verdict::Keep,
            Ok(false) => Verdict::Drop,
            Err(why) => Verdict::Failed(why),
        }
    }

    /// Keep the points with room of `radius` around them.
    pub fn free(&mut self, at: [f64; 3], radius: f64) -> Verdict {
        match self.probe.overlaps(self.mask, at, radius) {
            Ok(false) => Verdict::Keep,
            Ok(true) => Verdict::Drop,
            Err(why) => Verdict::Failed(why),
        }
    }

    /// Keep a value between `low` and `high`, and score it when it has weight.
    #[must_use]
    pub fn rated(value: f64, low: f64, high: f64, curve: Curve, weight: f64) -> Verdict {
        if !(low..=high).contains(&value) {
            Verdict::Drop
        } else if weight > 0.0 {
            Verdict::Score(weight, curve.value(scaled(value, low, high)))
        } else {
            Verdict::Keep
        }
    }

    /// Keep the points with a way to them of a length between `low` and `high`.
    pub fn walked(
        &mut self,
        from: [f64; 3],
        to: [f64; 3],
        low: f64,
        high: f64,
        curve: Curve,
        weight: f64,
    ) -> Verdict {
        match self.probe.path_cost(from, to) {
            Ok(Some(length)) => Self::rated(length, low, high, curve, weight),
            Ok(None) => Verdict::Drop,
            Err(why) => Verdict::Failed(why),
        }
    }

    /// Move the point to where one can stand, or drop it. What comes after
    /// judges the new place.
    pub fn projected(&mut self, point: &mut Point) -> Verdict {
        match self.probe.project(point.at) {
            Ok(Some(at)) => {
                point.at = at;
                Verdict::Keep
            }
            Ok(None) => Verdict::Drop,
            Err(why) => Verdict::Failed(why),
        }
    }
}

/// A query as the compiler writes it.
pub trait QueryCode: Sync {
    fn name(&self) -> &'static str;
    /// Changes with anything that changes an answer.
    fn hash(&self) -> u64;
    fn space(&self) -> Space;
    fn generator(&self) -> Generator;
    fn pick(&self) -> Pick;
    /// The layers its rays and overlaps meet.
    fn mask(&self) -> u32 {
        u32::MAX
    }
    /// What the test of this stage looks at, for showing why a point fell.
    fn label(&self, stage: u8) -> &'static str {
        let _ = stage;
        ""
    }
    /// The group of the nodes it is about, for a host that looks them up.
    fn about(&self) -> &'static str {
        ""
    }
    /// Tests applied to each point, in their order.
    fn stages(&self) -> u8;
    /// The work of one point through `stage`.
    fn cost(&self, stage: u8, costs: &Costs) -> u32;
    fn step(&self, stage: u8, point: &mut Point, context: &mut Context<'_>) -> Verdict;
}

/// How a value from nothing to one scores.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Curve {
    Linear,
    Inverse,
    Square,
    Constant,
}

impl Curve {
    #[must_use]
    pub fn value(self, u: f64) -> f64 {
        match self {
            Self::Linear => u,
            Self::Inverse => 1.0 - u,
            Self::Square => u * u,
            Self::Constant => 1.0,
        }
    }
}

/// `value` from nothing at `low` to one at `high`, held inside them.
#[must_use]
pub fn scaled(value: f64, low: f64, high: f64) -> f64 {
    ((value - low) / (high - low)).clamp(0.0, 1.0)
}

#[must_use]
pub fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    let [x, y, z] = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    (x * x + y * y + z * z).sqrt()
}

/// The point `by` above, for a volume where the second coordinate is up.
#[must_use]
pub fn raised(at: [f64; 3], by: f64) -> [f64; 3] {
    let [x, y, z] = at;
    [x, y + by, z]
}

/// How much higher `to` stands than `from` in a volume, where the second
/// coordinate is up.
#[must_use]
pub fn rise(from: [f64; 3], to: [f64; 3]) -> f64 {
    to[1] - from[1]
}

/// The `n`th draw, counted from nothing, of the sequence that starts at `seed`.
#[must_use]
pub fn mixed(seed: u64, n: u64) -> u64 {
    splitmix::after(seed.wrapping_add(splitmix::STEP.wrapping_mul(n)))
}

/// What a query gives back.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Pick {
    Best,
    /// The first `n` by score.
    TopK(u16),
    /// One drawn among the best `p` percent.
    RandomTop(u8),
}

/// Why a query ended without an answer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Failure {
    Unavailable(Unavailable),
    /// A score or a place stopped being a number.
    NotFinite,
    /// More entities than [`MAX_TARGETS`], or more points around them than
    /// [`MAX_POINTS`].
    TooMany,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Outcome {
    /// So many points to take, the best first.
    Ranked(u16),
    /// The search ran and nothing passed.
    Empty,
    Failed(Failure),
}
