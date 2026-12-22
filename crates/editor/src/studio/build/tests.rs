pub(in crate::studio) mod gates;
mod iteration;
mod refusals;
mod with_engine;

use gates::housed;

use super::{Finished, Line, Msg, Next, Progress, Target, Work, listed, summary, worker};
use crate::studio::authoring::Blocked;
use crate::studio::declare::{Act, NewSymbol, full_name};
use crate::studio::reference::tests::{class, entry, method, plain};
use crate::studio::reference::{self, Reading, Shared};
use crate::studio::trust::SAFE_MODE;
use crate::studio::{DockTab, Message, Studio};
use builder::{Component, Finding, FindingKind, StoreError};
use std::path::Path;
use std::sync::atomic::AtomicBool;
use visual::catalog::{Catalog, Entry};
use visual::graph::{DataType, Edit, GraphError, Kind, Position};

type Outcome = Result<(), &'static str>;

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

fn sample() -> Result<Studio, &'static str> {
    Studio::new().map_err(GraphError::message)
}

fn studio() -> Result<Studio, &'static str> {
    let mut studio = sample()?;
    // A document of its own that the compiler accepts.
    studio.workspace.create().map_err(GraphError::message)?;
    Ok(studio)
}

/// Do the work of a request and hand its answer to the reducer, as the
/// interface does when the worker ends.
fn settle(studio: &mut Studio, work: Work) -> Next {
    let token = work.token();
    let finished = work.run();
    studio.conclude(token, finished)
}

fn compiled(studio: &mut Studio) -> Result<(), &'static str> {
    let work = studio.admit(false).ok_or("no request was taken")?;
    drop(settle(studio, work));
    Ok(())
}

/// A program that is only ever asked about, never run.
fn pretend_engine(studio: &mut Studio, name: &str) -> Outcome {
    let file = std::env::temp_dir().join(["frameworks-build-", name, ".cmd"].concat());
    std::fs::write(&file, "@exit /b 1\r\n").map_err(|_| "no pretend engine")?;
    studio.prefs.engine = Some(file);
    Ok(())
}

fn add(studio: &mut Studio) {
    drop(studio.update(Message::Add(Kind::Branch)));
}

#[test]
fn a_document_the_compiler_refuses_says_where_and_leads_to_the_node() -> Outcome {
    let mut studio = studio()?;
    assert_eq!(studio.build_label(), "Not compiled");
    // A node outside any function: the compiler refuses it by name instead of
    // compiling it to nothing.
    add(&mut studio);
    compiled(&mut studio)?;
    assert_eq!(studio.build.progress, Progress::Refused);
    assert_eq!(studio.build_label(), "Refused");
    assert_eq!(studio.dock, DockTab::Output);
    assert_eq!(studio.build.lines.len(), 1);
    assert_eq!(summary(&studio.build.lines).as_deref(), Some("1 error"));
    for line in &studio.build.lines {
        assert!(line.text.contains("FC0014"), "{}", line.text);
        assert!(line.text.contains(" · Branch (node "), "{}", line.text);
        assert!(matches!(line.target, Some(Target::Node { .. })));
    }
    assert!(studio.build.generated.is_none());
    Ok(())
}

#[test]
fn a_member_without_a_value_is_named_and_led_to() -> Outcome {
    let mut studio = studio()?;
    let declare = |studio: &mut Studio, act| {
        drop(studio.update(Message::Declare(act)));
        studio.declarations.selected().ok_or("nothing is selected")
    };
    let class = declare(&mut studio, Act::Create(NewSymbol::Class))?;
    let member = declare(&mut studio, Act::Create(NewSymbol::ClassMember(class)))?;
    declare(&mut studio, Act::Retype(DataType::Object(class)))?;
    compiled(&mut studio)?;
    let held = studio.workspace.document().ok_or("no document")?;
    let name = full_name(held.authoring(), member).ok_or("no name")?;
    assert!(name.contains('.'), "{name}");
    let line = studio.build.lines.first().ok_or("nothing was said")?;
    assert!(line.text.ends_with(&name), "{}", line.text);
    assert!(matches!(line.target, Some(Target::Declaration { symbol, .. }) if symbol == member));
    Ok(())
}

#[test]
fn the_demonstration_is_a_document_the_compiler_accepts() -> Outcome {
    let mut studio = sample()?;
    compiled(&mut studio)?;
    let lines = &studio.build.lines;
    assert_eq!(studio.build.progress, Progress::Compiled, "{lines:?}");
    Ok(())
}

