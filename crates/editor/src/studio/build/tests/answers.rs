//! Which answer still counts: deferred, superseded, canceled, lost or asked
//! again where it runs.

use super::*;
use crate::studio::menu::Command;

#[test]
fn a_modal_defers_one_current_reply_and_compile_needs_no_store() -> Outcome {
    let mut desk = studio()?;
    desk.build.store = None;
    let work = desk.admit(false).ok_or("missing compile")?;
    let token = work.token();
    drop(desk.open_settings());
    assert!(desk.files.dialog.is_some());
    let made = work.run();
    drop(desk.update(Message::Build(Msg::Done(token + 1, Box::new(made.clone())))));
    assert!(desk.build.deferred.is_none());
    drop(desk.update(Message::Build(Msg::Done(token, Box::new(made)))));
    assert!(desk.build.deferred.is_some());
    drop(desk.update(Message::DismissPopup));
    assert!(!desk.build.building());
    assert_eq!(desk.build_label(), "Compiled");
    let second = desk.admit(false).ok_or("next request blocked")?;
    let token = second.token();
    drop(desk.open_settings());
    drop(desk.update(Message::Build(Msg::Done(token, Box::new(second.run())))));
    drop(desk.update(Message::Build(Msg::Cancel)));
    drop(desk.update(Message::DismissPopup));
    assert_eq!(desk.build_label(), "Build canceled");
    assert!(desk.build.deferred.is_none());
    Ok(())
}
#[test]
fn showing_a_document_differently_keeps_it_compiled_and_changing_it_does_not() -> Outcome {
    let mut studio = studio()?;
    drop(studio.update(Message::Declare(Act::Create(NewSymbol::Function))));
    let entry = studio.session().graph().nodes().next();
    let node = entry.map(|node| node.id()).ok_or("there is no node")?;
    compiled(&mut studio)?;
    let lines = &studio.build.lines;
    assert_eq!(studio.build.progress, Progress::Compiled, "{lines:?}");
    assert_eq!(studio.build_label(), "Compiled");

    let revision = studio.session().revision();
    let moved = Edit::Move(node, Position::new(320, 48));
    drop(studio.update(Message::Commit(studio.workspace.active, revision, moved)));
    drop(studio.update(Message::Select(Some(node))));
    drop(studio.update(Message::SetBreakpoint(true)));
    assert_ne!(studio.session().revision(), revision, "nothing was edited");
    assert_eq!(studio.build_label(), "Compiled");

    drop(studio.update(Message::Declare(Act::Create(NewSymbol::Member))));
    assert_eq!(studio.build_label(), "Stale");
    // Undoing it restores the bytes, not the request.
    drop(studio.update(Message::Undo));
    assert_eq!(studio.build_label(), "Stale");
    Ok(())
}

#[test]
fn an_answer_for_a_document_that_changed_is_not_kept_even_when_it_is_changed_back() -> Outcome {
    let mut studio = studio()?;
    let work = studio.admit(false).ok_or("no request was taken")?;
    // The interface goes on working while the request is.
    add(&mut studio);
    drop(studio.update(Message::Undo));
    drop(settle(&mut studio, work));
    assert_eq!(studio.build.progress, Progress::Superseded);
    assert!(studio.build.generated.is_none(), "the old source was kept");
    assert_eq!(studio.build_label(), "Superseded");
    Ok(())
}

#[test]
fn a_document_closed_and_opened_again_is_not_the_one_that_was_asked_about() -> Outcome {
    let mut studio = studio()?;
    let work = studio.admit(false).ok_or("no request was taken")?;
    let first = studio.workspace.active.document();
    studio
        .workspace
        .remove(first)
        .map_err(GraphError::message)?;
    studio.workspace.create().map_err(GraphError::message)?;
    drop(settle(&mut studio, work));
    // Two empty documents: the same content, and not the same document.
    assert_eq!(studio.build.progress, Progress::Superseded);
    Ok(())
}

