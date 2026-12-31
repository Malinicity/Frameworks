//! Generated libraries, built by Cargo and loaded by the real engine.

#[path = "engine/animation.rs"]
mod animation;
#[path = "engine/audio.rs"]
mod audio;
#[path = "../../compiler/tests/cases/below.rs"]
mod below;
#[path = "engine/catalog.rs"]
mod catalog;
#[path = "engine/compose.rs"]
mod compose;
#[path = "engine/construct.rs"]
mod construct;
#[path = "../../compiler/tests/cases/corpus.rs"]
mod corpus;
#[path = "engine/costs.rs"]
mod costs;
#[path = "engine/defaults.rs"]
mod defaults;
#[path = "engine/desk.rs"]
mod desk;
mod engine;
#[path = "engine/fixtures.rs"]
mod fixtures;
#[path = "engine/flow.rs"]
mod flow;
#[path = "engine/growth.rs"]
mod growth;
#[path = "engine/heirs.rs"]
mod heirs;
#[path = "engine/interface.rs"]
mod interface;
#[path = "engine/lasting.rs"]
mod lasting;
#[path = "engine/launch.rs"]
mod launch;
#[path = "engine/lending.rs"]
mod lending;
#[path = "engine/lint.rs"]
mod lint;
#[path = "engine/listeners.rs"]
mod listeners;
#[path = "engine/members.rs"]
mod members;
#[path = "engine/moving.rs"]
mod moving;
#[path = "engine/network.rs"]
mod network;
#[path = "engine/nodes.rs"]
mod nodes;
#[path = "../../compiler/tests/cases/owners.rs"]
mod owners;
#[path = "export/pack.rs"]
mod pack;
#[path = "engine/pictures.rs"]
mod pictures;
#[path = "engine/player.rs"]
mod player;
#[path = "engine/project.rs"]
mod project;
#[path = "engine/projectile.rs"]
mod projectile;
#[path = "engine/promises.rs"]
mod promises;
#[path = "engine/properties.rs"]
mod properties;
#[path = "engine/reports.rs"]
mod reports;
#[path = "engine/resources.rs"]
mod resources;
#[path = "engine/sandbox.rs"]
mod sandbox;
#[path = "engine/saving.rs"]
mod saving;
#[path = "engine/services.rs"]
mod services;
#[path = "../../compiler/tests/cases/shelves.rs"]
mod shelves;
#[path = "engine/step.rs"]
mod step;
#[path = "../../compiler/tests/cases/support.rs"]
mod support;
#[path = "../../compiler/tests/cases/terms.rs"]
mod terms;
#[path = "engine/tools.rs"]
mod tools;
#[path = "engine/travel.rs"]
mod travel;
#[path = "../../compiler/tests/cases/weak.rs"]
mod weak;
#[path = "engine/weak_pins.rs"]
mod weak_pins;
#[path = "engine/widget.rs"]
mod widget;
#[path = "engine/widget_animations.rs"]
mod widget_animations;
#[path = "engine/words.rs"]
mod words;
#[path = "engine/wrap.rs"]
mod wrap;

use engine::{generated, repository};
use launch::godot;

use builder::{Profile, Store, StoreError, install};
use compiler::{BoundaryType, Export, Input, compile};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};
use support::{Made, Outcome};

/// Run the case `name` of the consumers in a headless engine project that loads the generation
/// and return everything the engine printed.
fn run(project: &Path, name: &str) -> Made<String> {
    run_with(project, (name, ""))
}

