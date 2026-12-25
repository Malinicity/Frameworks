mod answers;
pub(in crate::studio) mod gates;
mod iteration;
mod pins;
mod refusals;
mod with_engine;

use gates::housed;

use super::{Finished, Line, Msg, Next, Progress, Target, Work, listed, summary, worker};
use crate::storage::tests::Scratch;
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

pub(in crate::studio) fn compiled(studio: &mut Studio) -> Result<(), &'static str> {
    let work = studio.admit(false).ok_or("no request was taken")?;
    drop(settle(studio, work));
    Ok(())
}

/// A program that is only ever asked about, never run.
fn pretend_engine(studio: &mut Studio, name: &str) -> Outcome {
    let label = ["build-", name].concat();
    let folder = Scratch::named(&label).map_err(|_| "no folder")?;
    let file = folder.file("engine.cmd");
    std::fs::write(&file, "@exit /b 1\r\n").map_err(|_| "no pretend engine")?;
    studio.prefs.engine = Some(file);
    studio.scratch.push(folder);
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
    let scratch = Scratch::named("recheck").map_err(|_| "no folder")?;
    let root = scratch.path();
    let error = StoreError::Failed {
        report: builder::Report::default(),
        stderr: String::from("boom"),
    };
    let asked = (Path::new("engine"), root);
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
    let (shown, left) = listed(&lines, Default::default());
    let shown: Vec<_> = shown.collect();
    assert_eq!((shown.len(), left), (129, 172));
    let last = shown.last().map(|held| held.level);
    assert_eq!(
        last,
        Some(builder::Level::Error),
        "the error is not crowded out"
    );
}

#[test]
fn stop_build_and_run_ends_the_game_and_asks_for_a_new_run() -> Outcome {
    let mut studio = studio()?;
    pretend_engine(&mut studio, "rerun")?;
    let folder = Scratch::named("rerun-store").map_err(|_| "no folder")?;
    studio.build.store = Some(folder.path().to_path_buf());
    studio.scratch.push(folder);
    let offered = |studio: &Studio| {
        let found = studio.commands("stop build run");
        found.first().and_then(|held| held.command.message(studio))
    };
    assert!(offered(&studio).is_none(), "nothing runs");
    studio.run.start_running();
    let message = offered(&studio).ok_or("not offered while a game runs")?;
    drop(studio.update(message));
    assert!(studio.build.building(), "{}", studio.status);
    assert!(studio.run.waiting());
    Ok(())
}
