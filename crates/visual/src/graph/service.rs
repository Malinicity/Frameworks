//! The nodes that do a frequent job of a game in one step: find a node, put a
//! scene in the game, move a body, cast a ray.
//!
//! Each is stated once, as data: what it takes, what it gives and which class
//! of the engine it needs. The contract, the compiler and the editor read it
//! from here.

mod ability;
mod parts;
mod words;

pub use ability::{AbilityEvent, AbilityNode, AbilityPart, AbilityShape};

use super::{Builtin, Pin};

/// Which of the two worlds of the engine a node works in.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Space {
    Plane,
    Solid,
}

/// When a node that starts something goes on.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Until {
    Started,
    Ended,
}

/// What carries a game between the machines of its players.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Link {
    Direct,
    /// One a page in a browser can use too.
    Web,
}

/// What the property a node changes little by little holds.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Moved {
    Number,
    Plane,
    Solid,
    Color,
}

/// How much a row of the report of a tool matters.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Severity {
    Info,
    Warning,
    Error,
}

impl Severity {
    pub const ALL: [Self; 3] = [Self::Info, Self::Warning, Self::Error];

    /// The word a run of a tool answers it with.
    pub const fn word(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }

    pub fn of(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.word() == word)
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Service {
    /// A node of the class by its path from this one.
    Find,
    /// A new instance of a scene whose root is of the class.
    Spawn,
    /// The resource of the class a reference names.
    Load,
    /// Moves the body this object is and slides along what it touches.
    Slide(Space),
    /// The first thing on a line.
    Ray(Space),
    /// What touches a circle or a sphere.
    Overlap(Space),
    /// Shows a line for some seconds.
    Line(Space),
    /// How long what it holds takes.
    Measure,
    Warn,
    Complain,
    /// A new object of the class.
    Create,
    /// Plays an animation of a player.
    Animate(Until),
    /// Plays the sound of a player.
    Sound(Until),
    /// Takes a property to a value in some seconds.
    Change(Moved, Until),
    /// Sends an agent to a place.
    Walk(Space, Until),
    /// The velocity that follows the way of an agent.
    Head(Space),
    /// Shows a number or a text where it is not shown already.
    ShowValue,
    ShowText,
    /// Writes a structure in a file of the player, and reads it.
    Save,
    Restore,
    /// Deletes what Save wrote there, with every copy kept of it.
    Delete,
    /// Opens a game that others can join.
    Host(Link),
    /// Goes into the game of another.
    Join(Link),
    Leave,
    /// Who asked for the remote function that runs.
    Sender,
    /// Who this one is in the game.
    Peer,
    /// Whether this one decides about a node.
    Rules,
    /// Hands that over.
    Entrust,
    /// The nodes the author has selected in the Godot editor.
    Selected,
    /// Gives a file of the project another name or place.
    Rename,
    /// Adds a row to the report of a tool.
    Report(Severity),
    /// A node of an ability graph.
    Ability(AbilityNode),
}

/// What a value of one of these nodes is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Carried {
    Boolean,
    Integer,
    Float,
    Text,
    Builtin(Builtin),
    /// An object of the class of the node.
    Object,
    /// A list of them.
    Objects,
    /// Where a scene or a resource of that class is stored.
    Stored,
    /// A value of the structure of the node.
    Record,
}