/// The same, with the word the case is given.
fn run_with(project: &Path, case: (&str, &str)) -> Made<String> {
    fixtures::prepare(project, case)?;
    let log = project.join("engine.log");
    let sink = fs::File::create(&log)?;
    let mut child = Command::new(godot()?)
        .args(["--headless", "--path"])
        .arg(project)
        .stdin(Stdio::null())
        .stdout(sink.try_clone()?)
        .stderr(sink)
        .spawn()?;
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if started.elapsed() > Duration::from_secs(120) {
            // The console wrapper starts the engine as a process of its own.
            #[cfg(windows)]
            {
                let pid = child.id().to_string();
                let _ended = Command::new("taskkill.exe")
                    .args(["/PID", &pid, "/T", "/F"])
                    .status();
            }
            let _killed = child.kill();
            child.wait()?;
            let log = log.to_string_lossy();
            return Err(["the engine did not finish; see ", &log].concat().into());
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let said = fs::read_to_string(&log)?.replace("\r\n", "\n");
    if !status.success() {
        let status = status.to_string();
        return Err(["the engine ended with ", &status, "\n", &said]
            .concat()
            .into());
    }
    Ok(said)
}

/// Tests that build into the same store take turns; running them is parallel.
/// This one is of the store built for debugging, which most tests use.
static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
static RELEASE_TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The turn of the store of `profile`.
fn turn(profile: Profile) -> Made<std::sync::MutexGuard<'static, ()>> {
    let lock = match profile {
        Profile::Debug => &TURN,
        Profile::Release => &RELEASE_TURN,
    };
    lock.lock()
        .map_err(|_| "the store lock was poisoned".into())
}

/// The store every engine test of one profile builds into, so that its
/// dependencies are compiled once.
fn store_of(profile: Profile) -> Made<Store> {
    let root = match profile {
        Profile::Debug => "target/game-store-debug",
        Profile::Release => "target/game-store-release",
    };
    Ok(Store::open(&repository().join(root))?)
}

#[test]
fn a_game_lints_the_corpus_without_a_warning() -> support::Outcome {
    let _turn = turn(Profile::Debug)?;
    let store = store_of(Profile::Debug)?;
    store.build(&generated()?, Profile::Debug, &AtomicBool::new(false))?;
    lint::clean(&repository().join("target/game-store-debug"))
}

/// The corpus built for debugging and installed in a project named `name`.
fn installed(name: &str) -> Made<PathBuf> {
    let _turn = TURN.lock().map_err(|_| "the store lock was poisoned")?;
    let generated = generated()?;
    let store = store_of(Profile::Debug)?;
    let built = store.build(&generated, Profile::Debug, &AtomicBool::new(false))?;
    let project = repository().join(["target/game-project-", name].concat());
    launch::clear(&project)?;
    install(&built.generation, &project)?;
    Ok(project)
}

/// Build the corpus with `profile`, load it in the engine and check what the
/// graphs say. Both profiles must print exactly the same.
fn check(profile: Profile, name: &str) -> Outcome {
    let turn = turn(profile)?;
    let generated = generated()?;
    let store = store_of(profile)?;
    let built = store.build(&generated, profile, &AtomicBool::new(false))?;
    store.activate(&built.generation)?;
    assert_eq!(store.active()?, Some(built.generation.clone()));

    let project = repository().join(["target/game-project-", name].concat());
    launch::clear(&project)?;
    install(&built.generation, &project)?;
    // Only building takes turns: the engines run side by side.
    drop(turn);
    let printed = run(&project, "basic")?;
    for expected in [
        "ADD 5",
        "TWICE 42",
        "CHOOSE 1 2",
        "PICK 10 20 30",
        "SUM 10",
        "SQUARE 9",
        "SCALE 4.5",
        "COLLECT [2, 9]",
        "hello from the graph",
        "WIDE 0",
        "BIG 0",
        "HURT 6.0",
        "REREAD 1014",
        "HEARD 4.0",
        "STRIKE 4.5",
        "HEARD 1.5",
        "GONE 0.0",
        "FOREVER 0",
        "a\"b\\c{}\n\u{e9}\u{1F600}\t",
        "AGAIN 2",
        "hit seen",
        "BEFORE -1.0",
        "after the wait",
        "AFTER 2.5",
    ] {
        assert!(
            printed.contains(expected),
            "missing `{expected}` in:\n{printed}"
        );
    }
    assert_eq!(
        printed.matches("Frameworks fault Overflow").count(),
        2,
        "in:\n{printed}"
    );
    assert_eq!(
        printed.matches("Frameworks fault Depth").count(),
        1,
        "in:\n{printed}"
    );
    Ok(())
}

#[test]
fn the_debug_library_runs_in_the_engine_as_the_graph_says() -> Outcome {
    check(Profile::Debug, "debug")
}

#[test]
fn the_release_library_runs_in_the_engine_as_the_graph_says() -> Outcome {
    check(Profile::Release, "release")
}

