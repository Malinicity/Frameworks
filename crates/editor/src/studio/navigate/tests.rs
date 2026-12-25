//! Going back and forth between graphs, and finding things in all of them.

use super::{Hit, Marking, Nav, Place};
use crate::graph::{CameraAction, Direction};
use crate::studio::files::Action;
use crate::studio::{Command, DockTab, GraphTab, MenuKey, Message, Studio};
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

fn at(hit: &Hit) -> Option<(GraphTab, Option<NodeId>)> {
    match hit.place {
        Some(Place::Open { tab, node, .. }) => Some((tab, node)),
        _ => None,
    }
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
            .all(|hit| at(hit).is_some_and(|(tab, node)| tab == second && node.is_some()))
    );
    Ok(())
}

#[test]
fn a_search_finds_a_node_by_the_name_of_a_pin() -> Outcome {
    let (mut studio, first, _, print) = two()?;
    go(&mut studio, Nav::Query(String::from("message")));
    let hits = studio.search_hits();
    assert!(hits.iter().any(|hit| at(hit) == Some((first, Some(print)))));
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
            .any(|hit| at(hit).is_some_and(|(tab, _)| tab.document() == first.document()))
    );
    let active = studio.workspace.active.document();
    assert!(
        hits.iter()
            .any(|hit| at(hit).is_some_and(|(tab, _)| tab.document() == active))
    );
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

/// Add a bookmark called `name` and list them.
fn bookmark(studio: &mut Studio, at: Option<Position>, name: &str) {
    go(studio, Nav::Mark(Marking::Add(at)));
    for action in [Action::Name(String::from(name)), Action::Submit] {
        drop(studio.update(Message::File(action)));
    }
    go(studio, Nav::Marks);
}

#[test]
fn a_bookmark_leads_back_to_its_node_until_it_is_removed() -> Outcome {
    let (mut studio, first, second, print) = two()?;
    studio.select(Some(print));
    bookmark(&mut studio, None, "Says hello");
    drop(studio.update(Message::OpenGraph(second)));
    go(&mut studio, Nav::Reveal(0));
    assert_eq!(
        (studio.workspace.active, studio.selected()),
        (first, Some(print))
    );
    let which = studio.bookmark_at(0).ok_or("no bookmark")?;
    go(&mut studio, Nav::Mark(Marking::Remove(which)));
    assert!(studio.search_hits().is_empty());
    Ok(())
}

#[test]
fn a_bookmark_on_a_place_shows_that_place() -> Outcome {
    let (mut studio, _, second, _) = two()?;
    let at = Position::new(900, -300);
    bookmark(&mut studio, Some(at), "Corner");
    drop(studio.update(Message::OpenGraph(second)));
    go(&mut studio, Nav::Reveal(0));
    let centered = matches!(studio.camera.action, CameraAction::Center(held) if held == at);
    assert!(centered);
    Ok(())
}

#[test]
fn a_shared_bookmark_is_in_the_document_and_its_history() -> Outcome {
    let (mut studio, _, _, print) = two()?;
    studio.select(Some(print));
    bookmark(&mut studio, None, "Says hello");
    let shared = |studio: &Studio| {
        let document = studio.workspace.document();
        document.map_or(0, |held| held.authoring().symbols().settings.marks.len())
    };
    let which = studio.bookmark_at(0).ok_or("no bookmark")?;
    go(&mut studio, Nav::Mark(Marking::Share(which)));
    assert_eq!((shared(&studio), studio.prefs.marks.len()), (1, 0));
    let which = studio.bookmark_at(0).ok_or("no bookmark")?;
    assert!(which.shared);
    drop(studio.update(Message::Undo));
    assert_eq!(shared(&studio), 0);
    Ok(())
}

#[test]
fn the_keyboard_goes_through_the_results_and_shows_one() -> Outcome {
    let (mut studio, first, second, _) = two()?;
    drop(studio.update(Message::Shortcut(Command::Go(super::Go::FindAll))));
    go(&mut studio, Nav::Query(String::from("t")));
    let graphs: Vec<_> = studio.search_hits().iter().map(at).collect();
    let last = graphs.len().checked_sub(1).ok_or("nothing was found")?;
    for _ in 0..last {
        drop(studio.update(Message::MenuKey(MenuKey::Move(Direction::Down))));
    }
    go(&mut studio, Nav::Enter);
    let shown = graphs.last().copied().flatten().ok_or("no place")?;
    assert!([first, second].contains(&shown.0));
    assert_eq!(studio.workspace.active, shown.0);
    assert_eq!(studio.selected(), shown.1);
    Ok(())
}

/// The read of the project answers on its own: whatever its author does by
/// then, it is taken and it dismisses nothing.
#[test]
fn the_read_of_the_project_arrives_like_any_other_answer() -> Outcome {
    use crate::studio::Menu;
    use crate::studio::files::Dialog;
    let (mut studio, ..) = two()?;
    let read = |studio: &Studio, wish| Nav::Read(studio.travel.token, Default::default(), wish);
    studio.menu = Some(Menu::File);
    studio.travel.reading = true;
    let answer = read(&studio, super::Wish::Depends);
    go(&mut studio, answer);
    assert!(!studio.travel.reading);
    assert_eq!(studio.menu, Some(Menu::File));
    studio.files.ask(Dialog::Commands(String::new()));
    studio.travel.reading = true;
    let symbol = visual::graph::SymbolId::new(1);
    let answer = read(&studio, super::Wish::Rename(symbol, String::from("speed")));
    go(&mut studio, answer);
    assert!(!studio.travel.reading);
    // A rename does not take the place of the decision in front.
    assert!(matches!(studio.files.dialog, Some(Dialog::Commands(_))));
    Ok(())
}

#[test]
fn the_browser_lists_the_rules_the_documents_declare() -> Outcome {
    use crate::studio::contents::{Msg, RowMsg};
    use crate::studio::declare::{Act, NewSymbol};
    let (mut studio, ..) = two()?;
    go(&mut studio, Nav::Rules);
    assert!(studio.search_hits().is_empty());
    drop(studio.update(Message::Declare(Act::Create(NewSymbol::Rules))));
    drop(studio.update(Message::Content(Msg::Rows(RowMsg::Add))));
    go(&mut studio, Nav::Rules);
    let labels: Vec<&str> = studio
        .search_hits()
        .iter()
        .map(|hit| hit.label.as_str())
        .collect();
    assert_eq!(labels.len(), 1, "{labels:?}");
    assert!(labels.iter().all(|label| label.starts_with("Change  ")));
    assert_eq!(
        studio.search_title().as_deref(),
        Some("What the game rules declare")
    );
    Ok(())
}