/// A value the node takes or gives, at the place its position says. The
/// position is what a document stores, so new ones go at the end.
pub type Part = (&'static str, Carried);

/// Whether the node is about a class.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum About {
    Nothing,
    /// One that objects can be made of.
    Made,
    /// One that inherits from this class of the engine.
    Class(&'static str),
    /// The same, for any of these classes.
    Among(&'static [&'static str]),
    /// The same as one, for what is found. Without it, anything is.
    Perhaps(&'static str),
    /// A structure of the document.
    Structure,
}

/// The classes that show a text of their own.
const WORDED: [&str; 5] = ["Label", "RichTextLabel", "Button", "LineEdit", "TextEdit"];
const SOUNDED: [&str; 3] = [
    "AudioStreamPlayer",
    "AudioStreamPlayer2D",
    "AudioStreamPlayer3D",
];

/// How reading a file can end without its value.
pub const MISSING: Pin = Pin::Slot(10);
pub const DAMAGED: Pin = Pin::Slot(11);
pub const NEWER: Pin = Pin::Slot(12);

impl Service {
    /// The jobs that are not nodes of an ability.
    const OTHERS: [Self; 52] = [
        Self::Find,
        Self::Spawn,
        Self::Load,
        Self::Slide(Space::Plane),
        Self::Slide(Space::Solid),
        Self::Ray(Space::Plane),
        Self::Ray(Space::Solid),
        Self::Overlap(Space::Plane),
        Self::Overlap(Space::Solid),
        Self::Line(Space::Plane),
        Self::Line(Space::Solid),
        Self::Measure,
        Self::Warn,
        Self::Complain,
        Self::Create,
        Self::Animate(Until::Started),
        Self::Animate(Until::Ended),
        Self::Sound(Until::Started),
        Self::Sound(Until::Ended),
        Self::Change(Moved::Number, Until::Started),
        Self::Change(Moved::Number, Until::Ended),
        Self::Change(Moved::Plane, Until::Started),
        Self::Change(Moved::Plane, Until::Ended),
        Self::Change(Moved::Solid, Until::Started),
        Self::Change(Moved::Solid, Until::Ended),
        Self::Change(Moved::Color, Until::Started),
        Self::Change(Moved::Color, Until::Ended),
        Self::Walk(Space::Plane, Until::Started),
        Self::Walk(Space::Plane, Until::Ended),
        Self::Walk(Space::Solid, Until::Started),
        Self::Walk(Space::Solid, Until::Ended),
        Self::Head(Space::Plane),
        Self::Head(Space::Solid),
        Self::ShowValue,
        Self::ShowText,
        Self::Save,
        Self::Restore,
        Self::Delete,
        Self::Host(Link::Direct),
        Self::Host(Link::Web),
        Self::Join(Link::Direct),
        Self::Join(Link::Web),
        Self::Leave,
        Self::Sender,
        Self::Peer,
        Self::Rules,
        Self::Entrust,
        Self::Selected,
        Self::Rename,
        Self::Report(Severity::Info),
        Self::Report(Severity::Warning),
        Self::Report(Severity::Error),
    ];

    /// Every job: the others, then each node of an ability in its own order.
    pub const ALL: [Self; Self::OTHERS.len() + AbilityNode::ALL.len()] = {
        let mut all = [Self::Find; Self::OTHERS.len() + AbilityNode::ALL.len()];
        let mut free: &mut [Self] = &mut all;
        let mut others: &[Self] = &Self::OTHERS;
        while let [first, rest @ ..] = others {
            // Moved out and back: a reborrow would outlive the turn.
            let slots = free;
            match slots {
                [slot, after @ ..] => {
                    *slot = *first;
                    free = after;
                }
                full => free = full,
            }
            others = rest;
        }
        let mut nodes: &[AbilityNode] = &AbilityNode::ALL;
        while let [first, rest @ ..] = nodes {
            // Moved out and back: a reborrow would outlive the turn.
            let slots = free;
            match slots {
                [slot, after @ ..] => {
                    *slot = Self::Ability(*first);
                    free = after;
                }
                full => free = full,
            }
            nodes = rest;
        }
        all
    };

    pub const fn about(self) -> About {
        match self {
            Self::Find | Self::Spawn => About::Class("Node"),
            Self::Load => About::Class("Resource"),
            Self::Create => About::Made,
            Self::Animate(_) => About::Class("AnimationPlayer"),
            Self::Sound(_) => About::Among(&SOUNDED),
            Self::Change(..) | Self::Rules | Self::Entrust | Self::Selected => About::Class("Node"),
            Self::Walk(Space::Plane, _) | Self::Head(Space::Plane) => {
                About::Class("NavigationAgent2D")
            }
            Self::Walk(Space::Solid, _) | Self::Head(Space::Solid) => {
                About::Class("NavigationAgent3D")
            }
            Self::ShowValue => About::Class("Range"),
            Self::ShowText => About::Among(&WORDED),
            Self::Save | Self::Restore => About::Structure,
            Self::Ray(Space::Plane) | Self::Overlap(Space::Plane) => About::Perhaps("Node2D"),
            Self::Ray(Space::Solid) | Self::Overlap(Space::Solid) => About::Perhaps("Node3D"),
            _ => About::Nothing,
        }
    }

    /// The class of the engine the object that runs the node must be of.
    pub const fn runs_as(self) -> Option<&'static str> {
        match self {
            Self::Slide(Space::Plane) => Some("CharacterBody2D"),
            Self::Slide(Space::Solid) => Some("CharacterBody3D"),
            Self::Find | Self::Spawn | Self::Ray(_) | Self::Overlap(_) | Self::Line(_) => {
                Some("Node")
            }
            Self::Host(_) | Self::Join(_) | Self::Leave | Self::Sender | Self::Peer => Some("Node"),
            Self::Ability(_) => None,
            _ if self.waits() => Some("Node"),
            _ => None,
        }
    }

    /// Whether it can end without what it was asked for, by a way of its own.
    pub const fn misses(self) -> bool {
        matches!(
            self,
            Self::Find
                | Self::Spawn
                | Self::Load
                | Self::Animate(_)
                | Self::Sound(_)
                | Self::Change(..)
                | Self::Walk(..)
                | Self::Save
                | Self::Delete
                | Self::Host(_)
                | Self::Join(_)
        )
    }

    /// Whether it goes on only when what it starts has ended.
    pub const fn waits(self) -> bool {
        matches!(
            self,
            Self::Animate(Until::Ended)
                | Self::Sound(Until::Ended)
                | Self::Change(_, Until::Ended)
                | Self::Walk(_, Until::Ended)
        ) || matches!(self, Self::Ability(node) if matches!(node.shape(), AbilityShape::Wait))
    }

    /// The way out when it did what it was asked for.
    pub const fn done(self) -> Pin {
        if self.waits() {
            Pin::Completed
        } else {
            Pin::Next
        }
    }

    /// Its other ways out, which tell what it found.
    pub const fn ways(self) -> &'static [(Pin, &'static str)] {
        match self {
            Self::Restore => &[
                (MISSING, "Missing"),
                (DAMAGED, "Damaged"),
                (NEWER, "Other version"),
            ],
            _ => &[],
        }
    }

    /// What the path it holds is called, for the ones that hold one.
    pub const fn body(self) -> Option<&'static str> {
        match self {
            Self::Spawn => Some("Before entering"),
            Self::Measure => Some("Body"),
            _ => None,
        }
    }

    /// Whether what follows `out` comes back to the node when it ends.
    pub const fn holds(self, out: Pin) -> bool {
        matches!(out, Pin::Body) && self.body().is_some()
    }

    /// Whether it can change something, or only looks.
    pub const fn changes(self) -> bool {
        !matches!(
            self,
            Self::Find
                | Self::Load
                | Self::Ray(_)
                | Self::Overlap(_)
                | Self::Sender
                | Self::Peer
                | Self::Rules
                | Self::Selected
        ) && !matches!(self, Self::Ability(node) if matches!(node.shape(), AbilityShape::Read))
    }

    /// Whether it works in the Godot editor and nowhere else.
    pub const fn is_tool(self) -> bool {
        matches!(self, Self::Selected | Self::Rename | Self::Report(_))
    }
}
