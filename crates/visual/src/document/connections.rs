//! The connections of a document that is read: each is admitted as it will be when the document
//! is opened, and the one that cannot be is told by graph, identity, ends and line.

use super::{DocumentData, FormatError, GraphId, Problem, ROOMY_SCHEMA, names};
use crate::graph::{Broken, ImportError, Pin, RING, Ring};
use std::sync::Arc;

/// Refuse `document` for the first connection that is not admitted. Anything else of a graph is
/// told when it is materialized, as before.
pub(super) fn admit(document: &DocumentData, text: &str, schema: u32) -> Result<(), FormatError> {
    let name_of = |id| {
        let graph = document.graphs.iter().find(|graph| graph.id == id);
        graph.map(|graph| &*graph.name)
    };
    let mut nominals = document.symbols.nominals();
    if schema < ROOMY_SCHEMA {
        nominals = Arc::new(nominals.keeping_weak_apart());
    }
    for graph in &document.graphs {
        let resolve = |kind| document.symbols.contract(kind, name_of);
        let Err(error) = graph.data.admit_with(resolve, &nominals) else {
            continue;
        };
        let line = match error {
            ImportError::Connection(broken) => row(text, graph.id, broken.edge),
            // No one connection of a cycle is at fault more than another.
            ImportError::Cycle(_) => 0,
            _ => continue,
        };
        return Err(FormatError::new(line, Problem::Broken(graph.id, error)));
    }
    Ok(())
}

/// The line, from one, of the record of connection `edge` of `graph`; zero when there is none.
fn row(text: &str, graph: GraphId, edge: u64) -> usize {
    let mut inside = false;
    for (at, line) in text.lines().enumerate() {
        let mut words = line.split_whitespace();
        match (words.next(), words.next()) {
            (Some("graph"), Some(id)) if id != "document" => {
                inside = id.parse() == Ok(graph.number());
            }
            (Some("edge"), Some(id)) if inside && id.parse() == Ok(edge) => return at + 1,
            (Some("end"), Some("graph")) => inside = false,
            _ => {}
        }
    }
    0
}

fn end(out: &mut String, (node, pin): (usize, Pin)) {
    out.push_str("node ");
    out.push_str(&node.to_string());
    out.push_str(" pin ");
    if !names::write_pin(pin, out) {
        out.push_str("unknown");
    }
}

fn broken(out: &mut String, held: Broken) {
    out.push_str(", connection ");
    out.push_str(&held.edge.to_string());
    out.push_str(" from ");
    end(out, held.from);
    out.push_str(" to ");
    end(out, held.to);
    out.push_str(": ");
    out.push_str(ImportError::Connection(held).message());
    if let Some(other) = held.other {
        out.push_str(
            &[
                " Connection ",
                &other.to_string(),
                " already holds that pin.",
            ]
            .concat(),
        );
    }
}

fn cycle(out: &mut String, ring: Ring) {
    out.push_str(": ");
    out.push_str(ImportError::Cycle(ring).message());
    out.push_str(" It goes through connections");
    for (at, edge) in ring.edges.iter().take(ring.length).enumerate() {
        out.push_str(if at == 0 { " " } else { ", " });
        out.push_str(&edge.to_string());
    }
    if ring.length > RING {
        out.push_str(&[" and ", &(ring.length - RING).to_string(), " more"].concat());
    }
    out.push('.');
}

impl FormatError {
    /// Which connection was refused, between what and why. Nothing when the reason of the
    /// problem already says all there is. The line is not part of it.
    pub fn told(&self) -> Option<String> {
        let Problem::Broken(graph, error) = self.problem else {
            return None;
        };
        let mut out = ["Graph ", &graph.number().to_string()].concat();
        match error {
            ImportError::Connection(held) => broken(&mut out, held),
            ImportError::Cycle(ring) => cycle(&mut out, ring),
            _ => return None,
        }
        Some(out)
    }
}
