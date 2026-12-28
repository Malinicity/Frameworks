//! What the panel of a state machine says: its messages, the fields typed in,
//! the lists of choices and the part the fields are about.

use super::{Flag, Try};
use visual::graph::SymbolId;
use visual::semantic::{
    AnimationCondition, AnimationLayer, AnimationParameter, AnimationState, AnimationTransition,
    BlendSync, Comparison, PartId,
};

/// A field of the chosen part that is typed in.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Typed {
    Player,
    StateName,
    /// The one clip of a state or layer.
    Clip,
    /// The clip and the place of a point of a blend space.
    PointClip(u8),
    PointX(u8),
    PointY(u8),
    /// The bounds, divisions and smoothing of an axis of a blend space.
    AxisLow(u8),
    AxisHigh(u8),
    AxisDivisions(u8),
    AxisSmoothing(u8),
    /// The bones a layer touches with their descendants, separated by commas.
    Branches,
    LayerName,
    Weight,
    /// The tracks of a layer, separated by commas.
    Tracks,
    RootTrack,
    RootPosition,
    RootRotation,
    Fade,
    Priority,
    /// How fast a state plays.
    Speed,
    ParameterName,
    /// What a number parameter starts with.
    ParameterStart,
    /// The signal of a notify or the variable of a curve.
    MarkName(PartId),
    /// The time of a notify, in seconds.
    NotifyTime(PartId),
    /// The keys of a curve, as `time:value` separated by commas.
    CurveKeys(PartId),
    /// The value one thing a transition waits for compares its number with.
    Against(u8),
    /// The value of a number parameter in the preview.
    TryValue(PartId),
}

/// A list of choices that opens under its button.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Pick {
    Class,
    Step,
    /// The variable of a new parameter.
    NewParameter,
    /// The variable the chosen parameter is.
    Variable,
    From,
    To,
    /// One thing a transition waits for.
    Condition(u8),
    /// How it compares a number.
    Comparison(u8),
    /// The parameter that multiplies the speed of a state.
    SpeedBy,
    /// The parameter that says how fast the machine plays.
    Pace,
    /// Whether a state or layer plays a clip or a blend space.
    Plays,
    /// The parameter of an axis of a blend space.
    Axis(u8),
    /// What says the weight of a layer.
    Weighed,
    /// How the clips of a blend space keep time.
    Sync,
    /// The clip of a notify or curve.
    MarkClip(PartId),
}

#[derive(Clone, Debug)]
pub enum Msg {
    /// Choose the part the fields are about; none for the machine itself.
    Open(Option<PartId>),
    /// Open a list of choices, or close it.
    Pick(Pick),
    Class(Option<SymbolId>),
    Clock(visual::semantic::Clock),
    AddState,
    AddAlias,
    /// Have the chosen alias stand for this state, or no more; none is every
    /// state.
    Stands(Option<PartId>),
    /// How this thing a transition waits for compares its number.
    Comparison(u8, Comparison),
    Try(Try),
    AddLayer,
    Entry,
    AddTransition,
    From(PartId),
    To(PartId),
    /// What this thing a transition waits for is to be.
    Condition(u8, AnimationCondition),
    /// One more thing for the transition to wait for.
    AddCondition,
    RemoveCondition(u8),
    /// The parameter that multiplies the speed of the chosen state, if any.
    SpeedBy(Option<PartId>),
    /// The parameter that says how fast the machine plays, if any.
    Pace(Option<PartId>),
    /// A parameter for this variable, or a flag of a new name.
    AddParameter(Option<Flag>),
    /// A number parameter of a new name.
    AddNumber,
    /// Make the chosen parameter the one of this variable.
    Variable(Flag),
    Starts(bool),
    /// Play a clip, or a blend space of one or two axes.
    Plays(usize),
    /// Give this axis of the blend space this parameter.
    Axis(usize, PartId),
    AddPoint,
    RemovePoint(u8),
    /// Whether the layer is added to what is below instead of replacing it.
    Additive(bool),
    /// The parameter that weighs the layer; none for a fixed weight.
    Weighed(Option<PartId>),
    /// Whether this axis of the blend space snaps to its grid.
    Snap(usize, bool),
    Sync(BlendSync),
    LayerSynced(bool),
    /// A notify on the first clip of the chosen state or layer.
    AddNotify,
    /// A curve on the first clip of the chosen state or layer.
    AddCurve,
    /// Delete a notify or a curve.
    RemoveMark(PartId),
    /// Put a notify or curve on another clip.
    MarkClip(PartId, Box<str>),
    /// Delete the chosen part.
    Delete,
    Type(Typed, String),
    Commit(Typed),
}

/// What the fields are about.
#[derive(Clone, Copy)]
pub enum Chosen<'a> {
    Machine,
    State(&'a AnimationState),
    Layer(&'a AnimationLayer),
    Transition(&'a AnimationTransition),
    Parameter(&'a AnimationParameter),
}

impl Chosen<'_> {
    pub const fn id(self) -> Option<PartId> {
        match self {
            Self::Machine => None,
            Self::State(held) => Some(held.id),
            Self::Layer(held) => Some(held.id),
            Self::Transition(held) => Some(held.id),
            Self::Parameter(held) => Some(held.id),
        }
    }
}
