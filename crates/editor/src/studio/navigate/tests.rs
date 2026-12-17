//! Going back and forth between graphs, and finding things in all of them.

use super::Nav;
use crate::studio::{Command, DockTab, GraphTab, Message, Studio};
use visual::graph::{Edit, GraphError, Kind, NodeId, Position};

type Outcome = Result<(), Box<dyn std::error::Error>>;

fn ok<T>(result: Result<T, GraphError>) -> Result<T, &'static str> {
    result.map_err(GraphError::message)
}

fn add(studio: &mut Studio, kind: Kind) -> Result<NodeId, GraphError> {
    let id = studio.workspace.place(kind, Position::new(0, 0))?;
    id.ok_or(GraphError::MissingNode)
}

/// One document with two graphs; the first holds a Print node and is active.
fn two() -> Result<(Studio, GraphTab, GraphTab, NodeId), Box<dyn std::error::Error>> {
    let mut studio = ok(Studio::new())?;
    ok(studio.workspace.create())?;
    let first = studio.workspace.active;
    let print = ok(add(&mut studio, Kind::Print))?;
    let created = studio.workspace.create_graph(first.document(), "Other");
    created.map_err(|error| error.message())?;
    let second = studio.workspace.active;
    ok(add(&mut studio, Kind::Delay))?;
    drop(studio.update(Message::OpenGraph(first)));
    studio.travel.clear();
    Ok((studio, first, second, print))
}

fn go(studio: &mut Studio, nav: Nav) {
    drop(studio.update(Message::Nav(nav)));
}

#[test]
fn back_returns_to_the_graph_that_was_left_with_its_selection() -> Outcome {
    let (mut studio, first, second, print) = two()?;
    studio.select(Some(print));
    drop(studio.update(Message::OpenGraph(second)));
    go(&mut studio, Nav::Back);
    assert_eq!(studio.workspace.active, first);
    assert_eq!(studio.selection, [print]);
    Ok(())
}

#[test]
fn forward_undoes_a_step_back() -> Outcome {
    let (mut studio, _, second, _) = two()?;
    drop(studio.update(Message::OpenGraph(second)));
    go(&mut studio, Nav::Back);
    go(&mut studio, Nav::Forward);
    assert_eq!(studio.workspace.active, second);
    Ok(())
}

#[test]
fn going_somewhere_new_drops_what_was_ahead() -> Outcome {
    let (mut studio, _, second, _) = two()?;
    drop(studio.update(Message::OpenGraph(second)));
    go(&mut studio, Nav::Back);
    drop(studio.update(Message::OpenGraph(second)));
    go(&mut studio, Nav::Forward);
    assert_eq!(studio.status, "There is nowhere further to go");
    Ok(())
}

#[test]
fn a_graph_that_no_longer_exists_is_passed_over() -> Outcome {
    let (mut studio, first, second, _) = two()?;
    drop(studio.update(Message::OpenGraph(second)));
    drop(studio.update(Message::OpenGraph(first)));
    let deleted = studio.workspace.delete_graph(second);
    deleted.map_err(|error| error.message())?;
    go(&mut studio, Nav::Back);
    assert_eq!(studio.workspace.active, first);
    Ok(())
}

#[test]
fn a_search_finds_nodes_of_a_graph_that_is_not_in_front() -> Outcome {
    let (mut studio, _, second, _) = two()?;
    go(&mut studio, Nav::Query(String::from("await tim")));
    let hits = studio.search_hits();
    assert_eq!(hits.len(), 1);
    assert!(
        hits.iter()
            .all(|hit| hit.tab == second && hit.node.is_some())
    );
    Ok(())
}

#[test]
fn a_search_finds_a_node_by_the_name_of_a_pin() -> Outcome {
    let (mut studio, first, _, print) = two()?;
    go(&mut studio, Nav::Query(String::from("message")));
    let hits = studio.search_hits();
    assert!(
        hits.iter()
            .any(|hit| hit.tab == first && hit.node == Some(print))
    );
    Ok(())
}

#[test]
fn a_search_covers_every_open_document() -> Outcome {
    let (mut studio, first, _, _) = two()?;
    ok(studio.workspace.create())?;
    ok(add(&mut studio, Kind::Print))?;
    go(&mut studio, Nav::Query(String::from("print")));
    let hits = studio.search_hits();
    assert!(
        hits.iter()
            .any(|hit| hit.tab.document() == first.document())
    );
    let active = studio.workspace.active.document();
    assert!(hits.iter().any(|hit| hit.tab.document() == active));
    Ok(())
}

#[test]
fn a_search_finds_a_comment_frame_by_its_title() -> Outcome {
    let (mut studio, _, _, print) = two()?;
    let rect = ok(visual::graph::FrameRect::new(Position::new(0, 0), 400, 300))?;
    let revision = studio.session().revision();
    let editing = ok(studio.workspace.edit())?;
    ok(editing.add_frame(revision, "Damage maths", rect, &[print]))?;
    go(&mut studio, Nav::Query(String::from("maths")));
    assert_eq!(studio.search_hits().len(), 1);
    Ok(())
}

#[test]
fn taking_a_result_opens_its_graph_and_selects_the_node() -> Outcome {
    let (mut studio, _, second, _) = two()?;
    go(&mut studio, Nav::Query(String::from("await")));
    go(&mut studio, Nav::Reveal(0));
    assert_eq!(studio.workspace.active, second);
    assert_eq!(studio.selection.len(), 1);
    Ok(())
}

#[test]
fn a_result_from_an_older_revision_does_not_select_anything() -> Outcome {
    let (mut studio, _, second, _) = two()?;
    go(&mut studio, Nav::Query(String::from("await")));
    drop(studio.update(Message::OpenGraph(second)));
    let revision = studio.session().revision();
    let node = studio.session().graph().nodes().next();
    let node = node
        .map(|node| node.id())
        .ok_or(GraphError::MissingNode.message())?;
    let editing = ok(studio.workspace.edit())?;
    ok(editing.apply(revision, Edit::Delete(node)))?;
    go(&mut studio, Nav::Reveal(0));
    assert!(studio.selection.is_empty());
    Ok(())
}

#[test]
fn control_shift_f_opens_the_search_over_all_graphs() -> Outcome {
    let (mut studio, ..) = two()?;
    drop(studio.update(Message::Shortcut(Command::Go(super::Go::FindAll))));
    assert_eq!(studio.dock, DockTab::Search);
    Ok(())
}
