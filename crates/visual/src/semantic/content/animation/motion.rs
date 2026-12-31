//! What a state or a layer plays, the layers over the machine and the root
//! motion taken out of it.

use super::PartId;
use crate::graph::Float;

/// The value a parameter starts with, which is also what kind it is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ParameterValue {
    /// What a transition can wait for.
    Flag(bool),
    /// What places a blend space or weighs a layer.
    Number(Float),
}

/// What a state or a layer plays.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AnimationMotion {
    /// One clip; empty while none is chosen.
    Clip(Box<str>),
    /// Several clips mixed by where the parameters are among them.
    Space(BlendSpace),
    /// Nothing: a state that only stands for others, as the source of the
    /// transitions that leave from it. A layer plays none.
    Alias(StateAlias),
}

/// The states an alias stands for. It never stands for an alias.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum StateAlias {
    /// Every state, those made later too.
    Every,
    Of(Vec<PartId>),
}

/// The number parameters that place a blend space; none while none is chosen.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BlendAxes {
    One(Option<PartId>),
    Two([Option<PartId>; 2]),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BlendSpace {
    pub axes: BlendAxes,
    pub points: Vec<BlendPoint>,
    /// The grid and the smoothing of each axis; a space of one reads the first.
    pub axis: [BlendAxis; 2],
    pub sync: BlendSync,
}

/// The most divisions the grid of an axis has.
pub const MAX_GRID_DIVISIONS: u16 = 1024;

/// The grid points are placed on along one axis, and how slowly its parameter
/// is followed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BlendAxis {
    pub low: Float,
    pub high: Float,
    pub divisions: u16,
    /// Whether a place written or added lands on a line of the grid.
    pub snap: bool,
    /// The time constant in seconds: after it, about 63% of a change of the
    /// parameter is covered. Zero follows it at once.
    pub smoothing: Float,
}

/// Whether the clips of a blend space that are not seen keep time with those
/// that are, as the engine's `sync_mode`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum BlendSync {
    /// They stand still.
    #[default]
    Off,
    /// They go on at their own pace.
    Independent,
    /// All are scaled to one cycle, weighed by how much of each is seen.
    Cyclic,
}

impl Default for BlendAxis {
    fn default() -> Self {
        Self {
            low: Float::ZERO,
            high: Float::ONE,
            divisions: 4,
            snap: false,
            smoothing: Float::ZERO,
        }
    }
}

impl BlendAxis {
    /// `value`, or the nearest line of the grid while it snaps.
    pub fn snapped(self, value: Float) -> Float {
        if !self.snap {
            return value;
        }
        let (low, high) = (self.low.get(), self.high.get());
        let cells = f64::from(self.divisions);
        let step = (high - low) / cells;
        let line = ((value.get() - low) / step).round().clamp(0.0, cells);
        // Only a grid no machine admits has a line that is no number.
        let Some(snapped) = Float::new(low + line * step) else {
            return value;
        };
        snapped
    }
}

/// A clip at a place of a blend space. A space of one axis has every `y` zero.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BlendPoint {
    pub clip: Box<str>,
    pub x: Float,
    pub y: Float,
    /// The number parameters that place it on each axis when the tree is made,
    /// in place of `x` and `y`, so each instance has its own sample speeds.
    pub bound: [Option<PartId>; 2],
}

/// How much of a layer is seen.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LayerWeight {
    /// From 0 to 1.
    Fixed(Float),
    /// The number parameter that says it at each step.
    Parameter(PartId),
}

/// What plays over the machine and the layers made before it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AnimationLayer {
    pub id: PartId,
    /// Different from those of the other layers.
    pub name: Box<str>,
    pub motion: AnimationMotion,
    /// Added to what is below, instead of taking its place.
    pub additive: bool,
    pub weight: LayerWeight,
    /// The tracks it touches, as the clips name them; every track when this
    /// and `branches` are empty.
    pub tracks: Vec<Box<str>>,
    /// Bones it touches with all their descendants, each as `skeleton:bone`.
    pub branches: Vec<Box<str>>,
    /// Whether its clips and those below keep advancing while not seen.
    pub sync: bool,
}

