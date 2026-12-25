//! Access withdrawn while a change is being made, and a write that holds the project.

use super::super::apply::publish;
use super::super::{Msg, Stage, Ticket};
use super::{Desk, Outcome, SCENE};
use crate::storage::resource_tools::Batch;
use crate::storage::tests::Scratch;
use crate::studio::trust::SAFE_MODE;
use std::fs;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// A change of the one scene, as a preview would have proposed it.
fn rewritten() -> Batch {
    let held = builder::Replace {
        path: String::from("top.tscn"),
        before: SCENE.as_bytes().to_vec(),
        after: b"[gd_scene format=3]\n".to_vec(),
    };
    Batch {
        files: vec![held],
        moves: Vec::new(),
        pairs: Vec::new(),
    }
}

#[test]
fn nothing_is_published_when_access_is_lost_before_the_first_row() -> Outcome {
    let mut desk = Desk::new()?;
    desk.studio.allow_project()?;
    let warrant = desk.studio.admitted().ok_or("not allowed")?;
    let (project, state) = (desk.project()?, desk.scratch.file("state"));
    let engine = desk.scratch.file("no-engine.exe");
    let asked = AtomicUsize::new(0);
    let held = (state.as_path(), project.as_path(), engine.as_path());
    // What was previewed still holds when the work starts and not at the first row.
    let changed = || match asked.fetch_add(1, Ordering::Relaxed) {
        0 => Ok(()),
        _ => Err(String::from("changed meanwhile")),
    };
    let never = AtomicBool::new(false);
    let (published, _) = publish(Some(&warrant), held, &rewritten(), &never, changed);
    let said = published.err().ok_or("it was published")?;
    assert!(said.contains("changed meanwhile"), "{said}");
    assert_eq!(fs::read_to_string(project.join("top.tscn"))?, SCENE);

    // The grant is withdrawn between the two askings.
    let file = desk.studio.preferences.clone().ok_or("no preferences")?;
    let revoked = || fs::remove_file(&file).map_err(|error| error.to_string());
    let (published, _) = publish(Some(&warrant), held, &rewritten(), &never, revoked);
    let said = published.err().ok_or("it was published")?;
    assert!(said.contains(SAFE_MODE), "{said}");
    assert_eq!(fs::read_to_string(project.join("top.tscn"))?, SCENE);
    Ok(())
}

#[test]
fn access_revoked_after_a_preview_applies_nothing() -> Outcome {
    let mut desk = Desk::new()?;
    desk.studio.allow_project()?;
    let open = desk.open()?;
    let engine = desk.scratch.file("engine.cmd");
    fs::write(&engine, "@exit /b 1\r\n")?;
    desk.studio.prefs.engine = Some(engine);
    let ticket = Ticket {
        operation: 1,
        open,
        revision: 0,
        generation: 1,
        epoch: desk.studio.build.epoch,
        project: desk.project()?,
    };
    let form = desk.studio.resource_form().ok_or("closed")?;
    form.stage = Stage::Proposed(Arc::default(), ticket);
    desk.studio.withhold(true);
    desk.say(Msg::Apply);
    assert!(!desk.studio.resources.busy && desk.studio.pending_batch.is_none());
    let form = desk.studio.resource_form().ok_or("closed")?;
    assert!(matches!(form.stage, Stage::Idle));
    assert_eq!(form.note.as_deref(), Some(SAFE_MODE));
    Ok(())
}

#[test]
fn a_write_in_progress_holds_the_project() -> Outcome {
    let mut desk = Desk::new()?;
    let other = Scratch::new()?;
    fs::write(other.file("project.godot"), "config_version=5\n")?;
    let held = Some(desk.scratch.path().to_path_buf());
    desk.writing(1, None)?;

    // Preferences stays open on the refused change.
    drop(desk.studio.open_settings());
    let typed = other.path().to_string_lossy().into_owned();
    desk.studio
        .type_setting(crate::studio::settings::Field::Project, typed);
    drop(desk.studio.submit_settings());
    drop(desk.studio.settings_checked(desk.studio.checks, Ok(None)));
    assert_eq!(desk.studio.prefs.project, held);
    assert!(desk.studio.files.dialog.is_some());
    desk.studio.files.dialog = None;

    drop(desk.studio.close_project());
    assert_eq!(desk.studio.prefs.project, held);
    assert_eq!(desk.studio.status, crate::studio::settings::HELD);

    assert!(desk.studio.answered_write(1).is_some());
    drop(desk.studio.close_project());
    assert_eq!(desk.studio.prefs.project, None);
    Ok(())
}
