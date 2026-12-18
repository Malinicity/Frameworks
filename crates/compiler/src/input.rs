//! The immutable closure of documents one compilation reads.
//!
//! Capturing an input is the admission step: it follows every import to the
//! document that declares it, runs the authoring analysis over each document
//! with exactly those documents available, and refuses anything the analysis
//! reports as an error, and every import that is missing or stale. Nothing is
//! executed, and the documents are only read.

use crate::origin::Origin;
use crate::refusal::{Reason, Refusal};
use visual::authoring::{Authoring, Code, Severity};
use visual::document::DocumentId;

/// Documents one compilation may hold, the main one included.
pub const MAX_DOCUMENTS: usize = 16;

pub struct Input<'a> {
    main: &'a Authoring,
    /// The documents `main` depends on, in ascending identity order so that
    /// the compilation does not depend on the order imports were declared.
    dependencies: Vec<&'a Authoring>,
}

impl<'a> Input<'a> {
    /// The documents `main` needs, supplied by `open`, admitted as a whole.
    pub fn capture(
        main: &'a Authoring,
        open: impl Fn(DocumentId) -> Option<&'a Authoring>,
    ) -> Result<Self, Refusal> {
        let mut dependencies: Vec<&'a Authoring> = Vec::new();
        let mut pending = vec![main];
        while let Some(current) = pending.pop() {
            for import in &current.symbols().imports {
                let id = import.document;
                let known = id == main.id() || dependencies.iter().any(|held| held.id() == id);
                if known {
                    continue;
                }
                let Some(found) = open(id) else {
                    return Err(Refusal::at(
                        Reason::MissingDocument,
                        Origin::glue(current.id(), "import"),
                    ));
                };
                if dependencies.len() + 1 == MAX_DOCUMENTS {
                    return Err(Refusal::new(Reason::TooLarge));
                }
                dependencies.push(found);
                pending.push(found);
            }
        }
        dependencies.sort_by_key(|document| document.id().number());
        let input = Self { main, dependencies };
        input.admit(&open)?;
        Ok(input)
    }

    fn admit(&self, open: &impl Fn(DocumentId) -> Option<&'a Authoring>) -> Result<(), Refusal> {
        for document in self.documents() {
            for found in document.diagnostics_with(open) {
                let stale = found.code == Code::StaleImport;
                if found.code.severity() != Severity::Error && !stale {
                    continue;
                }
                let origin = match found.node {
                    Some(node) => Origin::node(document.id(), found.graph, node, &[]),
                    None => Origin::glue(document.id(), "finding"),
                };
                let reason = if stale {
                    Reason::StaleInterface
                } else {
                    Reason::Finding(found.code)
                };
                return Err(Refusal::at(reason, origin));
            }
        }
        Ok(())
    }

    pub const fn main(&self) -> &'a Authoring {
        self.main
    }

    /// The main document, then its dependencies.
    pub fn documents(&self) -> impl Iterator<Item = &'a Authoring> + '_ {
        std::iter::once(self.main).chain(self.dependencies.iter().copied())
    }

    pub fn document(&self, id: DocumentId) -> Option<&'a Authoring> {
        self.documents().find(|document| document.id() == id)
    }
}
