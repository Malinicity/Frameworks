//! Graph creation, renaming, duplication and deletion inside one history.

use super::*;
use visual::document::MAX_GRAPHS;
use visual::graph::GraphError;

type Outcome = Result<(), Box<dyn std::error::Error>>;

#[derive(Debug)]
struct Failure(&'static str);

impl std::fmt::Display for Failure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.0)
    }
}

impl std::error::Error for Failure {}

fn graph(error: GraphError) -> Failure {
    Failure(error.message())
}

fn structure(error: StructureError) -> Failure {
    Failure(error.message())
}

fn names(workspace: &Workspace) -> Vec<String> {
    let mut names = Vec::new();
    if let Some(document) = workspace.document() {
        names.extend(document.graphs().map(|(_, name)| name.to_owned()));
    }
    names
}

fn add(workspace: &mut Workspace) -> Result<(), Failure> {
    edit(workspace).map_err(graph)
}

fn nodes(workspace: &Workspace) -> usize {
    workspace.session().graph().nodes().count()
}

fn undo(workspace: &mut Workspace) -> Result<bool, Failure> {
    let revision = workspace.session().revision();
    workspace.undo(revision).map_err(graph)
}

fn redo(workspace: &mut Workspace) -> Result<bool, Failure> {
    let revision = workspace.session().revision();
    workspace.redo(revision).map_err(graph)
}

fn dirty(workspace: &Workspace) -> bool {
    workspace.document().is_some_and(Document::is_dirty)
}

fn empty() -> Result<Workspace, Failure> {
    let mut workspace = Workspace::new().map_err(graph)?;
    workspace.create().map_err(graph)?;
    Ok(workspace)
}

#[test]
fn one_history_orders_structure_and_graph_edits() -> Outcome {
    let mut workspace = empty()?;
    let key = workspace.active.document();
    add(&mut workspace)?;
    workspace.create_graph(key, "Combat").map_err(structure)?;
    let combat = workspace.active;
    add(&mut workspace)?;
    add(&mut workspace)?;
    workspace
        .rename_graph(combat, "Battle")
        .map_err(structure)?;
    assert_eq!(workspace.label(combat), "Battle");
    assert_eq!(nodes(&workspace), 2);

    undo(&mut workspace)?;
    assert_eq!(workspace.label(combat), "Combat");
    undo(&mut workspace)?;
    undo(&mut workspace)?;
    assert_eq!(nodes(&workspace), 0);
    // Undoing the creation removes the graph and its tab.
    assert!(undo(&mut workspace)?);
    assert_eq!(names(&workspace), ["Event Graph"]);
    assert!(!workspace.tabs().contains(&combat));
    assert_eq!(nodes(&workspace), 1);
    undo(&mut workspace)?;
    assert_eq!(nodes(&workspace), 0);
    // Everything is undone, but the identities it spent are persisted content.
    assert!(dirty(&workspace));
    assert!(!workspace.can_undo());

    for _ in 0..5 {
        redo(&mut workspace)?;
    }
    assert!(!workspace.can_redo());
    assert_eq!(names(&workspace), ["Event Graph", "Battle"]);
    assert_eq!(workspace.active, combat);
    assert_eq!(nodes(&workspace), 2);
    Ok(())
}

#[test]
fn undo_brings_forward_the_graph_it_changes() -> Outcome {
    let mut workspace = empty()?;
    let key = workspace.active.document();
    let first = workspace.active;
    add(&mut workspace)?;
    workspace.create_graph(key, "Other").map_err(structure)?;
    let other = workspace.active;
    workspace.open(first);
    add(&mut workspace)?;
    workspace.open(other);
    assert!(undo(&mut workspace)?);
    assert_eq!(workspace.active, first);
    assert_eq!(nodes(&workspace), 1);
    Ok(())
}

#[test]
fn a_new_edit_discards_the_undone_steps_of_the_document() -> Outcome {
    let mut workspace = empty()?;
    let key = workspace.active.document();
    workspace.create_graph(key, "Draft").map_err(structure)?;
    undo(&mut workspace)?;
    assert!(workspace.can_redo());
    add(&mut workspace)?;
    assert!(!workspace.can_redo());
    Ok(())
}

#[test]
fn each_document_keeps_its_own_history() -> Outcome {
    let mut workspace = empty()?;
    let first = workspace.active.document();
    add(&mut workspace)?;
    workspace.create().map_err(graph)?;
    assert!(!workspace.can_undo());
    let second = workspace.active.document();
    workspace.create_graph(second, "Mine").map_err(structure)?;
    workspace.activate(first);
    undo(&mut workspace)?;
    assert_eq!(nodes(&workspace), 0);
    workspace.activate(second);
    assert_eq!(names(&workspace), ["Event Graph", "Mine"]);
    Ok(())
}

#[test]
fn a_duplicate_is_independent_and_carries_no_history() -> Outcome {
    let mut workspace = empty()?;
    add(&mut workspace)?;
    let source = workspace.active;
    workspace.duplicate_graph(source).map_err(structure)?;
    let copy = workspace.active;
    assert_ne!(copy, source);
    assert_eq!(workspace.label(copy), "Event Graph copy");
    assert_eq!(nodes(&workspace), 1);
    assert!(!workspace.session().can_undo());
    add(&mut workspace)?;
    workspace.open(source);
    assert_eq!(nodes(&workspace), 1);
    workspace.duplicate_graph(source).map_err(structure)?;
    assert_eq!(workspace.label(workspace.active), "Event Graph copy 2");
    Ok(())
}