#[test]
fn waits_resume_in_creation_order_overflow_faults_and_a_destroyed_owner_never_resumes() -> Outcome {
    let project = installed("waits")?;
    let printed = run(&project, "waits")?;
    // 17 arrivals at one wait with room for 16: the last one faults at the
    // wait node, once, and the sixteen before it still resume.
    assert_eq!(
        printed.matches("Frameworks fault Capacity").count(),
        1,
        "{printed}"
    );
    assert_eq!(printed.matches("hit seen").count(), 18, "{printed}");
    // The owner that was freed while its wait was pending never resumes and
    // reports nothing: 16 resumptions, all of them the survivor's.
    assert_eq!(printed.matches("after the wait").count(), 16, "{printed}");
    // Same-step continuations resume in creation order: the last one to run
    // is the sixteenth that was armed, which carried 15.
    assert!(printed.contains("LAST 15.0"), "{printed}");
    Ok(())
}

#[test]
fn a_paused_tree_does_not_advance_a_wait_and_it_resumes_when_the_tree_runs_again() -> Outcome {
    let project = installed("paused")?;
    let printed = run(&project, "paused")?;
    let pause = printed.find("MARK_PAUSED").ok_or("the pause never ended")?;
    let resumed = printed
        .find("after the wait")
        .ok_or("the wait never resumed")?;
    assert!(
        resumed > pause,
        "the wait ran while the tree was paused: {printed}"
    );
    assert!(printed.contains("MARK_END"), "{printed}");
    Ok(())
}

/// Recursions with four hundred live integers, with a structure passed by
/// value and through a signal: each ends in one fault, never in a crash, and
/// the next call is served.
#[test]
fn deep_recursions_of_every_shape_fault_and_the_next_call_is_served() -> Outcome {
    let project = installed("frames")?;
    let printed = run(&project, "frames")?;
    for expected in [
        "SPREAD 2400",
        "DEEP_SPREAD 0 true",
        "SPREAD_AGAIN 1200",
        "CARRIED 3",
        "DEEP_CARRIED 0 true",
        "CARRIED_AGAIN 4",
        "ECHOED 4",
    ] {
        assert!(
            printed.contains(expected),
            "missing `{expected}` in:\n{printed}"
        );
    }
    let stopped = printed.matches("Frameworks fault Stack").count()
        + printed.matches("Frameworks fault Depth").count();
    assert_eq!(stopped, 3, "in:\n{printed}");
    Ok(())
}

/// What was saved before the first wait and read only after the second is
/// what it was, while a new read of the member sees what changed since.
#[test]
fn a_value_saved_before_two_waits_is_the_one_read_after_them() -> Outcome {
    let project = installed("captures")?;
    let printed = run(&project, "captures")?;
    assert!(printed.contains("KEPT 37 NOW 100"), "{printed}");
    Ok(())
}

/// `generated` with the listener of `KILLER` in the same library.
fn with_killer(mut generated: compiler::Generated) -> Made<compiler::Generated> {
    generated.files.push(compiler::SourceFile {
        path: String::from("src/killer.rs"),
        text: String::from(KILLER),
    });
    let lib = generated
        .files
        .iter_mut()
        .find(|file| file.path == "src/lib.rs")
        .ok_or("no lib.rs")?;
    lib.text = lib
        .text
        .replace("mod functions;\n", "mod functions;\nmod killer;\n");
    Ok(generated)
}

/// The owners document built for debugging and installed in a project named
/// `name`.
fn owned(name: &str) -> Made<PathBuf> {
    let _turn = TURN.lock().map_err(|_| "the store lock was poisoned")?;
    let authoring = owners::document()?;
    let generated = with_killer(compile(&Input::capture(&authoring, |_| None)?)?)?;
    let built =
        store_of(Profile::Debug)?.build(&generated, Profile::Debug, &AtomicBool::new(false))?;
    let project = repository().join(["target/game-project-", name].concat());
    launch::clear(&project)?;
    install(&built.generation, &project)?;
    Ok(project)
}

fn expect(printed: &str, lines: &[&str]) {
    for expected in lines {
        assert!(
            printed.contains(expected),
            "missing `{expected}` in:\n{printed}"
        );
    }
}

