//! The value an edit gives a property. The engine holds it to the type the node declares.

use super::super::quote;

/// A typed value of a property.
#[derive(Clone, Debug, PartialEq)]
pub enum PropertyValue {
    Bool(bool),
    Int(i64),
    Float(f64),
    /// For a property that holds a string or a name.
    Text(String),
    /// The components of a vector, a rectangle or a colour, in order.
    Numbers(Vec<f64>),
    /// A resource of the project, as a `res://` path.
    Resource(String),
    /// A node of the scene, by its place, for a node or a path to one.
    Node(String),
    /// No resource and no node.
    Nothing,
}

impl PropertyValue {
    pub(super) fn finite(&self) -> bool {
        match self {
            Self::Float(held) => held.is_finite(),
            Self::Numbers(held) => held.iter().all(|held| held.is_finite()),
            _ => true,
        }
    }

    /// The value as the engine is told it: its kind, then what it holds.
    pub(super) fn written(&self) -> String {
        let (kind, held) = match self {
            Self::Bool(held) => ("bool", Some(quote(&held.to_string()))),
            // As text, since the engine reads every number of JSON as a real one.
            Self::Int(held) => ("int", Some(quote(&held.to_string()))),
            Self::Float(held) => ("float", Some(quote(&held.to_string()))),
            Self::Text(held) => ("text", Some(quote(held))),
            Self::Numbers(held) => {
                let held: Vec<String> = held.iter().map(f64::to_string).collect();
                ("numbers", Some(["[", &held.join(","), "]"].concat()))
            }
            Self::Resource(path) => ("resource", Some(quote(path))),
            Self::Node(node) => ("node", Some(quote(node))),
            Self::Nothing => ("nothing", None),
        };
        match held {
            Some(held) => ["[", &quote(kind), ",", &held, "]"].concat(),
            None => ["[", &quote(kind), "]"].concat(),
        }
    }
}