#[test]
fn deletion_is_reversible_with_content_history_and_position() -> Outcome {
    let mut workspace = empty()?;
    let key = workspace.active.document();
    workspace.create_graph(key, "Middle").map_err(structure)?;
    let middle = workspace.active;
    add(&mut workspace)?;
    let revision = workspace.session().revision();
    workspace.create_graph(key, "Last").map_err(structure)?;
    workspace.delete_graph(middle).map_err(structure)?;
    assert_eq!(names(&workspace), ["Event Graph", "Last"]);
    assert!(!workspace.tabs().contains(&middle));

    undo(&mut workspace)?;
    assert_eq!(names(&workspace), ["Event Graph", "Middle", "Last"]);
    assert_eq!(workspace.active, middle);
    assert_eq!(nodes(&workspace), 1);
    // A message captured before the deletion no longer matches the graph.
    assert_eq!(workspace.undo(revision), Err(GraphError::StaleRevision));
    Ok(())
}

#[test]
fn deleting_the_graph_in_front_selects_another_of_the_same_document() -> Outcome {
    let mut workspace = empty()?;
    let key = workspace.active.document();
    let first = workspace.active;
    workspace.create_graph(key, "Front").map_err(structure)?;
    workspace
        .delete_graph(workspace.active)
        .map_err(structure)?;
    assert_eq!(workspace.active, first);
    Ok(())
}

#[test]
fn refused_operations_change_nothing() -> Outcome {
    let mut workspace = empty()?;
    let key = workspace.active.document();
    let only = workspace.active;
    let before = workspace.document().map(Document::version);
    assert_eq!(workspace.delete_graph(only), Err(StructureError::LastGraph));
    assert_eq!(
        workspace.create_graph(key, "event graph"),
        Err(StructureError::NameTaken)
    );
    assert_eq!(
        workspace.create_graph(key, "  padded"),
        Err(StructureError::InvalidName)
    );
    let long = "x".repeat(81);
    assert_eq!(
        workspace.rename_graph(only, &long),
        Err(StructureError::InvalidName)
    );
    assert_eq!(
        workspace.rename_graph(only, "Event Graph"),
        Err(StructureError::Graph(GraphError::NoChange))
    );
    assert_eq!(workspace.document().map(Document::version), before);
    assert!(!workspace.can_undo());
    assert!(!dirty(&workspace));
    Ok(())
}

#[test]
fn a_document_stops_at_the_graph_limit() -> Outcome {
    let mut workspace = empty()?;
    let key = workspace.active.document();
    for number in 1..MAX_GRAPHS {
        let mut name = String::from("Graph ");
        name.push_str(&number.to_string());
        workspace.create_graph(key, &name).map_err(structure)?;
    }
    assert_eq!(
        workspace.create_graph(key, "One too many"),
        Err(StructureError::TooManyGraphs)
    );
    assert_eq!(
        workspace.duplicate_graph(workspace.active),
        Err(StructureError::TooManyGraphs)
    );
    Ok(())
}

#[test]
fn identities_are_not_reused_after_deletion_saving_and_reopening() -> Outcome {
    let mut workspace = empty()?;
    let key = workspace.active.document();
    workspace.create_graph(key, "Doomed").map_err(structure)?;
    let doomed = workspace.active;
    workspace.delete_graph(doomed).map_err(structure)?;
    let data = workspace
        .document()
        .ok_or(Failure("document"))?
        .snapshot()
        .map_err(graph)?;
    assert_eq!(data.next_graph, 2);
    let text = visual::document::encode(&data).map_err(|_| Failure("encode"))?;
    let reopened = visual::document::decode(&text).map_err(|_| Failure("decode"))?;
    let second = workspace
        .adopt(&reopened, String::from("Reopened"), None)
        .map_err(|_| Failure("adopt"))?;
    workspace.create_graph(second, "Fresh").map_err(structure)?;
    assert_eq!(workspace.active, workspace.tab(second, 2));
    Ok(())
}

#[test]
fn a_receipt_for_an_older_structure_leaves_the_document_dirty() -> Outcome {
    let mut workspace = empty()?;
    let key = workspace.active.document();
    add(&mut workspace)?;
    let written = workspace.document().ok_or(Failure("document"))?.version();
    let tab = workspace.active;
    workspace
        .rename_graph(tab, "During the save")
        .map_err(structure)?;
    let document = workspace.get_mut(key).ok_or(Failure("document"))?;
    document.written(&written, binding("raced.fwdoc"));
    assert!(document.is_dirty());
    undo(&mut workspace)?;
    assert!(!dirty(&workspace));
    Ok(())
}

#[test]
fn a_new_branch_releases_the_deltas_it_makes_unreachable() -> Outcome {
    let mut workspace = empty()?;
    let key = workspace.active.document();
    let first = workspace.active;
    add(&mut workspace)?;
    workspace.create_graph(key, "Second").map_err(structure)?;
    let second = workspace.active;
    for _ in 0..3 {
        add(&mut workspace)?;
    }
    for _ in 0..2 {
        undo(&mut workspace)?;
    }
    assert!(workspace.session().can_redo());

    // A branch taken in the other graph.
    workspace.open(first);
    add(&mut workspace)?;
    assert!(!workspace.can_redo());
    workspace.open(second);
    assert_eq!(nodes(&workspace), 1);
    assert!(!workspace.session().can_redo());

    // A structural branch releases them as well.
    workspace.open(first);
    undo(&mut workspace)?;
    workspace.open(first);
    workspace
        .rename_graph(second, "Renamed")
        .map_err(structure)?;
    assert!(!workspace.session().can_redo());
    Ok(())
}