/// A receiver is checked before it is called, and whoever is freed by what it
/// called runs no further node and is never bound again.
#[test]
fn a_call_checks_its_receiver_and_an_owner_freed_by_what_it_called_goes_no_further() -> Outcome {
    let project = owned("owners")?;
    let printed = run(&project, "owners")?;
    expect(
        &printed,
        &[
            "NULL 0 Null",
            "WRONG 0 Null",
            "GOOD 17 [] -1",
            "FREED 0 Freed",
            "LEFT false []",
            "TWICE false",
        ],
    );
    assert_eq!(printed.matches("LEFT false []").count(), 2, "{printed}");
    for never in ["after poke", "after emit", "resumed"] {
        assert!(!printed.contains(never), "`{never}` in:\n{printed}");
    }
    // An object of another class does not get past the boundary.
    assert_eq!(printed.matches("cannot convert to class").count(), 1);
    assert_eq!(printed.matches("Frameworks fault ").count(), 3, "{printed}");
    Ok(())
}

/// The queries say what became of the last call: a listener that failed inside
/// an emitter that succeeded does not stand for the emitter.
#[test]
fn the_boundary_says_what_became_of_the_call_that_just_returned() -> Outcome {
    let project = owned("reports")?;
    let printed = run(&project, "reports")?;
    expect(
        &printed,
        &[
            "ZERO 0 []",
            "BAD 0 InvalidEnum true",
            "AGAIN 0 [] -1",
            // The listener ran up to its fault, once.
            "ANNOUNCED [] -1 2",
            "THEN Overflow true 1",
        ],
    );
    for (kind, times) in [("InvalidEnum", 1), ("Overflow", 2)] {
        let fault = ["Frameworks fault ", kind, " at site "].concat();
        assert_eq!(printed.matches(&fault).count(), times, "{printed}");
    }
    Ok(())
}

/// Two waits woken together resume in one step, and what the first arms while
/// it runs waits for a later step, even for no time.
#[test]
fn what_a_continuation_arms_runs_only_after_the_owner_processes_again() -> Outcome {
    let project = owned("order")?;
    let printed = run(&project, "order")?;
    let at = |text: &str| {
        printed
            .find(text)
            .ok_or_else(|| ["missing ", text, " in:\n", &printed].concat())
    };
    assert!(!printed.contains("ERROR"), "{printed}");
    let (first, second, later) = (at("A resumed")?, at("B resumed")?, at("A later")?);
    assert!(first < second && second < later, "{printed}");
    let between = |from: usize, to: usize| printed.get(from..to).map(|held| held.contains("PASS"));
    assert_eq!(between(first, second), Some(false), "{printed}");
    assert_eq!(between(second, later), Some(true), "{printed}");
    Ok(())
}

/// A number below zero everywhere a constant is written, in a library built
/// with warnings denied.
#[test]
fn a_number_below_zero_is_built_wherever_it_is_written() -> Outcome {
    let project = {
        let _turn = TURN.lock().map_err(|_| "the store lock was poisoned")?;
        let authoring = below::document()?;
        let generated = compile(&Input::capture(&authoring, |_| None)?)?;
        let store = store_of(Profile::Debug)?;
        let built = store.build(&generated, Profile::Debug, &AtomicBool::new(false))?;
        let project = repository().join("target/game-project-below");
        launch::clear(&project)?;
        install(&built.generation, &project)?;
        project
    };
    let printed = run(&project, "below")?;
    expect(&printed, &["BELOW [-520.0, -4.0, -7, -3, -9.0, true, -9]"]);
    Ok(())
}