#[test]
fn the_profile_is_chosen_and_a_build_that_is_not_running_cannot_be_canceled() -> Outcome {
    let mut studio = sample()?;
    assert_eq!(studio.build.profile_label(), "Debug  ▾");
    drop(studio.update(Message::Build(Msg::Profile)));
    assert_eq!(studio.build.profile_label(), "Release  ▾");
    drop(studio.update(Message::Build(Msg::Cancel)));
    assert!(!studio.build.building());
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
    let dir = std::env::temp_dir().join("frameworks-build-grant");
    std::fs::create_dir_all(&dir).map_err(|_| "no folder")?;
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
fn a_build_without_the_engine_that_was_chosen_says_so_and_starts_nothing() -> Outcome {
    let mut studio = studio()?;
    studio.prefs.engine = Some(std::path::PathBuf::from(
        r"C:\frameworks-no-such-folder\godot.exe",
    ));
    drop(studio.build_front());
    assert_eq!(studio.build.progress, Progress::Failed);
    assert!(!studio.build.building());
    let first = studio.build.lines.first().map(|line| line.text.as_str());
    assert!(
        first.is_some_and(|text| text.contains("chosen in Settings")),
        "{first:?}"
    );
    Ok(())
}

#[test]
fn a_lack_of_the_machine_blames_no_node_and_names_the_blocked_operation() -> Outcome {
    let generated = crate::studio::authoring::proof().map_err(|_| "no proof program")?;
    let lack = Finding {
        component: Component::Dependencies,
        kind: FindingKind::Missing,
        detail: String::from("offline"),
    };
    let unused = (Path::new("engine"), Path::new("state"));
    let mut finished = Finished::default();
    let error = StoreError::Environment(vec![lack]);
    let cancel = AtomicBool::new(false);
    worker::unlocated(&generated, &error, unused, &cancel, &mut finished);
    let told = finished.lines.first().map(|line| line.text.as_str());
    let expected = "Required build dependencies are not available offline.";
    assert_eq!(told, Some(expected));
    assert!(finished.lines.iter().all(|line| line.target.is_none()));

    let mut studio = studio()?;
    pretend_engine(&mut studio, "lack")?;
    studio.run.start_waiting();
    let work = studio.admit(true).ok_or("no request was taken")?;
    drop(studio.conclude(work.token(), finished.clone()));
    assert_eq!(studio.authoring.blocked, Some(Blocked::Run));
    assert_eq!(studio.build.progress, Progress::Failed);
    assert!(!studio.run.waiting());

    // An answer that no longer counts blocks nothing.
    studio.authoring.blocked = None;
    let work = studio.admit(true).ok_or("no second request")?;
    let token = work.token();
    drop(studio.update(Message::Build(Msg::Cancel)));
    drop(studio.conclude(token, finished));
    assert_eq!(studio.build.progress, Progress::Canceled);
    assert_eq!(studio.authoring.blocked, None);
    Ok(())
}

#[test]
fn a_canceled_recheck_says_nothing_of_the_machine() -> Outcome {
    let generated = crate::studio::authoring::proof().map_err(|_| "no proof program")?;
    let root = std::env::temp_dir().join("frameworks-recheck");
    let error = StoreError::Failed {
        report: builder::Report::default(),
        stderr: String::from("boom"),
    };
    let asked = (Path::new("engine"), root.as_path());
    let cancel = AtomicBool::new(true);
    let mut finished = Finished::default();
    worker::unlocated(&generated, &error, asked, &cancel, &mut finished);
    assert!(finished.canceled);
    assert!(finished.lacks.is_empty());
    Ok(())
}

#[test]
fn a_member_the_engine_changed_stops_at_its_node_and_is_updated_by_the_author() -> Outcome {
    let known = |inputs: Option<Vec<_>>, revision| {
        let members = inputs.map(|inputs| Entry {
            revision,
            ..entry("rest", method(inputs, None, false))
        });
        let begins = entry("_ready", method(Vec::new(), None, true));
        let members = members.into_iter().chain([begins]).collect();
        let owner = class("Node", &[], members);
        let made = Catalog::new("engine", Vec::from([owner]), Vec::new());
        let shared = made.map(|catalog| Shared::new(catalog, true, Reading::Alone));
        shared.ok_or("not well formed")
    };
    let mut studio = studio()?;
    studio.reference.know(known(Some(Vec::new()), 1)?);
    drop(studio.update(Message::Declare(Act::Create(NewSymbol::Class))));
    for name in ["_ready", "rest"] {
        drop(studio.update(Message::Search(String::from(name))));
        drop(studio.update(Message::Reference(reference::Msg::Pick(0))));
    }
    let node = studio.selected().ok_or("not placed")?;
    compiled(&mut studio)?;
    assert!(
        studio
            .build
            .lines
            .iter()
            .all(|line| !line.text.contains("FC003"))
    );

    let told = |studio: &Studio, id: &str| {
        let found = studio
            .build
            .lines
            .iter()
            .find(|line| line.text.contains(id));
        matches!(found.map(|line| &line.target), Some(Some(Target::Node { node: at, .. })) if *at == node)
    };
    studio.reference.know(known(None, 1)?);
    compiled(&mut studio)?;
    assert!(told(&studio, "FC0031"), "{:?}", studio.build.lines);
    let gone = studio.build.lines.iter().any(|line| {
        let named = [" · Call Node.rest (node ", " · Node.rest"];
        named.iter().all(|part| line.text.contains(part))
    });
    assert!(gone, "{:?}", studio.build.lines);

    let asks = Vec::from([("time", plain(DataType::Float))]);
    studio.reference.know(known(Some(asks), 2)?);
    compiled(&mut studio)?;
    assert!(told(&studio, "FC0030"), "{:?}", studio.build.lines);

    drop(studio.update(Message::Reference(reference::Msg::Update)));
    let pins = studio.session().graph().node(node).map(|node| {
        let mut pins = node.inputs().iter();
        pins.any(|pin| pin.label() == "time")
    });
    assert_eq!(pins, Some(true), "{}", studio.status);
    compiled(&mut studio)?;
    assert!(!told(&studio, "FC0030"), "{:?}", studio.build.lines);
    Ok(())
}

#[test]
fn what_the_analysis_warns_of_is_in_the_output_and_marks_its_node() -> Outcome {
    let mut studio = studio()?;
    drop(studio.update(Message::Declare(Act::Create(NewSymbol::Function))));
    add(&mut studio);
    compiled(&mut studio)?;
    let lines = &studio.build.lines;
    assert_eq!(studio.build.progress, Progress::Compiled, "{lines:?}");
    let warned: Vec<_> = { lines.iter() }
        .filter(|line| line.level == builder::Level::Warning)
        .collect();
    assert_eq!(warned.len(), 1, "{lines:?}");
    let told = |text: &str| text.starts_with("FW0010: ") && text.contains(" (node ");
    assert!(warned.iter().all(|line| told(&line.text)), "{lines:?}");
    let marked: Vec<_> = studio.flags().iter().map(|flag| flag.level).collect();
    assert_eq!(marked, [builder::Level::Warning]);
    assert_eq!(studio.build_label(), "Compiled with warnings");
    assert_eq!(summary(&studio.build.lines).as_deref(), Some("1 warning"));
    Ok(())
}

#[test]
fn a_refused_compile_leads_to_the_first_node_in_error_only_when_asked_to() -> Outcome {
    let mut studio = studio()?;
    add(&mut studio);
    let work = studio.admit(false).ok_or("no request was taken")?;
    assert!(matches!(settle(&mut studio, work), Next::Nothing));
    studio.prefs.jump_to_errors = true;
    let work = studio.admit(false).ok_or("no request was taken")?;
    let next = settle(&mut studio, work);
    assert!(matches!(next, Next::Jump(Target::Node { .. })));
    let work = studio.admit(false).ok_or("no request was taken")?;
    let done = Msg::Done(work.token(), Box::new(work.run()));
    drop(studio.update(Message::Build(done)));
    assert!(studio.status.contains("refused"), "{}", studio.status);
    Ok(())
}

#[test]
fn the_panel_lists_the_first_of_each_level_and_says_how_many_it_leaves_out() {
    let line = |level| Line {
        level,
        text: String::new(),
        target: None,
    };
    let warnings = (0..300).map(|_| line(builder::Level::Warning));
    let mut lines: Vec<_> = warnings.collect();
    lines.push(line(builder::Level::Error));
    let (shown, left) = listed(&lines);
    let shown: Vec<_> = shown.collect();
    assert_eq!((shown.len(), left), (129, 172));
    let last = shown.last().map(|held| held.level);
    assert_eq!(
        last,
        Some(builder::Level::Error),
        "the error is not crowded out"
    );
}
