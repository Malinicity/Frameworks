//! What each of the frequent jobs takes and gives, and what an input that is
//! not connected stands for.

use super::{Carried, Link, Moved, Part, Service, Space};
use crate::graph::{Builtin, Float, Literal};

const VECTOR2: Carried = Carried::Builtin(Builtin::Vector2);
const VECTOR3: Carried = Carried::Builtin(Builtin::Vector3);
const COLOR: Carried = Carried::Builtin(Builtin::Color);
const PATH: Carried = Carried::Builtin(Builtin::NodePath);

const RAY2: [Part; 5] = [
    ("From", VECTOR2),
    ("To", VECTOR2),
    ("Mask", Carried::Integer),
    ("Areas", Carried::Boolean),
    ("Skip this object", Carried::Boolean),
];
const RAY3: [Part; 5] = [
    ("From", VECTOR3),
    ("To", VECTOR3),
    ("Mask", Carried::Integer),
    ("Areas", Carried::Boolean),
    ("Skip this object", Carried::Boolean),
];
const HIT2: [Part; 4] = [
    ("Hit", Carried::Boolean),
    ("Point", VECTOR2),
    ("Normal", VECTOR2),
    ("Collider", Carried::Object),
];
const HIT3: [Part; 4] = [
    ("Hit", Carried::Boolean),
    ("Point", VECTOR3),
    ("Normal", VECTOR3),
    ("Collider", Carried::Object),
];
const OVERLAP2: [Part; 5] = [
    ("Center", VECTOR2),
    ("Radius", Carried::Float),
    ("Mask", Carried::Integer),
    ("Areas", Carried::Boolean),
    ("Skip this object", Carried::Boolean),
];
const OVERLAP3: [Part; 5] = [
    ("Center", VECTOR3),
    ("Radius", Carried::Float),
    ("Mask", Carried::Integer),
    ("Areas", Carried::Boolean),
    ("Skip this object", Carried::Boolean),
];
const LINE2: [Part; 5] = [
    ("From", VECTOR2),
    ("To", VECTOR2),
    ("Color", COLOR),
    ("Width", Carried::Float),
    ("Seconds", Carried::Float),
];
const LINE3: [Part; 4] = [
    ("From", VECTOR3),
    ("To", VECTOR3),
    ("Color", COLOR),
    ("Seconds", Carried::Float),
];

const ANIMATION: [Part; 4] = [
    ("Player", Carried::Object),
    ("Animation", Carried::Text),
    ("Speed", Carried::Float),
    ("Backwards", Carried::Boolean),
];
const SOUND: [Part; 2] = [("Player", Carried::Object), ("From", Carried::Float)];

/// What a change of a property takes, for what the property holds.
const fn change(to: Carried) -> [Part; 5] {
    [
        ("Node", Carried::Object),
        ("Property", PATH),
        ("To", to),
        ("Seconds", Carried::Float),
        ("Smooth", Carried::Boolean),
    ]
}

const CHANGE_NUMBER: [Part; 5] = change(Carried::Float);
const CHANGE_PLANE: [Part; 5] = change(VECTOR2);
const CHANGE_SOLID: [Part; 5] = change(VECTOR3);
const CHANGE_COLOR: [Part; 5] = change(COLOR);

/// Every collision layer of the engine.
const LAYERS: Literal = Literal::Integer(0xFFFF_FFFF);
/// The port the examples of the engine use.
const PORT: Literal = Literal::Integer(7000);
const PLAYERS: Literal = Literal::Integer(32);
const YES: Literal = Literal::Boolean(true);
const ONE: Literal = Literal::Float(Float::ONE);