/// Modules of one returned literal, each with the imports its code needs and no
/// others, built with warnings denied; then all of them in one library, whose
/// values are the literals byte for byte.
#[test]
fn literals_that_read_like_imported_names_are_built_and_returned_as_written() -> Outcome {
    let project = {
        let _turn = TURN.lock().map_err(|_| "the store lock was poisoned")?;
        let store = store_of(Profile::Debug)?;
        let built = |authoring: &visual::authoring::Authoring| -> Made<builder::Generation> {
            let generated = compile(&Input::capture(authoring, |_| None)?)?;
            let built = store.build(&generated, Profile::Debug, &AtomicBool::new(false))?;
            Ok(built.generation)
        };
        for term in terms::TERMS {
            built(&terms::returning(term)?)
                .map_err(|error| [term, ": ", &error.to_string()].concat())?;
        }
        let project = repository().join("target/game-project-terms");
        launch::clear(&project)?;
        install(&built(&terms::every()?)?, &project)?;
        project
    };
    let count = terms::TERMS.len().to_string();
    let printed = run_with(&project, ("terms", &count))?;
    for (at, term) in terms::TERMS.iter().enumerate() {
        let digit = |nibble: u8| char::from_digit(u32::from(nibble), 16);
        let hex: String = term
            .bytes()
            .flat_map(|byte| [digit(byte >> 4), digit(byte & 15)])
            .flatten()
            .collect();
        let line = ["SAY ", &at.to_string(), " ", &hex, "."].concat();
        expect(&printed, &[&line]);
    }
    expect(&printed, &["SIZED 2"]);
    Ok(())
}

#[test]
fn recursion_with_large_frames_faults_on_the_stack_margin_and_the_engine_keeps_running() -> Outcome
{
    let project = installed("stack")?;
    let printed = run(&project, "stack")?;
    assert_eq!(
        printed.matches("Frameworks fault Stack").count(),
        1,
        "{printed}"
    );
    assert!(
        printed.contains("HEAVY 0") && printed.contains("STILL_RUNNING"),
        "{printed}"
    );
    Ok(())
}

#[test]
fn the_boundary_keeps_the_depth_limit_for_leaf_calls_refuses_non_finite_floats_and_says_why_it_failed()
-> Outcome {
    let project = installed("boundary")?;
    let printed = run(&project, "boundary")?;
    for expected in [
        // 1,023 activations and one leaf call at depth 1,023: inside the limit.
        "ROOM 1 []",
        // One more activation: the call of the leaf function is the one that
        // goes over, exactly as if the leaf had a guard of its own.
        "EDGE 0 [Depth] true",
        "SHALLOW 1 []",
        "NAN 0.0 [NotFinite]",
        // What the engine holds as 0.1 comes back as the same number.
        "TENTH true []",
        // Finite as it arrives; three times it is not.
        "WIDE 0.0 [NotFinite]",
        "INF 0.0 [NotFinite]",
        // A real zero is not a failure.
        "ZERO 0.0 []",
        "BIG 0 [Overflow]",
        "PLAIN 9 []",
    ] {
        assert!(
            printed.contains(expected),
            "missing `{expected}` in:\n{printed}"
        );
    }
    Ok(())
}

#[test]
fn a_wait_of_no_time_resumes_at_the_next_processing_step_never_in_the_same_one() -> Outcome {
    let project = installed("stages")?;
    let printed = run(&project, "stages")?;
    let at = |text: &str| printed.find(text);
    let (Some(a), Some(b), Some(c)) = (at("stage A"), at("stage B"), at("stage C")) else {
        return Err(["a stage never ran in:\n", &printed].concat().into());
    };
    assert!(a < b && b < c, "{printed}");
    // A is emitted from a script that ran before the actor in the frame, so
    // the actor's own next step may be that same frame. What the first
    // resumption arms is another matter: it waits for a later step.
    let between = printed.get(b..c).ok_or("no text between the stages")?;
    assert!(
        between.contains("FRAME"),
        "two resumptions shared one processing step: {printed}"
    );
    Ok(())
}

#[test]
fn every_listener_hears_a_signal_even_when_one_calls_back_into_the_emitter() -> Outcome {
    let project = installed("reentry")?;
    let printed = run(&project, "reentry")?;
    let order: Vec<&str> = printed
        .lines()
        .filter(|line| {
            ["FIRST", "SECOND", "INNER", "OUTER", "READY_AGAIN"]
                .iter()
                .any(|tag| line.starts_with(tag))
        })
        .collect();
    assert_eq!(
        order,
        [
            "FIRST 4.0",
            "FIRST 1.0",
            "SECOND 1.0",
            "INNER 5.0",
            "SECOND 4.0",
            "OUTER 5.0",
            "FIRST 1.0",
            "SECOND 1.0",
            "READY_AGAIN 4.0",
        ],
        "{printed}"
    );
    assert!(!printed.contains("Frameworks fault"), "{printed}");
    Ok(())
}

