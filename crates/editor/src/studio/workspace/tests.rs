use super::*;
use crate::storage::Base;
use visual::graph::{Edit, Kind, Position};

fn edit(workspace: &mut Workspace) -> Result<(), GraphError> {
    let session = workspace.session_mut();
    session
        .apply(
            session.revision(),
            Edit::Add(Kind::Health, Position::new(0, 0)),
        )
        .map(|_| ())
}

fn binding(name: &str) -> Binding {
    Binding {
        path: std::path::PathBuf::from(name),
        base: Base::of(name.as_bytes()),
    }
}

#[test]
fn sample_graphs_are_independent() -> Result<(), GraphError> {
    let mut workspace = Workspace::new()?;
    assert_eq!(workspace.session().graph().nodes().count(), 7);
    assert_eq!(workspace.session().graph().edges().count(), 8);
    assert_eq!(workspace.session().graph().frames().count(), 1);
    assert!(workspace.is_pristine_sample());
    workspace.open(workspace.tab(0, 1));
    assert_eq!(workspace.session().graph().nodes().count(), 2);
    workspace.open(workspace.tab(0, 2));
    assert_eq!(workspace.session().graph().nodes().count(), 1);
    workspace.close(workspace.tab(0, 0));
    assert_eq!(workspace.tabs().len(), 2);
    Ok(())
}

#[test]
fn dirty_follows_content_through_undo_and_redo() -> Result<(), GraphError> {
    let mut workspace = Workspace::new()?;
    let dirty = |workspace: &Workspace| workspace.document().is_some_and(Document::is_dirty);
    assert!(!dirty(&workspace));
    edit(&mut workspace)?;
    assert!(dirty(&workspace));
    let revision = workspace.session().revision();
    workspace.session_mut().undo(revision)?;
    assert!(!dirty(&workspace));
    let revision = workspace.session().revision();
    workspace.session_mut().redo(revision)?;
    assert!(dirty(&workspace));
    Ok(())
}

#[test]
fn a_receipt_cleans_only_the_snapshot_that_was_written() -> Result<(), GraphError> {
    let mut workspace = Workspace::new()?;
    edit(&mut workspace)?;
    let tokens = workspace
        .get(0)
        .map(Document::tokens)
        .ok_or(GraphError::Exhausted)?;
    edit(&mut workspace)?;
    let document = workspace.get_mut(0).ok_or(GraphError::Exhausted)?;
    document.written(&tokens, binding("late.fwdoc"));
    assert!(document.is_dirty());
    assert_eq!(document.name(), "late");
    let revision = workspace.session().revision();
    workspace.session_mut().undo(revision)?;
    assert!(!workspace.document().is_some_and(Document::is_dirty));
    Ok(())
}

#[test]
fn documents_have_independent_identity_history_and_tabs() -> Result<(), GraphError> {
    let mut workspace = Workspace::new()?;
    let sample = workspace.active;
    workspace.create()?;
    let untitled = workspace.active;
    assert_ne!(sample.document(), untitled.document());
    assert_ne!(
        workspace.get(sample.document()).map(Document::id),
        workspace.get(untitled.document()).map(Document::id)
    );
    edit(&mut workspace)?;
    assert!(
        !workspace
            .get(sample.document())
            .is_some_and(Document::is_dirty)
    );
    workspace.open(sample);
    assert!(!workspace.session().can_undo());
    assert_eq!(workspace.next_open(false), untitled);
    workspace.remove(untitled.document())?;
    assert_eq!(workspace.active, sample);
    workspace.open(untitled);
    assert_eq!(workspace.active, sample);
    Ok(())
}

#[test]
fn closing_the_last_document_leaves_a_new_one_with_a_new_key() -> Result<(), GraphError> {
    let mut workspace = Workspace::new()?;
    workspace.remove(0)?;
    assert_eq!(workspace.documents().len(), 1);
    assert_ne!(workspace.active.document(), 0);
    assert_eq!(workspace.session().graph().nodes().count(), 0);
    assert_eq!(workspace.remove(0), Err(GraphError::StaleRevision));
    Ok(())
}

#[test]
fn a_failed_adoption_changes_nothing() -> Result<(), GraphError> {
    let mut workspace = Workspace::new()?;
    let mut data = workspace
        .document()
        .map(Document::snapshot)
        .ok_or(GraphError::Exhausted)??;
    if let Some(graph) = data.graphs.last_mut() {
        graph.data.counters.nodes = 0;
    }
    let active = workspace.active;
    assert!(
        workspace
            .adopt(&data, String::from("broken"), None)
            .is_err()
    );
    assert_eq!(workspace.documents().len(), 1);
    assert_eq!(workspace.active, active);
    assert_eq!(workspace.tabs().len(), 1);
    Ok(())
}
