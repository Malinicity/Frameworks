//! The sandbox of Run makes the classes the contract of the installed generation names, and no
//! other class an extension registers. The preview shows one class or says why not.

use crate::engine::repository;
use crate::support::{Fixture, Made, Outcome};
use builder::{Profile, install};
use compiler::{Input, compile};
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::AtomicBool;
use visual::authoring::Refactor;
use visual::catalog::Form;
use visual::graph::{Kind, Pin, Refer, Service, SymbolId, ValueType};

/// Run `project` headless for a few frames: whether it ended well, and all it printed.
fn run(project: &Path, asked: &[&str]) -> Made<(bool, String)> {
    let out = Command::new(crate::launch::godot()?)
        .args(["--headless", "--quit-after", "5", "--path"])
        .arg(project)
        .args(asked)
        .output()?;
    let said = [out.stdout.as_slice(), &out.stderr].concat();
    Ok((
        out.status.success(),
        String::from_utf8_lossy(&said).into_owned(),
    ))
}

/// The preview of what `asked` names, in `project`.
fn preview(project: &Path, asked: &[&str]) -> Made<(bool, String)> {
    builder::add_development(project, &[])?;
    let scene = "[gd_scene format=3]\n\n[node name=\"Preview\" type=\"FrameworksPreview\"]\n";
    fs::write(project.join("preview.tscn"), scene)?;
    run(project, &[&["res://preview.tscn", "--"], asked].concat())
}

#[test]
fn what_cannot_be_previewed_is_refused_and_nothing_is_left_behind() -> Outcome {
    let project = repository().join("target/preview-refusals");
    crate::launch::clear(&project)?;
    fs::create_dir_all(&project)?;
    fs::write(project.join("project.godot"), "config_version=5\n")?;
    for (asked, why) in [
        (&[][..], "Preview needs exactly one class"),
        (&["Node", "Node2D"][..], "Preview needs exactly one class"),
        (&["NoSuchClass"][..], "NoSuchClass has no instances"),
        (&["Node2D"][..], "Node2D has no Construction"),
        (&["Object"][..], "Object has no Construction"),
    ] {
        let (ended, said) = preview(&project, asked)?;
        assert!(!ended && said.contains(why), "{asked:?}: {said}");
        assert!(!said.contains("leaked"), "{asked:?}: {said}");
    }
    Ok(())
}

/// Gives `class`, a Node2D, a construction that adds a child of `child`, builds it and shows it.
fn previewed(
    mut fixture: Fixture,
    class: SymbolId,
    child: SymbolId,
    into: &str,
) -> Made<(bool, String)> {
    let engine = crate::catalog::catalog()?;
    let offer = engine.offer_class("Node2D").ok_or("no class")?;
    let base = fixture.declare(&Refactor::Take(Box::new(offer)))?;
    let found = engine.member("Node", "add_child", |form| {
        matches!(form, Form::Method { .. })
    });
    let (owner, member) = found.ok_or("no method")?;
    let offer = engine.offer(owner, member).ok_or("no offer")?;
    let add = fixture.declare(&Refactor::Take(Box::new(offer)))?;
    fixture.commit(&Refactor::Reparent {
        class,
        base: Some(base),
    })?;
    let built = fixture.commit(&Refactor::Construct(class))?;
    let graph = built.graph.ok_or("no graph")?;
    let session = fixture.authoring.session(graph).ok_or("no body")?;
    let entry = session.graph().nodes().next().ok_or("no entry")?.id();
    let made = fixture.place_in(graph, Kind::Service(Service::Create, Some(child)))?;
    let added = fixture.place_in(graph, Kind::Call(add))?;
    let this = fixture.place_in(graph, Kind::Refer(Refer::Itself(class)))?;
    let session = fixture.authoring.session(graph).ok_or("no body")?;
    let node = session.graph().node(added).ok_or("no node")?;
    let mut pins = node.inputs().iter();
    let taken = pins.find(|spec| matches!(spec.ty, ValueType::Data(_)) && spec.pin != Pin::Target);
    let taken = taken.ok_or("it takes nothing")?.pin;
    for (from, to) in [
        ((entry, Pin::Next), (made, Pin::Enter)),
        ((made, Pin::Next), (added, Pin::Enter)),
        ((this, Pin::Value), (added, Pin::Target)),
        ((made, Pin::Slot(0)), (added, taken)),
    ] {
        fixture.connect_in(graph, from, to)?;
    }
    let input = Input::capture(&fixture.authoring, |_| None)?;
    let generated = compile(&input.against(None))?;
    let project = repository().join("target").join(into);
    {
        let _turn = crate::TURN
            .lock()
            .map_err(|_| "the store lock was poisoned")?;
        let store = crate::store_of(Profile::Debug)?;
        let built = store.build(&generated, Profile::Debug, &AtomicBool::new(false))?;
        crate::launch::clear(&project)?;
        fs::create_dir_all(&project)?;
        fs::write(project.join("project.godot"), "config_version=5\n")?;
        install(&built.generation, &project)?;
    }
    preview(&project, &["Ticking"])
}