/// The scene a game of its own starts with: it uses the library the way any
/// script of a game does and ends itself.
#[test]
fn the_main_scene_of_a_project_of_its_own_runs_against_the_installed_library() -> Outcome {
    let project = installed("own")?;
    fs::write(
        project.join("project.godot"),
        "config_version=5\n\n[application]\nconfig/name=\"own\"\nrun/main_scene=\"res://main.tscn\"\n",
    )?;
    fs::write(
        project.join("main.tscn"),
        "[gd_scene format=3]\n\n[node name=\"Main\" type=\"OwnMain\"]\n",
    )?;
    fixtures::place(&project)?;
    let log = project.join("engine.log");
    let sink = fs::File::create(&log)?;
    let status = Command::new(godot()?)
        .args(["--headless", "--quit-after", "600", "--path"])
        .arg(&project)
        .stdin(Stdio::null())
        .stdout(sink.try_clone()?)
        .stderr(sink)
        .status()?;
    let printed = fs::read_to_string(log)?.replace("\r\n", "\n");
    assert!(status.success(), "{printed}");
    assert!(printed.contains("MAIN ADD 42"), "{printed}");
    assert!(printed.contains("MAIN HURT 8.0"), "{printed}");
    Ok(())
}

/// Division, conversions and lazy choices, built with `profile` and run in the
/// engine. Both profiles must say the same.
fn numbers(profile: Profile, name: &str) -> Outcome {
    let turn = turn(profile)?;
    let generated = generated()?;
    let store = store_of(profile)?;
    let built = store.build(&generated, profile, &AtomicBool::new(false))?;
    let project = repository().join(["target/game-project-", name].concat());
    launch::clear(&project)?;
    install(&built.generation, &project)?;
    // Only building takes turns: the engines run side by side.
    drop(turn);
    let printed = run(&project, "numbers")?;
    for expected in [
        // Toward zero, and the remainder takes the sign of the dividend.
        "DIV -3 []",
        "REM -1 []",
        "DIVZERO 0 [DivideByZero]",
        "REMZERO 0 [DivideByZero]",
        "MINDIV 0 [Overflow]",
        "MINREM 0 []",
        // The fallback is for a zero divisor and for nothing else.
        "OR_ZERO 1 []",
        "OR_REAL 3 []",
        "OR_MIN 0 [Overflow]",
        "RATIO 1.5 []",
        "RATIO_ZERO 0.0 [DivideByZero]",
        "RATIO_NEGZERO 0.0 [DivideByZero]",
        "RATIO_NOTHING 0.0 [DivideByZero]",
        "RATIO_WIDE 0.0 [NotFinite]",
        "TRUNC -1 []",
        "FLOOR -2 []",
        "CEIL -1 []",
        "ROUND_UP 3 []",
        "ROUND_DOWN -3 []",
        "TRUNC_NEGZERO 0 []",
        "TRUNC_HUGE 0 [OutOfRange]",
        "FLOOR_HUGE 0 [OutOfRange]",
        "EDGE_BELOW 9223372036854774784 []",
        "EDGE 0 [OutOfRange]",
        "EDGE_LOW -9223372036854775808 []",
        // The division is not worked out for the divisor that would fault it.
        "GUARD_ZERO -1 []",
        "GUARD_REAL 3 []",
        "LENIENT_ZERO true []",
        "LENIENT_FIVE true []",
        "LENIENT_NO false []",
        "STRICT_ZERO false []",
        "STRICT_FIVE true []",
        "STRICT_NO false []",
    ] {
        assert!(
            printed.contains(expected),
            "missing `{expected}` in:\n{printed}"
        );
    }
    Ok(())
}

#[test]
fn numbers_behave_as_the_decisions_say_in_the_debug_library() -> Outcome {
    numbers(Profile::Debug, "numbers-debug")
}

#[test]
fn numbers_behave_as_the_decisions_say_in_the_release_library() -> Outcome {
    numbers(Profile::Release, "numbers-release")
}

