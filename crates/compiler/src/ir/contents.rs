//! What a program holds as data: tables, timelines, widget trees and state
//! machines of animations.

use super::{Const, Qual};
use crate::origin::SiteId;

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
    pub calls: Vec<WidgetCall>,
    pub site: SiteId,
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
    pub states: Vec<visual::semantic::AnimationState>,
    pub entry: visual::semantic::PartId,
    pub transitions: Vec<visual::semantic::AnimationTransition>,
    pub flags: Vec<Flag>,
    pub site: SiteId,
}

/// A parameter of a machine and the variable of the class that is its value.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Flag {
    pub id: visual::semantic::PartId,
    pub name: String,
    pub member: Qual,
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