impl Service {
    pub const fn takes(self) -> &'static [Part] {
        match self {
            Self::Find => &[("Path", PATH)],
            Self::Spawn => &[
                ("Scene", Carried::Stored),
                ("Parent", PATH),
                ("Deferred", Carried::Boolean),
            ],
            Self::Load => &[("Resource", Carried::Stored)],
            Self::Slide(Space::Plane) => &[("Velocity", VECTOR2)],
            Self::Slide(Space::Solid) => {
                &[("Velocity", VECTOR3), ("Max Step Height", Carried::Float)]
            }
            Self::Ray(Space::Plane) => &RAY2,
            Self::Ray(Space::Solid) => &RAY3,
            Self::Overlap(Space::Plane) => &OVERLAP2,
            Self::Overlap(Space::Solid) => &OVERLAP3,
            Self::Line(Space::Plane) => &LINE2,
            Self::Line(Space::Solid) => &LINE3,
            Self::Measure => &[("Name", Carried::Text)],
            Self::Warn | Self::Complain => &[("Message", Carried::Text)],
            Self::Create => &[],
            Self::Animate(_) => &ANIMATION,
            Self::Sound(_) => &SOUND,
            Self::Change(Moved::Number, _) => &CHANGE_NUMBER,
            Self::Change(Moved::Plane, _) => &CHANGE_PLANE,
            Self::Change(Moved::Solid, _) => &CHANGE_SOLID,
            Self::Change(Moved::Color, _) => &CHANGE_COLOR,
            Self::Walk(Space::Plane, _) => &[("Agent", Carried::Object), ("Target", VECTOR2)],
            Self::Walk(Space::Solid, _) => &[("Agent", Carried::Object), ("Target", VECTOR3)],
            Self::Head(_) => &[("Agent", Carried::Object), ("Speed", Carried::Float)],
            Self::ShowValue => &[("Control", Carried::Object), ("Value", Carried::Float)],
            Self::ShowText => &[("Control", Carried::Object), ("Text", Carried::Text)],
            Self::Save => &[("Value", Carried::Record), ("File", Carried::Text)],
            Self::Restore => &[("File", Carried::Text), ("Previous", Carried::Boolean)],
            Self::Delete => &[("File", Carried::Text)],
            Self::Host(Link::Direct) => {
                &[("Port", Carried::Integer), ("Players", Carried::Integer)]
            }
            Self::Host(Link::Web) => &[("Port", Carried::Integer)],
            Self::Join(Link::Direct) => &[("Address", Carried::Text), ("Port", Carried::Integer)],
            Self::Join(Link::Web) => &[("Address", Carried::Text)],
            Self::Leave | Self::Sender | Self::Peer => &[],
            Self::Rules => &[("Node", Carried::Object)],
            Self::Entrust => &[
                ("Node", Carried::Object),
                ("Peer", Carried::Integer),
                ("Children", Carried::Boolean),
            ],
            Self::Selected => &[],
            Self::Rename => &[("From", Carried::Text), ("To", Carried::Text)],
            Self::Report(_) => &[("Asset", Carried::Text), ("Message", Carried::Text)],
            Self::Ability(node) => node.takes(),
        }
    }

    pub const fn gives(self) -> &'static [Part] {
        match self {
            Self::Find => &[("Node", Carried::Object)],
            Self::Spawn => &[("Instance", Carried::Object)],
            Self::Load => &[("Resource", Carried::Object)],
            Self::Create => &[("Object", Carried::Object)],
            Self::Slide(Space::Plane) => &[
                ("Velocity left", VECTOR2),
                ("Touched", Carried::Boolean),
                ("Collisions", Carried::Integer),
            ],
            Self::Slide(Space::Solid) => &[
                ("Velocity left", VECTOR3),
                ("Touched", Carried::Boolean),
                ("Collisions", Carried::Integer),
            ],
            Self::Ray(Space::Plane) => &HIT2,
            Self::Ray(Space::Solid) => &HIT3,
            Self::Overlap(_) => &[
                ("Found", Carried::Boolean),
                ("Count", Carried::Integer),
                ("Objects", Carried::Objects),
            ],
            Self::Head(Space::Plane) => &[("Velocity", VECTOR2), ("Arrived", Carried::Boolean)],
            Self::Head(Space::Solid) => &[("Velocity", VECTOR3), ("Arrived", Carried::Boolean)],
            Self::Restore => &[("Value", Carried::Record), ("Version", Carried::Integer)],
            Self::Delete => &[("Existed", Carried::Boolean)],
            Self::Sender | Self::Peer => &[("Peer", Carried::Integer)],
            Self::Rules => &[("Decides", Carried::Boolean)],
            Self::Selected => &[("Nodes", Carried::Objects)],
            Self::Ability(node) => node.gives(),
            _ => &[],
        }
    }

    /// What an input takes while nothing is connected to it, where that is
    /// not the first value of its type.
    pub const fn default(self, at: u8) -> Option<&'static Literal> {
        match (self, at) {
            (Self::Ray(_) | Self::Overlap(_), 2) => Some(&LAYERS),
            (Self::Ray(_) | Self::Overlap(_), 4) | (Self::Entrust, 2) => Some(&YES),
            (Self::Host(_), 0) | (Self::Join(Link::Direct), 1) => Some(&PORT),
            (Self::Host(Link::Direct), 1) => Some(&PLAYERS),
            (Self::Overlap(_), 1)
            | (Self::Line(_) | Self::Change(..), 3)
            | (Self::Line(Space::Plane), 4)
            | (Self::Animate(_), 2) => Some(&ONE),
            _ => None,
        }
    }
}