/// A handler that waits for a signal of its own instance, built with `profile`.
fn gate(profile: Profile, name: &str) -> Outcome {
    let turn = turn(profile)?;
    let generated = generated()?;
    let store = store_of(profile)?;
    let built = store.build(&generated, profile, &AtomicBool::new(false))?;
    let project = repository().join(["target/game-project-", name].concat());
    launch::clear(&project)?;
    install(&built.generation, &project)?;
    // Only building takes turns: the engines run side by side.
    drop(turn);
    let printed = run(&project, "gate")?;
    let section = |from: &str, to: &str| -> Made<String> {
        let start = printed.find(from).ok_or("a phase never started")?;
        let end = printed.find(to).ok_or("a phase never ended")?;
        Ok(printed
            .get(start..end)
            .ok_or("no text between phases")?
            .to_string())
    };
    // Two arrivals wait; one emission wakes both, once each, in arrival order,
    // and the second emission finds nothing waiting.
    let twice = section("RELEASE_TWICE", "CANCEL")?;
    assert_eq!(twice.matches("opened").count(), 2, "{printed}");
    assert_eq!(printed.matches("knocked").count(), 5, "{printed}");
    // Canceled continuations never run and nothing is reported.
    let canceled = section("CANCEL", "SAME_STEP")?;
    assert_eq!(canceled.matches("opened").count(), 0, "{printed}");
    // Registered before the emission that completes it: not missed, and never
    // resumed inside the node that emitted.
    let same = section("SAME_STEP", "OWNER_FREED")?;
    assert_eq!(same.matches("opened").count(), 1, "{printed}");
    let (knocked, opened) = (same.find("knocked"), same.find("opened"));
    assert!(knocked < opened, "{printed}");
    // An owner freed while it waits never resumes, and nothing is reported.
    let freed = section("OWNER_FREED", "END")?;
    assert_eq!(freed.matches("knocked").count(), 1, "{printed}");
    assert_eq!(freed.matches("opened").count(), 0, "{printed}");
    assert!(!printed.contains("Frameworks fault"), "{printed}");
    Ok(())
}

#[test]
fn a_handler_waits_for_a_signal_of_its_instance_in_the_debug_library() -> Outcome {
    gate(Profile::Debug, "gate-debug")
}

#[test]
fn a_handler_waits_for_a_signal_of_its_instance_in_the_release_library() -> Outcome {
    gate(Profile::Release, "gate-release")
}

/// A class written by hand, built into the same library: the engine refuses
/// to free an emitting node from a script, so a listener that frees its
/// argument must be native code.
const KILLER: &str = r#"//! A listener that frees the object it is given.
use godot::prelude::*;

#[derive(GodotClass)]
#[class(init, base=Node)]
pub struct Killer {
    base: Base<Node>,
}

#[godot_api]
impl Killer {
    #[func]
    fn kill(&mut self, _amount: f64, victim: Gd<Node>) {
        victim.free();
    }

    #[func]
    fn finish(&mut self, victim: Gd<Node>) {
        victim.free();
    }
}
"#;

/// The two ways an emission can end an activation: the engine refuses it
/// (a fault) or a listener frees the emitter (a quiet end).
fn emission(profile: Profile, name: &str) -> Outcome {
    let turn = turn(profile)?;
    let generated = with_killer(generated()?)?;
    let store = store_of(profile)?;
    let built = store.build(&generated, profile, &AtomicBool::new(false))?;
    let project = repository().join(["target/game-project-", name].concat());
    launch::clear(&project)?;
    install(&built.generation, &project)?;
    // Only building takes turns: the engines run side by side.
    drop(turn);
    let printed = run(&project, "refused")?;
    for expected in [
        // Freed by a listener: the rest of the method never runs, so the
        // result is the default, and nothing is reported (ADR decision 7).
        "GONE 0.0 [] false",
        // Refused by the engine: a fault at the emit node. What was done
        // before it stays done.
        "BLOCKED 0.0 [Signal]",
        // Nobody listens: the engine answers "unavailable", which is no fault.
        "AFTER 5.0 []",
    ] {
        assert!(
            printed.contains(expected),
            "missing `{expected}` in:\n{printed}"
        );
    }
    assert_eq!(
        printed.matches("Frameworks fault").count(),
        1,
        "only the refused emission is reported:\n{printed}"
    );
    Ok(())
}

