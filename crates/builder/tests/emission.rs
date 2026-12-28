//! What emitting a signal of a graph asks of the Rust allocator, in the engine: nothing with
//! nobody connected, and the one block of the engine binding with a receiver.

#[path = "engine/launch.rs"]
mod launch;
#[path = "graph_members/project.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod project;
#[path = "../../compiler/tests/cases/support.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod support;

use builder::{Profile, Store, install};
use compiler::{Generated, Input, SourceFile, compile};
use std::fs;
use std::sync::atomic::AtomicBool;
use support::{Fixture, Made, Outcome, port};
use visual::graph::SymbolId;
use visual::graph::{DataType, Kind, Literal, Pin};

const SETTINGS: &str = "config_version=5\n\n[application]\nconfig/name=\"emission\"\nrun/main_scene=\"res://main.tscn\"\n";
const SCENE: &str = "[gd_scene format=3]\n\n[node name=\"Driver\" type=\"BellDriver\"]\n";
const DRIVER: &str = include_str!("emission/driver.rs");

/// `Bell`, which `ring` makes emit `rang` with a number, and whose `hush` does the same
/// work without emitting.
fn game() -> Made<Generated> {
    let mut fixture = Fixture::new(0x3e11)?;
    let class = fixture.class("Bell")?;
    let parameters = vec![port("times", Literal::Integer(7))];
    let rang = fixture.signal(class, "rang", parameters)?;
    let mut ring = fixture.method(class, "ring", vec![], vec![])?;
    let ret = fixture.returns(&mut ring)?;
    let emit = fixture.place_in(ring.graph, Kind::Emit(rang))?;
    fixture.connect_in(ring.graph, (ring.entry, Pin::Next), (emit, Pin::Enter))?;
    fixture.connect_in(ring.graph, (emit, Pin::Next), (ret, Pin::Enter))?;
    let mut hush = fixture.method(class, "hush", vec![], vec![])?;
    let ret = fixture.returns(&mut hush)?;
    fixture.connect_in(hush.graph, (hush.entry, Pin::Next), (ret, Pin::Enter))?;

    tells(&mut fixture, class, rang)?;

    let input = Input::capture(&fixture.authoring, |_| None)?;
    let mut generated = compile(&input)?;
    generated.files.push(SourceFile {
        path: String::from("src/bell_driver.rs"),
        text: String::from(DRIVER),
    });
    let lib = generated.files.iter_mut();
    let lib = { lib }.find(|file| file.path == "src/lib.rs");
    let lib = lib.ok_or("no lib.rs")?;
    lib.text = lib
        .text
        .replace("mod functions;\n", "mod functions;\nmod bell_driver;\n");
    Ok(generated)
}

/// `tell` rings, so that a receiver may free the other bell it was given, and then hands
/// that bell to the signal `saw`.
fn tells(fixture: &mut Fixture, class: SymbolId, rang: SymbolId) -> Made<()> {
    let none = Literal::default_of(DataType::Object(class));
    let saw = fixture.signal(class, "saw", vec![port("who", none.clone())])?;
    let mut tell = fixture.method(class, "tell", vec![port("who", none)], vec![])?;
    let ring = fixture.place_in(tell.graph, Kind::Emit(rang))?;
    let emit = fixture.place_in(tell.graph, Kind::Emit(saw))?;
    let ret = fixture.returns(&mut tell)?;
    let who = (tell.entry, fixture.port_of(tell.id, true, 0)?);
    let into = (emit, fixture.port_of_signal(saw, 0)?);
    fixture.connect_in(tell.graph, who, into)?;
    fixture.connect_in(tell.graph, (tell.entry, Pin::Next), (ring, Pin::Enter))?;
    fixture.connect_in(tell.graph, (ring, Pin::Next), (emit, Pin::Enter))?;
    fixture.connect_in(tell.graph, (emit, Pin::Next), (ret, Pin::Enter))?;
    Ok(())
}

#[test]
fn a_graph_signal_builds_nothing_until_somebody_is_connected() -> Outcome {
    let generated = game()?;
    let repository = project::repository();
    let store = Store::open(&repository.join("target/game-store-debug"))?;
    let built = store.build(&generated, Profile::Debug, &AtomicBool::new(false))?;
    let project = repository.join("target/game-project-emission");
    launch::clear(&project)?;
    install(&built.generation, &project)?;
    fs::write(project.join("project.godot"), SETTINGS)?;
    fs::write(project.join("main.tscn"), SCENE)?;
    let run = project::Running::start(&project, "engine.log", &["--quit-after", "20"])?;
    let said = run.finished()?;
    // The engine says both of its own when a receiver frees the emitter of the signal.
    let freed = [
        "Godot object destroyed during Godot->Rust call",
        "was freed or unreferenced while a signal is being emitted from it",
    ];
    let errors: Vec<&str> = said
        .lines()
        .filter(|line| line.starts_with("ERROR:"))
        .filter(|line| !freed.iter().any(|held| line.contains(held)))
        .collect();
    // A dead object handed to a signal nobody hears is a fault all the same.
    assert_eq!(errors.len(), 1, "{said}");
    assert!(
        errors.iter().all(|line| line.contains("fault Freed")),
        "{said}"
    );
    let ours = ["NOBODY", "HEARD", "FREED"];
    let told: Vec<&str> = said
        .lines()
        .filter(|line| ours.iter().any(|held| line.starts_with(held)))
        .collect();
    assert_eq!(told, ["NOBODY 0", "HEARD 64 64", "FREED true"], "{said}");
    Ok(())
}
