//! Selections derived from the current one.

use super::{Combine, Reach};
use crate::studio::{Message, RightTab, Studio};
use visual::graph::{Edit, Endpoint, GraphError, Kind, NodeId, Pin, Position};

type Outcome = Result<(), GraphError>;

/// Three nodes in a line of execution and one on its own.
fn line() -> Result<(Studio, [NodeId; 4]), GraphError> {
    let mut studio = Studio::new()?;
    studio.workspace.create()?;
    let mut add = |kind, x| {
        let revision = studio.session().revision();
        let editing = studio.workspace.edit()?;
        let id = editing.apply(revision, Edit::Add(kind, Position::new(x, 0)))?;
        id.ok_or(GraphError::MissingNode)
    };
    let nodes = [
        add(Kind::Damage, 0)?,
        add(Kind::Death, 300)?,
        add(Kind::Death, 600)?,
        add(Kind::Health, 900)?,
    ];
    let [first, second, third, _] = nodes;
    for (from, to) in [(first, second), (second, third)] {
        let revision = studio.session().revision();
        let editing = studio.workspace.edit()?;
        let from = Endpoint {
            node: from,
            pin: Pin::Next,
        };
        let to = Endpoint {
            node: to,
            pin: Pin::Enter,
        };
        editing.apply(revision, Edit::Connect(from, to))?;
    }
    studio.select(None);
    Ok((studio, nodes))
}

fn derived(chosen: usize, reach: Reach) -> Result<Vec<NodeId>, GraphError> {
    let (mut studio, nodes) = line()?;
    studio.select(nodes.get(chosen).copied());
    drop(studio.update(Message::SelectLinked(reach)));
    Ok(studio.selection)
}

#[test]
fn upstream_adds_everything_that_leads_here() -> Outcome {
    let (_, [first, second, third, _]) = line()?;
    assert_eq!(derived(2, Reach::Upstream)?, [first, second, third]);
    Ok(())
}

#[test]
fn downstream_adds_everything_this_leads_to() -> Outcome {
    let (_, [_, second, third, _]) = line()?;
    assert_eq!(derived(1, Reach::Downstream)?, [second, third]);
    Ok(())
}

#[test]
fn inverting_selects_exactly_the_rest() -> Outcome {
    let (_, [first, _, third, alone]) = line()?;
    assert_eq!(derived(1, Reach::Invert)?, [first, third, alone]);
    Ok(())
}

#[test]
fn adding_a_node_that_is_selected_keeps_it() -> Outcome {
    let (mut studio, [first, second, ..]) = line()?;
    studio.select(Some(first));
    studio.select_nodes(&[first, second], Combine::Add);
    assert_eq!(studio.selection, [first, second]);
    Ok(())
}

#[test]
fn removing_leaves_what_was_not_named() -> Outcome {
    let (mut studio, [first, second, third, _]) = line()?;
    studio.select_all();
    studio.select_nodes(&[second, third], Combine::Remove);
    assert!(studio.selection.contains(&first));
    assert!(!studio.selection.contains(&second) && !studio.selection.contains(&third));
    Ok(())
}

#[test]
fn the_side_panel_begins_again_only_when_it_shows_another_thing() -> Outcome {
    let (mut studio, [first, second, ..]) = line()?;
    studio.select(Some(first));
    let node = studio.beside();
    studio.select(Some(first));
    assert!(node == studio.beside());
    studio.select(Some(second));
    assert!(node != studio.beside());
    // A node added from the Palette does not move the Palette.
    studio.right = RightTab::Palette;
    let palette = studio.beside();
    studio.select(Some(first));
    assert!(palette == studio.beside());
    Ok(())
}

#[test]
fn only_what_is_related_to_the_selection_is_shown_in_full() -> Outcome {
    let (mut studio, [first, second, third, alone]) = line()?;
    assert_eq!(studio.related_nodes(), None);
    drop(studio.update(Message::Nav(crate::studio::navigate::Nav::Isolate)));
    // Nothing chosen: there is nothing to relate the rest to.
    assert_eq!(studio.related_nodes(), None);
    studio.select(Some(second));
    assert_eq!(studio.related_nodes(), Some(vec![first, second, third]));
    studio.select(Some(alone));
    assert_eq!(studio.related_nodes(), Some(vec![alone]));
    drop(studio.update(Message::Nav(crate::studio::navigate::Nav::Isolate)));
    assert_eq!(studio.related_nodes(), None);
    Ok(())
}

mod keyboard;