#[test]
fn a_canceled_request_says_so_and_an_old_answer_touches_nothing_newer() -> Outcome {
    let mut studio = studio()?;
    let first = studio.admit(false).ok_or("no request was taken")?;
    let old = first.token();
    assert!(studio.admit(false).is_none(), "a second request was taken");
    assert!(studio.status.contains("build is running"));
    drop(studio.update(Message::Build(Msg::Cancel)));
    drop(settle(&mut studio, first));
    assert_eq!(studio.build.progress, Progress::Canceled);

    let second = studio.admit(false).ok_or("no request was taken")?;
    let late = Finished::failed(String::from("late"), None);
    drop(studio.update(Message::Build(Msg::Done(old, Box::new(late)))));
    assert!(
        studio.build.building(),
        "an old answer ended the new request"
    );
    drop(settle(&mut studio, second));
    assert_eq!(studio.build.progress, Progress::Compiled);
    let again = Finished::failed(String::from("twice"), None);
    drop(studio.update(Message::Build(Msg::Done(old + 1, Box::new(again)))));
    assert_eq!(studio.build.progress, Progress::Compiled);
    Ok(())
}

#[test]
fn a_build_asked_before_the_profile_or_the_engine_changed_is_superseded() -> Outcome {
    let mut studio = studio()?;
    pretend_engine(&mut studio, "profile")?;
    let work = studio.admit(true).ok_or("no request was taken")?;
    let token = work.token();
    drop(studio.update(Message::Build(Msg::Profile)));
    drop(studio.update(Message::Build(Msg::Profile)));
    let stopped = Finished {
        canceled: true,
        ..Finished::default()
    };
    drop(studio.conclude(token, stopped));
    assert_eq!(studio.build.progress, Progress::Superseded);
    Ok(())
}

#[test]
fn a_native_build_asks_the_grant_again_where_it_runs() -> Outcome {
    let scratch = crate::storage::tests::Scratch::named("build-grant").map_err(|_| "no folder")?;
    let dir = scratch.path().to_path_buf();
    std::fs::write(dir.join("project.godot"), "config_version=5\n").map_err(|_| "no project")?;
    let mut studio = studio()?;
    pretend_engine(&mut studio, "grant")?;
    studio.choose_project(Some(dir));
    studio.allow_project()?;
    let work = studio.admit(true).ok_or("no request was taken")?;
    let token = work.token();
    // The grant is withdrawn between the request and its worker.
    let file = studio.preferences.clone().ok_or("no preferences")?;
    std::fs::remove_file(file).map_err(|_| "not removed")?;
    let finished = work.run();
    drop(studio.conclude(token, finished));
    assert_eq!(studio.build.progress, Progress::Failed);
    let said = studio.build.lines.iter().any(|line| line.text == SAFE_MODE);
    assert!(said && studio.admitted().is_none());
    Ok(())
}

#[test]
fn a_worker_that_is_lost_is_a_failure_and_not_a_cancellation() -> Outcome {
    let mut studio = studio()?;
    let work = studio.admit(false).ok_or("no request was taken")?;
    let lost = Finished::failed(String::from("The work ended without an answer"), None);
    drop(studio.conclude(work.token(), lost));
    assert_eq!(studio.build.progress, Progress::Failed);
    assert!(!studio.build.building());
    assert_eq!(studio.build.lines.len(), 1);
    Ok(())
}

#[test]
fn what_one_project_generated_is_not_offered_in_another() -> Outcome {
    let mut desk = studio()?;
    compiled(&mut desk)?;
    assert!(desk.build.generated.is_some());
    let other = Scratch::named("build-other-project").map_err(|_| "no folder")?;
    desk.choose_project(Some(other.path().to_path_buf()));
    assert!(desk.build.generated.is_none());
    Ok(())
}

#[test]
fn stop_build_and_run_waits_for_the_work_in_progress() -> Outcome {
    let mut desk = studio()?;
    desk.run.start_running();
    assert!(Command::Rerun.message(&desk).is_some());
    let work = desk.admit(false).ok_or("no request was taken")?;
    assert!(Command::Rerun.message(&desk).is_none());
    drop(settle(&mut desk, work));
    assert!(Command::Rerun.message(&desk).is_some());
    Ok(())
}

#[test]
fn stop_build_and_run_of_a_preview_shows_the_same_class_again() -> Outcome {
    let mut desk = studio()?;
    desk.run.start_previewing("Thing");
    drop(desk.update(Message::Build(Msg::Rerun)));
    assert!(desk.run.waiting());
    assert_eq!(desk.run.previewing(), Some("Thing"));
    Ok(())
}
