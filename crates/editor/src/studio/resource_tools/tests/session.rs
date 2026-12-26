//! One sitting in Resource Tools: apply, undo, redo and import again, and the
//! dialog opened again on the same project. No step asks for trust or for a folder.

use super::{Desk, Outcome, change, moved};
use crate::storage::tests::Scratch;
use crate::studio::Studio;
use crate::studio::assets::NO_PROJECT;
use crate::studio::build::tests::gates::tooled;
use crate::studio::files::Dialog;
use crate::studio::resource_tools::apply::Direction;
use crate::studio::resource_tools::{Msg, STALE, Stage, Ticket};
use crate::studio::trust::SAFE_MODE;
use std::fs;
use std::sync::Arc;

/// A trusted project with an engine, which is a file that runs nothing.
pub(super) fn ready() -> Result<Desk, Box<dyn std::error::Error>> {
    let mut desk = Desk::new()?;
    desk.studio.build.store = Some(desk.scratch.file("state").join("builds"));
    let engine = desk.scratch.file("engine.exe");
    fs::write(&engine, "not a program")?;
    desk.studio.prefs.engine = Some(engine);
    desk.studio.allow_project()?;
    Ok(desk)
}

/// The write awaited, by its operation.
fn awaited(studio: &Studio) -> Result<u64, &'static str> {
    assert!(studio.resources.busy);
    let held = studio.pending_batch.as_ref().ok_or("nothing is written")?;
    Ok(held.operation)
}

/// The dialog is still the only one: no question of trust and no other has
/// taken its place.
fn alone(studio: &Studio) {
    assert!(matches!(
        studio.files.dialog,
        Some(Dialog::ResourceTools(_))
    ));
}

fn direction(studio: &Studio) -> Option<Direction> {
    let held = studio.pending_batch.as_ref()?.batch.as_ref()?;
    Some(held.1)
}

fn ticket(desk: &Desk, open: u64, generation: u64) -> Result<Ticket, &'static str> {
    Ok(Ticket {
        operation: 90,
        open,
        revision: 0,
        generation,
        epoch: desk.studio.build.epoch,
        project: desk.project()?,
    })
}

#[test]
fn a_proposal_is_applied_once_and_then_undone_and_redone() -> Outcome {
    let mut desk = ready()?;
    let store = desk.scratch.file("store");
    let number = tooled(&mut desk.studio, desk.scratch.path(), &store)?;
    let open = desk.open()?;
    let asked = ticket(&desk, open, number)?;
    let form = desk.studio.resource_form().ok_or("closed")?;
    form.stage = Stage::Proposed(Arc::default(), asked);

    desk.say(Msg::Apply);
    let first = awaited(&desk.studio)?;
    assert_eq!(direction(&desk.studio), Some(Direction::Forward));
    // The same button again, while the write is awaited and after it.
    desk.say(Msg::Apply);
    assert_eq!(awaited(&desk.studio)?, first);
    desk.say(Msg::Applied(first, Ok(()), Ok(())));
    desk.say(Msg::Apply);
    desk.say(Msg::Applied(first, Ok(()), Ok(())));
    assert!(!desk.studio.resources.busy && desk.studio.pending_batch.is_none());
    assert_eq!(desk.studio.resources.done.len(), 1);
    alone(&desk.studio);
    // The dialog keeps its answer over the reading that follows a write.
    desk.read(open)?;
    let form = desk.studio.resource_form().ok_or("closed")?;
    assert!(matches!(form.stage, Stage::Applied) && form.note.is_some());

    for (msg, expected, undoable) in [
        (Msg::Undo, Direction::Undo, false),
        (Msg::Redo, Direction::Redo, true),
    ] {
        desk.say(msg);
        let operation = awaited(&desk.studio)?;
        assert_eq!(direction(&desk.studio), Some(expected));
        desk.say(Msg::Applied(operation, Ok(()), Ok(())));
        assert_eq!(desk.studio.resources.can_undo(), undoable);
        assert_eq!(desk.studio.resources.can_redo(), !undoable);
        alone(&desk.studio);
    }
    Ok(())
}