/// A descendant with a life of its own is never copied into the tree of the preview.
#[test]
fn a_construction_that_makes_an_active_node_is_not_shown() -> Outcome {
    let mut fixture = Fixture::new(0xc07)?;
    let class = fixture.class("Ticking")?;
    let offer = crate::catalog::catalog()?
        .offer_class("Timer")
        .ok_or("no class")?;
    let timer = fixture.declare(&Refactor::Take(Box::new(offer)))?;
    let (ended, said) = previewed(fixture, class, timer, "game-project-inert")?;
    // The timer is left out and said; the rest is shown.
    assert!(ended, "{said}");
    assert!(said.contains("Not shown: Timer"), "{said}");
    assert!(!said.contains("leaked"), "{said}");
    Ok(())
}

/// A child of a class of the game is part of what the construction makes: it is shown as the
/// engine class it extends.
#[test]
fn a_child_of_a_class_of_the_game_is_shown_as_the_class_it_extends() -> Outcome {
    let engine = crate::catalog::catalog()?;
    let mut fixture = Fixture::new(0xc08)?;
    let class = fixture.class("Ticking")?;
    let marker = fixture.class("Marker")?;
    let offer = engine.offer_class("Sprite2D").ok_or("no class")?;
    let base = fixture.declare(&Refactor::Take(Box::new(offer)))?;
    fixture.commit(&Refactor::Reparent {
        class: marker,
        base: Some(base),
    })?;
    let (ended, said) = previewed(fixture, class, marker, "game-project-own-child")?;
    assert!(ended, "{said}");
    assert!(!said.contains("Not shown"), "{said}");
    assert!(!said.contains("leaked"), "{said}");
    Ok(())
}

#[test]
fn only_the_classes_of_the_contract_are_made() -> Outcome {
    let project = repository().join("target/sandbox-contract");
    crate::launch::clear(&project)?;
    fs::create_dir_all(project.join("frameworks_generated/state"))?;
    let scene = "[gd_scene format=3]\n\n[node name=\"Run\" type=\"FrameworksSandbox\"]\n";
    fs::write(project.join("run.tscn"), scene)?;
    fs::write(
        project.join("project.godot"),
        "config_version=5\n\n[application]\nrun/main_scene=\"res://run.tscn\"\n",
    )?;
    // Its library registers many node classes: the contract names one.
    crate::fixtures::place(&project)?;
    builder::add_development(&project, &[])?;
    let contract = project.join("frameworks_generated/state/contract");
    // Nothing says what to make: nothing is, and the run says so.
    let (ended, said) = run(&project, &[])?;
    assert!(!ended, "{said}");
    assert!(said.contains("Sandbox: no contract"), "{said}");
    fs::write(
        &contract,
        "frameworks-contract 1\nclass\t1\t2\tMark\tNode\n",
    )?;
    let (ended, said) = run(&project, &[])?;
    assert!(ended, "{said}");
    let made: Vec<&str> = said
        .lines()
        .filter_map(|line| line.strip_prefix("Sandbox runs "))
        .collect();
    assert_eq!(made, ["Mark"], "{said}");
    // A class the library does not have is told.
    fs::write(
        &contract,
        "frameworks-contract 1\nclass\t1\t2\tGone\tNode\n",
    )?;
    let (ended, said) = run(&project, &[])?;
    assert!(!ended, "{said}");
    assert!(said.contains("Sandbox: the library has no Gone"), "{said}");
    Ok(())
}
