//! The Palette's entries for a session without a window: the stored catalog,
//! read without starting an engine, and the same picks.

pub(crate) use super::pick::{Deed, Pick, Seen};
use super::{Reading, Shared, pick};
use std::path::Path;
use std::sync::atomic::AtomicBool;
use visual::catalog::Catalog;

/// The stored catalog of an engine, with the classes last read of a project.
pub(crate) struct Offers {
    shared: Shared,
    project: bool,
}

impl Offers {
    /// What is stored under `root`; `None` when no engine was ever asked. The
    /// classes named in `ours` are of documents and are not offered twice.
    pub(crate) fn stored(
        root: &Path,
        project: &Path,
        ours: &[String],
        cancel: &AtomicBool,
    ) -> Option<Self> {
        let engine = builder::last_stored(root, cancel)?.catalog;
        let own = builder::last_stored_classes(root, (project, ours), cancel);
        let project = own.is_some();
        let catalog = match own {
            Some(own) => engine.joined(&own),
            None => engine,
        };
        let shared = Shared::new(catalog, false, Reading::Alone);
        Some(Self { shared, project })
    }

    pub(crate) fn catalog(&self) -> &Catalog {
        self.shared.catalog()
    }

    /// Whether the classes of the project's extensions are among them.
    pub(crate) const fn holds_project(&self) -> bool {
        self.project
    }

    /// What the Palette shows for `text`.
    pub(crate) fn search(&self, seen: &Seen<'_>, text: &str) -> Vec<Pick> {
        pick::picks(&self.shared.0, seen, text)
    }

    /// Every entry of the class `name`.
    pub(crate) fn of_owner(&self, seen: &Seen<'_>, name: &str) -> Option<Vec<Pick>> {
        pick::of_owner(&self.shared.0, seen, name)
    }
}