#[test]
fn an_import_that_failed_is_tried_again_until_it_is_done() -> Outcome {
    let mut desk = ready()?;
    desk.open()?;
    desk.writing(1, Some(moved()))?;
    desk.say(Msg::Applied(1, Ok(()), Err(String::from("no engine"))));
    assert!(desk.studio.import_pending());

    desk.say(Msg::Import);
    let first = awaited(&desk.studio)?;
    desk.say(Msg::Import);
    assert_eq!(awaited(&desk.studio)?, first);
    desk.say(Msg::Applied(first, Ok(()), Err(String::from("still none"))));
    assert!(desk.studio.import_pending() && !desk.studio.resources.busy);
    alone(&desk.studio);

    desk.say(Msg::Import);
    let second = awaited(&desk.studio)?;
    assert_ne!(first, second);
    desk.say(Msg::Applied(second, Ok(()), Ok(())));
    assert!(!desk.studio.import_pending());
    // Importing again is no change of its own to undo.
    assert_eq!(desk.studio.resources.done.len(), 1);
    desk.say(Msg::Import);
    assert!(!desk.studio.resources.busy);
    alone(&desk.studio);
    Ok(())
}

#[test]
fn the_same_project_opened_again_takes_nothing_of_the_earlier_opening() -> Outcome {
    let mut desk = ready()?;
    let store = desk.scratch.file("store");
    let number = tooled(&mut desk.studio, desk.scratch.path(), &store)?;
    let first = desk.open()?;
    let old = ticket(&desk, first, number)?;
    desk.studio.files.dialog = None;
    let second = desk.open()?;
    assert_ne!(first, second);

    // What was asked before answers nothing, even a request of the same number.
    desk.studio.resource_form().ok_or("closed")?.stage = Stage::Running(90);
    desk.say(Msg::Previewed(old.clone(), Ok(Arc::default())));
    let form = desk.studio.resource_form().ok_or("closed")?;
    assert!(matches!(form.stage, Stage::Running(90)) && form.note.is_none());

    form.stage = Stage::Proposed(Arc::default(), old);
    desk.say(Msg::Apply);
    assert!(!desk.studio.resources.busy && desk.studio.pending_batch.is_none());
    let form = desk.studio.resource_form().ok_or("closed")?;
    assert_eq!(form.note.as_deref(), Some(STALE));

    // The same build and project are accepted under the opening on screen.
    let current = ticket(&desk, second, number)?;
    let form = desk.studio.resource_form().ok_or("closed")?;
    form.stage = Stage::Running(90);
    desk.say(Msg::Previewed(current, Ok(Arc::default())));
    let form = desk.studio.resource_form().ok_or("closed")?;
    assert!(matches!(form.stage, Stage::Proposed(..)));
    Ok(())
}

#[test]
fn another_project_has_nothing_to_undo_of_the_earlier_one() -> Outcome {
    let mut desk = ready()?;
    desk.open()?;
    desk.writing(1, Some(moved()))?;
    desk.say(Msg::Applied(1, Ok(()), Ok(())));
    assert!(desk.studio.resources.can_undo());

    let other = Scratch::new()?;
    fs::write(other.file("project.godot"), "config_version=5\n")?;
    desk.studio.files.dialog = None;
    desk.studio.choose_project(Some(other.path().to_path_buf()));
    desk.studio.allow_project()?;
    desk.open()?;
    desk.say(Msg::Undo);
    assert!(!desk.studio.resources.busy && desk.studio.pending_batch.is_none());
    assert!(!desk.studio.resources.can_undo() && !desk.studio.resources.can_redo());
    alone(&desk.studio);
    Ok(())
}

#[test]
fn resource_tools_asks_for_neither_trust_nor_a_folder() -> Outcome {
    let mut desk = Desk::new()?;
    // With no project it says so and offers no picker.
    desk.studio.choose_project(None);
    desk.say(Msg::Open);
    assert!(desk.studio.files.dialog.is_none());
    assert_eq!(desk.studio.status, NO_PROJECT);

    // A project nobody allowed is only looked at: every step is refused in words.
    desk.studio
        .choose_project(Some(desk.scratch.path().to_path_buf()));
    desk.studio.build.store = Some(desk.scratch.file("state").join("builds"));
    desk.open()?;
    desk.studio.resources.done.push(change(moved()));
    desk.studio.resources.at = 1;
    for msg in [Msg::Undo, Msg::Redo, Msg::Import, Msg::Apply] {
        desk.say(msg);
        assert!(!desk.studio.resources.busy);
        alone(&desk.studio);
    }
    desk.say(Msg::Undo);
    assert_eq!(desk.studio.status, SAFE_MODE);
    Ok(())
}
