//! The manifests of the extensions of the project, checked before anything is
//! compiled from it.

use super::access::Workspace;
use super::contract::{Code, Refusal};
use std::path::PathBuf;

/// Where the editor keeps what it read of projects.
#[cfg(not(test))]
pub(super) fn state(_: &Workspace) -> Option<PathBuf> {
    let drafts = crate::storage::draft::directory()?;
    drafts.parent().map(std::path::Path::to_path_buf)
}

/// A test says it, and never reads that of the editor.
#[cfg(test)]
pub(super) fn state(workspace: &Workspace) -> Option<PathBuf> {
    match &workspace.toolchain().state {
        Some(state) => Some(state.clone()),
        None => Some(workspace.folder().path().join(".state")),
    }
}

/// Refuse, running nothing of the project, a manifest of an extension that is
/// broken or that was removed since the classes were read.
pub(super) fn manifests(workspace: &Workspace) -> Result<(), Refusal> {
    let Some(state) = state(workspace) else {
        let why = "There is no state folder to check the manifests against";
        return Err(Refusal::new(Code::NotFound, why));
    };
    let store = state.join("build");
    let cancel = &workspace.toolchain().cancel;
    let checked = builder::check_manifests(&store, workspace.folder().path(), cancel);
    checked.map_err(|error| Refusal::new(Code::InvalidManifest, error.to_string()))
}
