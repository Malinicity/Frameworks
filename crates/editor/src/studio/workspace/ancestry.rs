//! The content a document and its file last had in common, which is what a
//! merge of outside changes is worked out against.

use super::Version;
use crate::storage::Base;
use std::sync::Arc;
use visual::authoring::Authoring;
use visual::document::DocumentData;

#[derive(Default)]
pub(super) struct Ancestry {
    /// The content as it was opened or last published, if that is known.
    published: Option<Arc<DocumentData>>,
    /// A merge that has not been published yet.
    merged: Option<Merged>,
}

struct Merged {
    /// The history step that is the merge. While it is undone, the file's
    /// newer content has not been taken in.
    change: u64,
    base: Base,
}

impl Ancestry {
    pub(super) fn opened(content: &DocumentData) -> Self {
        Self {
            published: Some(Arc::new(content.clone())),
            merged: None,
        }
    }

    /// Note a publication of `version`. Its content is known only while the
    /// document still holds it.
    pub(super) fn published(&mut self, authoring: &Authoring, version: &Version) {
        self.merged = None;
        self.published = if authoring.is_at(version) {
            authoring.snapshot().ok().map(Arc::new)
        } else {
            None
        };
    }

    pub(super) fn merged(&mut self, change: u64, base: Base) {
        self.merged = Some(Merged { change, base });
    }

    fn current(&self, authoring: &Authoring) -> Option<&Merged> {
        let merged = self.merged.as_ref()?;
        authoring.includes(merged.change).then_some(merged)
    }

    /// The common content, unless a merge has moved past it and is not saved:
    /// the file then numbers its new declarations differently than the document.
    pub(super) fn content(&self, authoring: &Authoring) -> Option<&DocumentData> {
        match self.current(authoring) {
            Some(_) => None,
            None => self.published.as_deref(),
        }
    }

    /// The file content that the document has taken in, if a merge moved it
    /// past what the binding records.
    pub(super) fn base(&self, authoring: &Authoring) -> Option<Base> {
        Some(self.current(authoring)?.base)
    }
}
