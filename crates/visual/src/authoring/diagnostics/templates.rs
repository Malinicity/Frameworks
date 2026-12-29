//! The template of Format Text, when the document itself says what it is.

use crate::graph::{Graph, Kind, Literal, Node, Pin, Several, lacks_text};

/// Whether `node` is given a template that names a text it has no input for.
pub(super) fn unfilled(content: &Graph, node: &Node) -> bool {
    let Kind::Several(Several::Text(count)) = node.kind() else {
        return false;
    };
    written(content, node).is_some_and(|template| lacks_text(template, count))
}

/// The template, when it is written on the node or comes from a literal. One
/// that is only known while the game runs is none.
fn written<'a>(content: &'a Graph, node: &'a Node) -> Option<&'a str> {
    let value = match node.incoming_from(Pin::Value) {
        None => node.given(Pin::Value),
        Some(mut from) => {
            let mut source = content.node(from.node)?;
            // A chain of reroutes is no longer than the graph.
            for _ in content.nodes() {
                if !matches!(source.kind(), Kind::Reroute | Kind::Relay(Some(_))) {
                    break;
                }
                from = source.incoming_from(Pin::In)?;
                source = content.node(from.node)?;
            }
            source.literal()
        }
    };
    match value? {
        Literal::Text(text) => Some(text),
        _ => None,
    }
}