/// The movement of one track, taken out of the clips and handed to the class.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct RootMotion {
    /// The track, as the clips name it; empty for no root motion.
    pub track: Box<str>,
    /// The `Vector3` variable given the movement of each step; empty for none.
    pub position: Box<str>,
    /// The `Quaternion` variable given the turn of each step; empty for none.
    pub rotation: Box<str>,
}

impl BlendAxes {
    pub const fn parameters(self) -> [Option<PartId>; 2] {
        match self {
            Self::One(x) => [x, None],
            Self::Two(both) => both,
        }
    }

    /// Whether an axis has no parameter.
    pub const fn is_open(self) -> bool {
        match self {
            Self::One(x) => x.is_none(),
            Self::Two([x, y]) => x.is_none() || y.is_none(),
        }
    }
}

impl BlendSpace {
    /// A space with no grid to snap to, no smoothing and no sync.
    pub fn new(axes: BlendAxes, points: Vec<BlendPoint>) -> Self {
        Self {
            axes,
            points,
            axis: [BlendAxis::default(); 2],
            sync: BlendSync::Off,
        }
    }

    /// Whether its points are enough for the engine to play something: one on a
    /// line, three that are not in a line on a plane.
    pub fn covers(&self) -> bool {
        if matches!(self.axes, BlendAxes::One(_)) {
            return !self.points.is_empty();
        }
        let at = |point: &BlendPoint| (point.x.get(), point.y.get());
        let Some(first) = self.points.first().map(at) else {
            return false;
        };
        let from = |point: &BlendPoint| (point.x.get() - first.0, point.y.get() - first.1);
        let mut others = self.points.iter().map(from);
        let Some(side) = others.find(|held| *held != (0.0, 0.0)) else {
            return false;
        };
        others.any(|held| side.0 * held.1 - side.1 * held.0 != 0.0)
    }
}

impl AnimationMotion {
    /// The clips it names, the empty ones too.
    pub fn clips(&self) -> impl Iterator<Item = &str> {
        let (one, points) = match self {
            Self::Clip(clip) => (Some(&**clip), &[][..]),
            Self::Space(space) => (None, &space.points[..]),
            Self::Alias(_) => (None, &[][..]),
        };
        one.into_iter()
            .chain(points.iter().map(|point| &*point.clip))
    }

    /// The number parameters its blend space names: those of its axes and
    /// those that place its points.
    pub fn parameters(&self) -> impl Iterator<Item = PartId> {
        let space = self.space().into_iter();
        space.flat_map(|space| {
            let placed = space.points.iter().flat_map(|point| point.bound);
            space.axes.parameters().into_iter().chain(placed).flatten()
        })
    }

    pub const fn space(&self) -> Option<&BlendSpace> {
        match self {
            Self::Clip(_) | Self::Alias(_) => None,
            Self::Space(space) => Some(space),
        }
    }

    pub const fn alias(&self) -> Option<&StateAlias> {
        match self {
            Self::Clip(_) | Self::Space(_) => None,
            Self::Alias(alias) => Some(alias),
        }
    }

    /// Whether it lacks a clip, or points to mix.
    pub fn is_silent(&self) -> bool {
        let uncovered = self.space().is_some_and(|space| !space.covers());
        uncovered || self.clips().any(str::is_empty)
    }
}

impl AnimationLayer {
    /// The number parameters it uses.
    pub fn numbers(&self) -> impl Iterator<Item = PartId> {
        let weight = match self.weight {
            LayerWeight::Parameter(id) => Some(id),
            LayerWeight::Fixed(_) => None,
        };
        self.motion.parameters().chain(weight)
    }
}