#[test]
fn an_emission_the_engine_refuses_faults_and_one_that_frees_the_emitter_ends_quietly_in_the_debug_library()
-> Outcome {
    emission(Profile::Debug, "emission-debug")
}

#[test]
fn an_emission_the_engine_refuses_faults_and_one_that_frees_the_emitter_ends_quietly_in_the_release_library()
-> Outcome {
    emission(Profile::Release, "emission-release")
}

/// The corpus with a line printed every time `traced` really runs.
fn probed() -> Made<compiler::Generated> {
    let mut generated = generated()?;
    let file = generated
        .files
        .iter_mut()
        .find(|file| file.path == "src/functions.rs")
        .ok_or("no functions")?;
    let head = file
        .text
        .find("pub fn traced_")
        .ok_or("no traced function")?;
    let body = file.text.get(head..).and_then(|rest| rest.find("{\n"));
    let at = head + body.ok_or("no body")? + 2;
    file.text
        .insert_str(at, "crate::support::print(\"TRACED\");\n");
    Ok(generated)
}

#[test]
fn a_producer_shared_with_a_side_runs_exactly_once() -> Outcome {
    let generated = probed()?;
    let turn = TURN.lock().map_err(|_| "the store lock was poisoned")?;
    let store = store_of(Profile::Debug)?;
    let built = store.build(&generated, Profile::Debug, &AtomicBool::new(false))?;
    let project = repository().join("target/game-project-probe");
    launch::clear(&project)?;
    install(&built.generation, &project)?;
    drop(turn);
    let printed = run(&project, "shared")?;
    let mut cases = Vec::new();
    let mut runs = 0;
    for line in printed.lines() {
        if line == "TRACED" {
            runs += 1;
        } else if let Some(case) = line.strip_prefix("CASE ") {
            cases.push((case, runs));
            runs = 0;
        }
    }
    let expected = [
        ("side 2", 1),
        ("shared 4", 1),
        ("side 0", 0),
        ("shared 2", 1),
        ("nested 5", 1),
        ("nested 3", 1),
        ("nested 3", 1),
        ("nested 3", 1),
        ("looped 8", 3),
        ("macro 8", 2),
        ("macro 4", 2),
    ];
    assert_eq!(cases, expected, "in:\n{printed}");
    Ok(())
}

/// Change the first export `pick` accepts.
fn alter(api: &mut [Export], pick: fn(&mut Export) -> bool) -> Outcome {
    if api.iter_mut().any(pick) {
        Ok(())
    } else {
        Err("the corpus has nothing to alter".into())
    }
}

#[test]
fn a_library_without_the_surface_it_promises_is_neither_published_nor_activated() -> Outcome {
    let good = generated()?;
    let _turn = TURN.lock().map_err(|_| "the store lock was poisoned")?;
    let root = repository().join("target/game-store-two");
    launch::clear(&root)?;
    let store = Store::open(&root)?;
    let missing: fn(&mut Export) -> bool = |export| match export {
        Export::Class { name, .. } => {
            name.push_str("Absent");
            true
        }
        _ => false,
    };
    let returns: fn(&mut Export) -> bool = |export| match export {
        Export::Method { result, .. } if *result == BoundaryType::Int => {
            *result = BoundaryType::Text;
            true
        }
        _ => false,
    };
    let signals: fn(&mut Export) -> bool = |export| match export {
        Export::Signal { args, .. } => {
            args.push(BoundaryType::Bool);
            true
        }
        _ => false,
    };
    for wrong in [missing, returns, signals] {
        let mut program = good.clone();
        alter(&mut program.api, wrong)?;
        let outcome = store.build(&program, Profile::Debug, &AtomicBool::new(false));
        assert!(
            matches!(outcome, Err(StoreError::Rejected(_))),
            "{outcome:?}"
        );
        assert_eq!(store.active()?, None);
        assert_eq!(fs::read_dir(root.join("generations"))?.count(), 0);
    }
    let built = store.build(&good, Profile::Debug, &AtomicBool::new(false))?;
    assert!(!built.reused);
    Ok(())
}
