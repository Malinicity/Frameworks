//! What a program holds as data: tables, timelines, widget trees and state
//! machines of animations.

use super::{Const, Qual, SignalId};
use crate::origin::{Origin, SiteId};

/// A table that some node reads.
#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub id: Qual,
    /// The structure of its rows.
    pub of: Qual,
    pub rows: Vec<(String, Const)>,
    /// What is handed out where there is no row of the name.
    pub start: Const,
}

/// A table of the documents, whether a graph reads it or not, for the
/// handwritten Rust of the game.
#[derive(Clone, Debug, PartialEq)]
pub struct Declared {
    pub name: String,
    pub of: Qual,
    pub rows: Vec<(String, Const)>,
    /// Where the table is declared.
    pub origin: Origin,
}

/// A timeline that each object of a class has.
#[derive(Clone, Debug, PartialEq)]
pub struct Timeline {
    pub id: Qual,
    pub held: visual::semantic::Timeline,
    pub site: SiteId,
}

/// The tree of controls a class makes of itself, under its instance.
#[derive(Clone, Debug, PartialEq)]
pub struct Widget {
    /// The first is the root, which is the instance itself.
    pub nodes: Vec<visual::semantic::WidgetNode>,
    /// The class each control that is an instance of another widget is made of.
    pub instances: std::collections::BTreeMap<visual::semantic::PartId, Qual>,
    pub calls: Vec<WidgetCall>,
    pub animations: Vec<Animation>,
    pub site: SiteId,
}

/// A timeline that keys controls of the tree, played by an `AnimationPlayer`
/// of its name.
#[derive(Clone, Debug, PartialEq)]
pub struct Animation {
    pub name: String,
    pub held: visual::semantic::Timeline,
    /// The way from the root to the control each track keys and its property,
    /// in the order of the tracks.
    pub keyed: Vec<(String, String)>,
}

/// A signal of one control that a function of the program hears.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WidgetCall {
    pub node: visual::semantic::PartId,
    pub signal: visual::semantic::WidgetSignal,
    pub function: Qual,
    /// The class whose copy of the function it is; none for one that needs no instance.
    pub of: Option<Qual>,
}

/// The `AnimationTree` a class makes of a state machine, under its instance.
#[derive(Clone, Debug, PartialEq)]
pub struct Machine {
    /// The way from the instance to the player with the clips.
    pub player: String,
    /// The step of the engine that advances it.
    pub clock: visual::semantic::Clock,
    /// The number parameter that says how fast the whole tree plays, if any.
    pub speed_parameter: Option<visual::semantic::PartId>,
    pub states: Vec<visual::semantic::AnimationState>,
    pub entry: visual::semantic::PartId,
    pub transitions: Vec<visual::semantic::AnimationTransition>,
    pub layers: Vec<visual::semantic::AnimationLayer>,
    pub parameters: Vec<Fed>,
    pub notifies: Vec<Told>,
    pub curves: Vec<Curved>,
    pub root: Option<Root>,
    pub site: SiteId,
}

/// A notify of a clip that a state or layer plays, and the signal it emits.
#[derive(Clone, Debug, PartialEq)]
pub struct Told {
    pub part: visual::semantic::PartId,
    pub clip: String,
    /// Seconds from the start of the clip.
    pub time: f64,
    pub signal: SignalId,
}

/// A curve of a clip and the variable of the class given its blended value.
#[derive(Clone, Debug, PartialEq)]
pub struct Curved {
    pub part: visual::semantic::PartId,
    pub clip: String,
    pub name: String,
    /// The times and values of its keys, in order.
    pub keys: Vec<(f64, f64)>,
    pub member: Qual,
}

/// A parameter of a machine and the variable of the class that is its value.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Fed {
    pub id: visual::semantic::PartId,
    pub name: String,
    pub member: Qual,
    /// A number; a flag when not.
    pub number: bool,
    /// The variable of a number is an integer, and the tree is given it as one
    /// with a fraction.
    pub whole: bool,
}

/// The root motion of a machine and the variables given it at each step.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Root {
    /// The track, as the clips name it.
    pub track: String,
    pub position: Option<Qual>,
    pub rotation: Option<Qual>,
}

/// When a timeline runs something.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Moment {
    /// Each step it moved in.
    Updated,
    /// Once, when it got to its end.
    Finished,
    /// When it passes a key of this track.
    Event(u8),
}
