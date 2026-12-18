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
