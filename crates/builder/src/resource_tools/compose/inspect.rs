//! Reading the properties of a node once the edits are made: what each holds, what it holds
//! when the scene says nothing, and whether the scene writes it. Nothing is proposed.

use super::super::answer::{bounded, list_within};
use super::super::quote;
use super::{ComposeError, Composition, run};
use crate::json::Json;
use crate::store::StoreError;
use std::sync::atomic::AtomicBool;

/// The most properties one node is read with. A node is not a proposal to be looked over row by
/// row: a skeleton lists several for each of its bones. The answer is bounded in bytes too.
const PROPERTIES: usize = 16_384;

/// What a property takes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ValueKind {
    Bool,
    Int,
    Float,
    Text,
    /// A vector, a rectangle or a colour of this many numbers.
    Numbers(usize),
    /// A list of strings or of names.
    Texts,
    /// A packed array, written as numbers, this many to each item.
    Packed(usize),
    /// A resource of one of these classes, every one that fits named; any when none is.
    Resource(Vec<String>),
    /// A list of resources of one of these classes, named as those of `Resource`.
    Resources(Vec<String>),
    /// A node of one of these classes; any when none is named.
    Node(Vec<String>),
    /// A list of paths to nodes of one of these classes; any when none is named.
    Nodes(Vec<String>),
    /// A kind that is shown and reset, and not typed.
    Other,
}

/// One property a node keeps in its scene.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Property {
    pub name: String,
    pub kind: ValueKind,
    /// The value, as the engine writes it.
    pub value: String,
    /// What it holds when this scene does not write it.
    pub inherited: String,
    /// Whether this scene writes it, over what it would hold.
    pub overridden: bool,
    /// The classes a new resource of the scene's own may be given here.
    pub creatable: Vec<String>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Inspection {
    pub node: String,
    /// The instanced or inherited scene the inherited values come from; without one they are
    /// those the class starts with.
    pub from: Option<String>,
    pub properties: Vec<Property>,
}

fn names(row: &Json, key: &str) -> Result<Vec<String>, StoreError> {
    Ok(bounded(row, key)?
        .split(',')
        .filter(|held| !held.is_empty())
        .map(str::to_owned)
        .collect())
}

fn property(row: &Json) -> Result<Property, StoreError> {
    let malformed = || StoreError::Refused("the answer is not well formed");
    let classes = names(row, "classes")?;
    let kind = match bounded(row, "kind")?.as_str() {
        "bool" => ValueKind::Bool,
        "int" => ValueKind::Int,
        "float" => ValueKind::Float,
        "text" => ValueKind::Text,
        "texts" => ValueKind::Texts,
        "numbers" => ValueKind::Numbers(bounded(row, "count")?.parse().map_err(|_| malformed())?),
        "packed" => ValueKind::Packed(bounded(row, "count")?.parse().map_err(|_| malformed())?),
        "resource" => ValueKind::Resource(classes),
        "resources" => ValueKind::Resources(classes),
        "node" => ValueKind::Node(classes),
        "nodes" => ValueKind::Nodes(classes),
        _ => ValueKind::Other,
    };
    Ok(Property {
        name: bounded(row, "name")?,
        kind,
        value: bounded(row, "value")?,
        inherited: bounded(row, "inherited")?,
        overridden: row
            .get("overridden")
            .and_then(Json::boolean)
            .ok_or_else(malformed)?,
        creatable: names(row, "creatable")?,
    })
}

/// Ask the engine what the properties of `node` are once `request.edits` are made on a copy.
pub fn inspect(
    request: &Composition<'_>,
    node: &str,
    cancel: &AtomicBool,
) -> Result<Inspection, ComposeError> {
    let asked = ["[\"inspect\",", &quote(node), "]"].concat();
    let done = run(request, Some(&asked), cancel)?;
    let from = bounded(&done.held, "from")?;
    let properties = list_within(&done.held, "properties", PROPERTIES)?
        .iter()
        .map(property)
        .collect::<Result<_, _>>()?;
    // What was looked at is still what the project holds.
    done.inputs
        .unchanged(request.project, cancel)
        .map_err(ComposeError::Failed)?;
    Ok(Inspection {
        node: node.to_owned(),
        from: Some(from).filter(|from| !from.is_empty()),
        properties,
    })
}
