//! More about why a document is refused than the reason says: what repeats a
//! name, or the graph that is not admitted. Asked only once it was refused.

use super::{DocumentData, GraphId, Problem, decode};
use crate::graph::ImportError;

impl DocumentData {
    /// What of the document `error` is about, in the author's words. Nothing
    /// when the reason already says all there is.
    pub fn about(&self, error: ImportError) -> Option<String> {
        let name_of = |id: GraphId| {
            let graph = self.graphs.iter().find(|graph| graph.id == id);
            graph.map(|graph| &*graph.name)
        };
        if let ImportError::Declarations(_) = error {
            return self.symbols.said_clash(name_of);
        }
        let nominals = self.symbols.nominals();
        let graph = self.graphs.iter().find(|graph| {
            let restored = crate::authoring::session(self, graph, &nominals);
            restored.err() == Some(error)
        })?;
        Some(["graph \"", &graph.name, "\""].concat())
    }
}

/// [`DocumentData::about`], for the text of a document that was not read
/// because its declarations are refused.
pub fn explain(text: &str) -> Option<String> {
    let data = decode::parse(text).ok()?;
    match data.admit_declarations() {
        Err(Problem::Import(error)) => data.about(error),
        _ => None,
    }
}
