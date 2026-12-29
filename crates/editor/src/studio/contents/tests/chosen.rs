//! The chosen state across changes, and what a broken reference leaves.

use super::super::TreeMsg;
use super::trees::{names, set, state, states, tree};
use crate::studio::declare::{Act, NewSymbol};
use crate::studio::{Message, Studio};
use visual::graph::GraphError;
use visual::semantic::{REMOVED, TreeField};

/// A tree of Root, Idle and Move, with nothing but that chosen.
fn three() -> Result<Studio, GraphError> {
    let mut studio = Studio::new()?;
    studio.workspace.create()?;
    drop(studio.update(Message::Declare(Act::Create(NewSymbol::StateTree))));
    for name in ["Idle", "Move"] {
        tree(&mut studio, TreeMsg::Open(0));
        tree(&mut studio, TreeMsg::AddState);
        set(&mut studio, TreeField::Name, name);
    }
    Ok(studio)
}

fn chosen(studio: &Studio) -> Result<&str, GraphError> {
    Ok(&state(studio, studio.contents.tree.open)?.name)
}

#[test]
fn the_chosen_state_follows_it_through_undo_and_redo_of_a_reorder() -> Result<(), GraphError> {
    let mut studio = three()?;
    tree(&mut studio, TreeMsg::Shift(true));
    assert_eq!(names(&studio)?, ["Root", "Move", "Idle"]);
    drop(studio.update(Message::Undo));
    assert_eq!(chosen(&studio)?, "Move");
    drop(studio.update(Message::Redo));
    assert_eq!(chosen(&studio)?, "Move");
    Ok(())
}

#[test]
fn the_chosen_state_follows_it_through_undo_and_redo_of_a_delete() -> Result<(), GraphError> {
    let mut studio = three()?;
    tree(&mut studio, TreeMsg::Open(1));
    tree(&mut studio, TreeMsg::Remove);
    tree(&mut studio, TreeMsg::Open(1));
    drop(studio.update(Message::Undo));
    assert_eq!(names(&studio)?, ["Root", "Idle", "Move"]);
    assert_eq!(chosen(&studio)?, "Move");
    drop(studio.update(Message::Redo));
    assert_eq!(chosen(&studio)?, "Move");
    Ok(())
}

#[test]
fn a_chosen_state_that_is_undone_away_leaves_the_root_chosen() -> Result<(), GraphError> {
    let mut studio = three()?;
    tree(&mut studio, TreeMsg::Open(1));
    // Under Idle, so it takes the place Move had.
    tree(&mut studio, TreeMsg::AddState);
    assert_eq!(studio.contents.tree.open, 2);
    drop(studio.update(Message::Undo));
    assert_eq!(states(&studio)?.len(), 3);
    assert_eq!(chosen(&studio)?, "Root");
    Ok(())
}

#[test]
fn a_removed_target_and_variable_are_chosen_again_from_the_panel() -> Result<(), GraphError> {
    let mut studio = three()?;
    tree(&mut studio, TreeMsg::AddVariable);
    tree(&mut studio, TreeMsg::AddRule);
    tree(&mut studio, TreeMsg::To(0, 1));
    tree(&mut studio, TreeMsg::PickNeeds(Some(0)));
    tree(&mut studio, TreeMsg::AddWrite(0));
    tree(&mut studio, TreeMsg::Open(1));
    tree(&mut studio, TreeMsg::Remove);
    tree(&mut studio, TreeMsg::RemoveVariable(0));
    tree(&mut studio, TreeMsg::Open(1));
    let held = state(&studio, 1)?;
    assert!(held.lost_target() && held.lost_variable());
    // How it writes can change while what it writes is still to be chosen.
    tree(&mut studio, TreeMsg::PickWrite(0, REMOVED, true));
    assert!(studio.declarations.error.is_none());

    tree(&mut studio, TreeMsg::To(0, 0));
    tree(&mut studio, TreeMsg::AddVariable);
    tree(&mut studio, TreeMsg::PickNeeds(Some(0)));
    tree(&mut studio, TreeMsg::PickWrite(0, 0, true));
    let held = state(&studio, 1)?;
    assert!(!held.lost_target() && !held.lost_variable());
    Ok(())
}

#[test]
fn a_variable_is_declared_needed_and_written_from_the_panel() -> Result<(), GraphError> {
    use super::super::TreeMsg;
    use visual::semantic::{TreeField, TreeTask, TreeValue, VariablePart};
    let mut studio = Studio::new()?;
    studio.workspace.create()?;
    drop(studio.update(Message::Declare(Act::Create(NewSymbol::StateTree))));
    drop(studio.update(Message::Search(String::new())));
    let variables = |studio: &Studio| {
        let held = studio.content().and_then(|held| held.state_tree());
        held.map(|held| held.variables.clone())
            .ok_or(GraphError::Unresolved)
    };
    tree(&mut studio, TreeMsg::AddVariable);
    tree(&mut studio, TreeMsg::PickKind(0, "whole"));
    for (part, text) in [(VariablePart::Name, "tries"), (VariablePart::Start, "1.5")] {
        tree(&mut studio, TreeMsg::TypeVariable(0, part, text.into()));
        tree(&mut studio, TreeMsg::CommitVariable(0, part));
    }
    // A whole number takes no fraction: the text stays, beside the reason.
    assert!(studio.declarations.error.is_some());
    let held = variables(&studio)?;
    let held = held.first().ok_or(GraphError::Unresolved)?;
    assert_eq!(
        (&*held.name, held.start.clone()),
        ("tries", TreeValue::Whole(0))
    );

    tree(&mut studio, TreeMsg::PickNeeds(Some(0)));
    set(&mut studio, TreeField::Needs, "3");
    tree(&mut studio, TreeMsg::AddWrite(0));
    tree(&mut studio, TreeMsg::PickWrite(0, 0, true));
    set(&mut studio, TreeField::Written(0), "2");
    let root = state(&studio, 0)?;
    assert_eq!(root.shown(TreeField::Needs), "3");
    assert_eq!(root.shown(TreeField::Written(0)), "2");

    // What needed and wrote it stays, and says that it is gone.
    let used = |studio: &Studio| {
        let root = state(studio, 0)?;
        let written = root.tasks.iter().map(|task| match task {
            TreeTask::Write { variable, .. } => Some(*variable),
            _ => None,
        });
        let needs = root.needs.map(|need| need.variable);
        Ok::<_, GraphError>((needs, written.collect::<Vec<_>>()))
    };
    tree(&mut studio, TreeMsg::RemoveVariable(0));
    assert_eq!(used(&studio)?, (Some(REMOVED), vec![Some(REMOVED)]));
    drop(studio.update(Message::Undo));
    assert_eq!(variables(&studio)?.len(), 1);
    assert_eq!(used(&studio)?, (Some(0), vec![Some(0)]));
    Ok(())
}
