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
    /// For a property that names an audio bus: one the game adds when it runs, which no layout
    /// of the project declares.
    Bus(String),
    /// The components of a vector, a rectangle or a colour, in order, or those of every item
    /// of a packed array, one item after another.
    Numbers(Vec<f64>),
    /// The items of a property that holds a list of strings or of names.
    Texts(Vec<String>),
    /// A resource of the project, as a `res://` path, or one the scene holds itself, named by
    /// where it holds it: `node:property`, then `:position` when that property holds a list.
    Resource(String),
    /// The items of a property that holds a list of resources, each named as one of
    /// [`Self::Resource`]; none empties it.
    Resources(Vec<String>),
    /// A new resource of this class, which the scene holds itself.
    New(String),
    /// A node of the scene, by its place, for a node or a path to one.
    Node(String),
    /// The nodes a list of paths to nodes names, each by its place; none empties it.
    Nodes(Vec<String>),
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
            Self::Bus(held) => ("bus", Some(quote(held))),
            Self::Numbers(held) => {
                let held: Vec<String> = held.iter().map(f64::to_string).collect();
                ("numbers", Some(["[", &held.join(","), "]"].concat()))
            }
            Self::Texts(held) => {
                let held: Vec<String> = held.iter().map(|held| quote(held)).collect();
                ("texts", Some(["[", &held.join(","), "]"].concat()))
            }
            Self::Resource(path) => ("resource", Some(quote(path))),
            Self::Resources(paths) => {
                let paths: Vec<String> = paths.iter().map(|held| quote(held)).collect();
                ("resources", Some(["[", &paths.join(","), "]"].concat()))
            }
            Self::New(class) => ("new", Some(quote(class))),
            Self::Node(node) => ("node", Some(quote(node))),
            Self::Nodes(nodes) => {
                let nodes: Vec<String> = nodes.iter().map(|held| quote(held)).collect();
                ("nodes", Some(["[", &nodes.join(","), "]"].concat()))
            }
            Self::Nothing => ("nothing", None),
        };
        match held {
            Some(held) => ["[", &quote(kind), ",", &held, "]"].concat(),
            None => ["[", &quote(kind), "]"].concat(),
        }
    }
}
