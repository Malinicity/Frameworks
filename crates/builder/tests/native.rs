//! Generated libraries, built by Cargo and loaded by the real engine.

#[path = "../../compiler/tests/cases/corpus.rs"]
mod corpus;
mod engine;
#[path = "engine/launch.rs"]
mod launch;
#[path = "../../compiler/tests/cases/support.rs"]
mod support;

use engine::{generated, repository};
use launch::{godot, prepare};

use builder::{Profile, Store, install};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};
use support::{Made, Outcome};

/// Run `script` in a headless engine project that loads the generation and
/// return everything the engine printed.
fn run(project: &Path, script: &str) -> Made<String> {
    prepare(project, script)?;
    let log = project.join("engine.log");
    let sink = fs::File::create(&log)?;
    let mut child = Command::new(godot()?)
        .args(["--headless", "--path"])
        .arg(project)
        .args(["--script", "res://check.gd"])
        .stdin(Stdio::null())
        .stdout(sink.try_clone()?)
        .stderr(sink)
        .spawn()?;
    let started = Instant::now();
    while child.try_wait()?.is_none() {
        if started.elapsed() > Duration::from_secs(120) {
            child.kill()?;
            return Err("the engine did not finish".into());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(fs::read_to_string(log)?.replace("\r\n", "\n"))
}

const SCRIPT: &str = r#"extends SceneTree
var waiter
var elapsed = 0.0
var hurt = false
func _initialize():
	print("ADD ", Functions.add(2, 3))
	print("TWICE ", Functions.twice(21))
	print("CHOOSE ", Functions.choose(true, 1, 2), " ", Functions.choose(false, 1, 2))
	print("PICK ", Functions.pick(0), " ", Functions.pick(1), " ", Functions.pick(2))
	print("SUM ", Functions.sum_to_five())
	print("SQUARE ", Functions.square(3))
	print("SCALE ", Functions.scale(3, 1.5))
	print("COLLECT ", Functions.collect(7, 9))
	Functions.say("hello from the graph")
	print("WIDE ", Functions.add(9223372036854775807, 1))
	print("BIG ", Functions.square(4294967296))
	print("FOREVER ", Functions.forever(1))
	print("AGAIN ", Functions.add(1, 1))
	Functions.type_()
	var actor = Actor.new()
	actor.hit.connect(func(amount): print("HEARD ", amount))
	print("HURT ", actor.hurt(4.0))
	print("STRIKE ", Functions.strike(actor, 1.5))
	print("GONE ", Functions.strike(null, 1.0))
	actor.free()
	waiter = Actor.new()
	root.add_child(waiter)
func _process(delta):
	elapsed += delta
	if not hurt and elapsed > 0.1:
		hurt = true
		waiter.hurt(2.5)
		print("BEFORE ", waiter.remembered())
		elapsed = 0.0
	if hurt and elapsed > 0.5:
		print("AFTER ", waiter.remembered())
		return true
	return false
"#;

/// Tests that build into the same store take turns; running them is parallel.
static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The corpus built for debugging and installed in a project named `name`.
fn installed(name: &str) -> Made<PathBuf> {
    let _turn = TURN.lock().map_err(|_| "the store lock was poisoned")?;
    let generated = generated()?;
    let store = Store::open(&repository().join("target/game-store-debug"))?;
    let built = store.build(&generated, Profile::Debug, &AtomicBool::new(false))?;
    let project = repository().join(["target/game-project-", name].concat());
    fs::create_dir_all(&project)?;
    install(&built.generation, &project)?;
    Ok(project)
}

/// Build the corpus with `profile`, load it in the engine and check what the
/// graphs say. Both profiles must print exactly the same.
fn check(profile: Profile, name: &str) -> Outcome {
    let _turn = TURN.lock().map_err(|_| "the store lock was poisoned")?;
    let generated = generated()?;
    let store = Store::open(&repository().join(["target/game-store-", name].concat()))?;
    let built = store.build(&generated, profile, &AtomicBool::new(false))?;
    store.activate(&built.generation)?;
    assert_eq!(store.active()?, Some(built.generation.clone()));

    let project = repository().join(["target/game-project-", name].concat());
    fs::create_dir_all(&project)?;
    install(&built.generation, &project)?;
    let printed = run(&project, SCRIPT)?;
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

const WAITS: &str = r#"extends SceneTree
var crowd
var doomed
var frames = 0
var elapsed = 0.0
func _initialize():
	crowd = Actor.new()
	doomed = Actor.new()
	root.add_child(crowd)
	root.add_child(doomed)
func _process(delta):
	frames += 1
	if frames == 3:
		for index in 17:
			crowd.hurt(float(index))
		doomed.hurt(1.0)
		doomed.free()
	if frames > 3:
		elapsed += delta
	if elapsed > 0.6:
		print("LAST ", crowd.remembered())
		return true
	return false
"#;

#[test]
fn waits_resume_in_creation_order_overflow_faults_and_a_destroyed_owner_never_resumes() -> Outcome {
    let project = installed("waits")?;
    let printed = run(&project, WAITS)?;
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

const PAUSED: &str = r#"extends SceneTree
var actor
var frames = 0
var elapsed = 0.0
var released = false
func _initialize():
	actor = Actor.new()
	root.add_child(actor)
func _process(delta):
	frames += 1
	if frames == 3:
		actor.hurt(1.0)
		paused = true
	if frames > 3:
		elapsed += delta
	if not released and elapsed > 0.4:
		print("MARK_PAUSED")
		released = true
		paused = false
		elapsed = 0.0
	if released and elapsed > 0.4:
		print("MARK_END")
		return true
	return false
"#;

#[test]
fn a_paused_tree_does_not_advance_a_wait_and_it_resumes_when_the_tree_runs_again() -> Outcome {
    let project = installed("paused")?;
    let printed = run(&project, PAUSED)?;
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

const STACK: &str = "extends SceneTree\nfunc _initialize():\n\tprint(\"HEAVY \", Functions.heavy(1))\n\tprint(\"STILL_RUNNING\")\n\tquit()\n";

#[test]
fn recursion_with_large_frames_faults_on_the_stack_margin_and_the_engine_keeps_running() -> Outcome
{
    let project = installed("stack")?;
    let printed = run(&project, STACK)?;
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

const BOUNDARY: &str = r#"extends SceneTree
func _initialize():
	print("ROOM ", Functions.descend(1022), " [", Functions.fault_kind(), "]")
	print("EDGE ", Functions.descend(1023), " [", Functions.fault_kind(), "] ", Functions.fault_site() >= 0)
	print("SHALLOW ", Functions.descend(5), " [", Functions.fault_kind(), "]")
	print("NAN ", Functions.scale(3, NAN), " [", Functions.fault_kind(), "]")
	print("WIDE ", Functions.scale(3, 1.0e39), " [", Functions.fault_kind(), "]")
	print("INF ", Functions.scale(3, INF), " [", Functions.fault_kind(), "]")
	print("ZERO ", Functions.scale(0, 1.5), " [", Functions.fault_kind(), "]")
	print("BIG ", Functions.square(4294967296), " [", Functions.fault_kind(), "]")
	print("PLAIN ", Functions.square(3), " [", Functions.fault_kind(), "]")
	quit()
"#;

#[test]
fn the_boundary_keeps_the_depth_limit_for_leaf_calls_refuses_non_finite_floats_and_says_why_it_failed()
-> Outcome {
    let project = installed("boundary")?;
    let printed = run(&project, BOUNDARY)?;
    for expected in [
        // 1,023 activations and one leaf call at depth 1,023: inside the limit.
        "ROOM 1 []",
        // One more activation: the call of the leaf function is the one that
        // goes over, exactly as if the leaf had a guard of its own.
        "EDGE 0 [Depth] true",
        "SHALLOW 1 []",
        "NAN 0.0 [NotFinite]",
        // Finite as a double, not as an f32: narrowed at the boundary.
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

const STAGES: &str = r#"extends SceneTree
var actor
var frames = 0
func _initialize():
	actor = Actor.new()
	root.add_child(actor)
func _process(_delta):
	frames += 1
	print("FRAME ", frames)
	if frames == 3:
		actor.pulse()
	return frames > 12
"#;

#[test]
fn a_wait_of_no_time_resumes_at_the_next_processing_step_never_in_the_same_one() -> Outcome {
    let project = installed("stages")?;
    let printed = run(&project, STAGES)?;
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

const REENTRY: &str = r#"extends SceneTree
var actor
var again = true
func _initialize():
	actor = Actor.new()
	actor.hit.connect(func(amount):
		print("FIRST ", amount)
		if again:
			again = false
			print("INNER ", actor.hurt(1.0)))
	actor.hit.connect(func(amount): print("SECOND ", amount))
	print("OUTER ", actor.hurt(4.0))
	root.add_child(actor)
	root.remove_child(actor)
	root.add_child(actor)
	print("READY_AGAIN ", actor.hurt(1.0))
	quit()
"#;

#[test]
fn every_listener_hears_a_signal_even_when_one_calls_back_into_the_emitter() -> Outcome {
    let project = installed("reentry")?;
    let printed = run(&project, REENTRY)?;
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
const MAIN_SCRIPT: &str = "extends Node\nfunc _ready():\n\tprint(\"MAIN ADD \", Functions.add(40, 2))\n\tvar actor = Actor.new()\n\tadd_child(actor)\n\tprint(\"MAIN HURT \", actor.hurt(2.0))\n\tget_tree().quit()\n";

#[test]
fn the_main_scene_of_a_project_of_its_own_runs_against_the_installed_library() -> Outcome {
    let project = installed("own")?;
    fs::write(
        project.join("project.godot"),
        "config_version=5\n\n[application]\nconfig/name=\"own\"\nrun/main_scene=\"res://main.tscn\"\n",
    )?;
    fs::write(project.join("main.gd"), MAIN_SCRIPT)?;
    fs::write(
        project.join("main.tscn"),
        "[gd_scene load_steps=2 format=3]\n\n[ext_resource type=\"Script\" path=\"res://main.gd\" id=\"1\"]\n\n[node name=\"Main\" type=\"Node\"]\nscript = ExtResource(\"1\")\n",
    )?;
    fs::create_dir_all(project.join(".godot"))?;
    fs::write(
        project.join(".godot/extension_list.cfg"),
        "res://frameworks_game.gdextension\n",
    )?;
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

const NUMBERS: &str = r#"extends SceneTree
func show(label, value):
	print(label, " ", value, " [", Functions.fault_kind(), "]")
func _initialize():
	var low = -9223372036854775807 - 1
	show("DIV", Functions.divide(-7, 2))
	show("REM", Functions.rest(-7, 2))
	show("DIVZERO", Functions.divide(7, 0))
	show("REMZERO", Functions.rest(7, 0))
	show("MINDIV", Functions.divide(low, -1))
	show("MINREM", Functions.rest(low, -1))
	show("OR_ZERO", Functions.divide_or(7, 0, 1))
	show("OR_REAL", Functions.divide_or(7, 2, 1))
	show("OR_MIN", Functions.divide_or(low, -1, 1))
	show("RATIO", Functions.ratio(3.0, 2.0))
	show("RATIO_ZERO", Functions.ratio(1.0, 0.0))
	show("RATIO_NEGZERO", Functions.ratio(1.0, -0.0))
	show("RATIO_NOTHING", Functions.ratio(0.0, 0.0))
	show("RATIO_WIDE", Functions.ratio(3.0e38, 0.01))
	show("TRUNC", Functions.truncate(-1.9))
	show("FLOOR", Functions.floor(-1.9))
	show("CEIL", Functions.ceiling(-1.9))
	show("ROUND_UP", Functions.round(2.5))
	show("ROUND_DOWN", Functions.round(-2.5))
	show("TRUNC_NEGZERO", Functions.truncate(-0.0))
	show("TRUNC_HUGE", Functions.truncate(9.3e18))
	show("FLOOR_HUGE", Functions.floor(-9.3e18))
	show("EDGE_BELOW", Functions.truncate(9223371487098961920.0))
	show("EDGE", Functions.truncate(9223372036854775808.0))
	show("EDGE_LOW", Functions.truncate(-9223372036854775808.0))
	show("GUARD_ZERO", Functions.guarded(7, 0))
	show("GUARD_REAL", Functions.guarded(7, 2))
	show("LENIENT_ZERO", Functions.lenient(0))
	show("LENIENT_FIVE", Functions.lenient(2))
	show("LENIENT_NO", Functions.lenient(3))
	show("STRICT_ZERO", Functions.strict(0))
	show("STRICT_FIVE", Functions.strict(2))
	show("STRICT_NO", Functions.strict(3))
	quit()
"#;

/// Division, conversions and lazy choices, built with `profile` and run in the
/// engine. Both profiles must say the same.
fn numbers(profile: Profile, name: &str) -> Outcome {
    let _turn = TURN.lock().map_err(|_| "the store lock was poisoned")?;
    let generated = generated()?;
    let store = Store::open(&repository().join(["target/game-store-", name].concat()))?;
    let built = store.build(&generated, profile, &AtomicBool::new(false))?;
    let project = repository().join(["target/game-project-", name].concat());
    fs::create_dir_all(&project)?;
    install(&built.generation, &project)?;
    let printed = run(&project, NUMBERS)?;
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
        "EDGE_BELOW 9223371487098961920 []",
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

const GATE: &str = r#"extends SceneTree
var gate
var step = 0
func _initialize():
	gate = Gate.new()
	root.add_child(gate)
func _process(_delta):
	step += 1
	if step == 1:
		gate.knock()
		gate.knock()
	elif step == 2:
		print("RELEASE_TWICE")
		gate.release()
		gate.release()
	elif step == 5:
		print("CANCEL")
		gate.knock()
		gate.drop_all()
		gate.release()
	elif step == 8:
		print("SAME_STEP")
		gate.knock_open()
	elif step == 10:
		print("OWNER_FREED")
		gate.knock()
		gate.free()
	elif step == 12:
		print("END")
	return step > 13
"#;

/// A handler that waits for a signal of its own instance, built with `profile`.
fn gate(profile: Profile, name: &str) -> Outcome {
    let _turn = TURN.lock().map_err(|_| "the store lock was poisoned")?;
    let generated = generated()?;
    let store = Store::open(&repository().join(["target/game-store-", name].concat()))?;
    let built = store.build(&generated, profile, &AtomicBool::new(false))?;
    let project = repository().join(["target/game-project-", name].concat());
    fs::create_dir_all(&project)?;
    install(&built.generation, &project)?;
    let printed = run(&project, GATE)?;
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
}
"#;

const REFUSED: &str = r#"extends SceneTree
func _initialize():
	var actor = Actor.new()
	var killer = Killer.new()
	actor.hit.connect(Callable(killer, "kill").bind(actor))
	print("GONE ", actor.hurt(4.0), " [", Functions.fault_kind(), "] ", is_instance_valid(actor))
	var other = Actor.new()
	other.set_block_signals(true)
	print("BLOCKED ", other.hurt(4.0), " [", Functions.fault_kind(), "]")
	other.set_block_signals(false)
	print("AFTER ", other.hurt(1.0), " [", Functions.fault_kind(), "]")
	quit()
"#;

/// The two ways an emission can end an activation: the engine refuses it
/// (a fault) or a listener frees the emitter (a quiet end).
fn emission(profile: Profile, name: &str) -> Outcome {
    let _turn = TURN.lock().map_err(|_| "the store lock was poisoned")?;
    let mut generated = generated()?;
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
    let store = Store::open(&repository().join(["target/game-store-", name].concat()))?;
    let built = store.build(&generated, profile, &AtomicBool::new(false))?;
    let project = repository().join(["target/game-project-", name].concat());
    fs::create_dir_all(&project)?;
    install(&built.generation, &project)?;
    let printed = run(&project, REFUSED)?;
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
