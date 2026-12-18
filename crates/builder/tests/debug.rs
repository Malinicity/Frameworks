//! Real breakpoints, pause, continue and step in the engine running a
//! generated library, resolved through the library's PDB.

#[path = "../../compiler/tests/cases/corpus.rs"]
mod corpus;
mod engine;
#[path = "engine/launch.rs"]
mod launch;
#[path = "../../compiler/tests/cases/support.rs"]
mod support;

use builder::{Profile, Store, install};
use compiler::{Generated, Origin};
use debugger::{Breakpoint, Error, Launch, Local, ReceiverRole, Session, Stop};
use engine::{generated, repository};
use launch::{godot, prepare};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Duration;
use support::{Made, Outcome};

/// One installation of the corpus: what was compiled, its project, the folder
/// of its symbols, the sources it was built from and the installed library.
struct Installed {
    generated: Generated,
    project: PathBuf,
    symbols: PathBuf,
    root: PathBuf,
    library: PathBuf,
}

/// Build the corpus with symbols and install it in a project of its own.
fn installed(name: &str, script: &str) -> Made<Installed> {
    let generated = generated()?;
    let store = Store::open(&repository().join("target/game-store-debug"))?;
    let built = store.build(&generated, Profile::Debug, &AtomicBool::new(false))?;
    let project = repository().join(["target/game-project-", name].concat());
    launch::clear(&project)?;
    let library = install(&built.generation, &project)?;
    prepare(&project, script)?;
    let symbols = built
        .generation
        .library()
        .parent()
        .ok_or("no generation folder")?;
    let root = store.crate_dir(&generated, Profile::Debug);
    Ok(Installed {
        symbols: symbols.to_path_buf(),
        generated,
        project,
        root,
        library,
    })
}

fn launch_of(installed: &Installed, pause: Option<std::sync::Arc<AtomicBool>>) -> Made<Launch> {
    let project = &installed.project;
    Ok(Launch {
        program: godot()?,
        arguments: ["--headless", "--path"]
            .iter()
            .map(Into::into)
            .chain([project.as_os_str().to_owned()])
            .chain(["--script", "res://check.gd"].iter().map(Into::into))
            .collect(),
        log: project.join("engine.log"),
        library: Some(installed.library.clone()),
        symbols: vec![installed.symbols.clone()],
        pause: match pause {
            Some(flag) => flag,
            None => std::sync::Arc::new(AtomicBool::new(false)),
        },
    })
}

fn session(installed: &Installed, pause: Option<std::sync::Arc<AtomicBool>>) -> Made<Session> {
    Ok(Session::launch(&launch_of(installed, pause)?)?)
}

fn role(held: compiler::ReceiverRole) -> ReceiverRole {
    match held {
        compiler::ReceiverRole::Free => ReceiverRole::Free,
        compiler::ReceiverRole::Receiver => ReceiverRole::Receiver,
        compiler::ReceiverRole::Unavailable => ReceiverRole::Unavailable,
    }
}

/// The generated lines that hold `needle`, as breakpoint positions, for the
/// sites that nodes produced.
fn lines_with(installed: &Installed, needle: &str) -> Vec<Breakpoint> {
    let generated = &installed.generated;
    let mut found = Vec::new();
    for position in generated.positions() {
        let origin = generated.map.sites.get(position.site);
        if !position.stop || !matches!(origin, Some(Origin::Node { .. })) {
            continue;
        }
        let held = generated
            .files
            .iter()
            .find(|item| item.path == position.file);
        let number = usize::try_from(position.line).ok();
        let text = held
            .zip(number)
            .and_then(|(file, line)| file.text.lines().nth(line.saturating_sub(1)));
        if text.is_some_and(|held| held.contains(needle)) {
            let full = installed.root.join(position.file.replace('/', "\\"));
            found.push(Breakpoint {
                file: full.to_string_lossy().into_owned(),
                line: position.line,
                role: role(position.role),
            });
        }
    }
    found.sort_by(|a, b| (&a.file, a.line).cmp(&(&b.file, b.line)));
    found.dedup();
    found
}

fn log(project: &Path) -> Made<String> {
    Ok(fs::read_to_string(project.join("engine.log"))?)
}

const SAY: &str = "extends SceneTree\nfunc _initialize():\n\tprint(\"BEFORE_SAY\")\n\tFunctions.say(\"hello from the graph\")\n\tprint(\"AFTER_SAY\")\n\tquit()\n";

#[test]
fn a_breakpoint_stops_before_the_node_acts_and_step_and_continue_follow() -> Outcome {
    let held = installed("breakpoint", SAY)?;
    let project = &held.project;
    let points = lines_with(&held, "support::print(");
    assert!(
        !points.is_empty(),
        "no print node was found in the generated source"
    );
    let mut debug = session(&held, None)?;
    for point in points {
        debug.add_breakpoint(point)?;
    }

    let stop = debug.run(Duration::from_secs(90))?;
    assert!(matches!(stop, Stop::Breakpoint { .. }), "{stop:?}");
    let Stop::Breakpoint { frame, .. } = &stop else {
        return Err("expected a breakpoint".into());
    };
    let seen = log(project)?;
    assert!(
        seen.contains("BEFORE_SAY"),
        "the script had not started: {seen}"
    );
    assert!(
        !seen.contains("hello from the graph"),
        "the node had already acted: {seen}"
    );
    assert!(
        frame
            .file
            .as_deref()
            .is_some_and(|file| file.ends_with("functions.rs")),
        "{frame:?}"
    );
    assert!(
        frame
            .function
            .as_deref()
            .is_some_and(|name| name.contains("say")),
        "{frame:?}"
    );
    let line = frame.line.ok_or("no line")?;

    let stepped = debug.step(&[])?;
    let Stop::Stepped { frame: next } = stepped else {
        return Err("expected a step".into());
    };
    assert!(
        next.line.is_some_and(|held| held != line),
        "the step stayed on the line"
    );

    let end = debug.run(Duration::from_secs(90))?;
    assert_eq!(end, Stop::Exited(0), "{end:?}");
    let all = log(project)?;
    assert!(
        all.contains("hello from the graph") && all.contains("AFTER_SAY"),
        "{all}"
    );
    Ok(())
}

const IDENTITY: &str = "extends SceneTree\nvar actor\nvar frames = 0\nfunc _initialize():\n\tactor = Actor.new()\n\troot.add_child(actor)\n\tprint(\"ACTOR \", actor.get_instance_id())\nfunc _process(delta):\n\tframes += 1\n\tif frames == 3:\n\t\tactor.hurt(1.0)\n\tif frames > 6:\n\t\treturn true\n\treturn false\n";

#[test]
fn the_instance_that_a_handler_runs_for_is_known_at_the_stop() -> Outcome {
    let held = installed("instance", IDENTITY)?;
    let project = &held.project;
    let points = lines_with(&held, "support::print(");
    let mut debug = session(&held, None)?;
    for point in points {
        debug.add_breakpoint(point)?;
    }
    let stop = debug.run(Duration::from_secs(90))?;
    let Stop::Breakpoint { frame, .. } = stop else {
        return Err("expected a breakpoint".into());
    };
    assert!(
        frame
            .function
            .as_deref()
            .is_some_and(|name| name.contains("listen")),
        "{frame:?}"
    );
    // The handle of the object is the eight-byte word the frame keeps.
    let Some(id) = debug.instance(ReceiverRole::Receiver) else {
        return Err("the receiver of the handler is not available".into());
    };
    assert_eq!(debug.local("p0"), Local::Known(id));
    assert_eq!(debug.instance(ReceiverRole::Free), None);
    let seen = log(project)?;
    let printed = seen
        .lines()
        .find_map(|line| line.strip_prefix("ACTOR "))
        .ok_or("the script did not print the instance")?;
    assert_eq!(id.to_string(), printed.trim(), "{seen}");
    drop(debug);
    Ok(())
}

const SLOW: &str = "extends SceneTree\nfunc _initialize():\n\tfor index in 40:\n\t\tOS.delay_msec(100)\n\tprint(\"SLOW_DONE\")\n\tquit()\n";

#[test]
fn a_running_process_pauses_on_request_and_continues() -> Outcome {
    let held = installed("pause", SLOW)?;
    let project = &held.project;
    let mut debug = session(&held, None)?;
    let stop = debug.run(Duration::from_secs(3))?;
    assert!(matches!(stop, Stop::Paused { .. }), "{stop:?}");
    assert!(!log(project)?.contains("SLOW_DONE"));
    let end = debug.run(Duration::from_secs(90))?;
    assert_eq!(end, Stop::Exited(0), "{end:?}");
    assert!(log(project)?.contains("SLOW_DONE"));
    Ok(())
}

#[test]
fn a_pause_asked_from_another_thread_stops_a_run_that_has_no_end() -> Outcome {
    let held = installed("pause_flag", SLOW)?;
    let project = &held.project;
    let pause = std::sync::Arc::<AtomicBool>::default();
    let mut debug = session(&held, Some(std::sync::Arc::clone(&pause)))?;
    let asker = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(2));
        pause.store(true, std::sync::atomic::Ordering::Release);
    });
    let started = std::time::Instant::now();
    let stop = debug.run(Duration::from_secs(3600))?;
    asker.join().map_err(|_| "the asking thread failed")?;
    assert!(matches!(stop, Stop::Paused { .. }), "{stop:?}");
    assert!(started.elapsed() < Duration::from_secs(30));
    assert!(!log(project)?.contains("SLOW_DONE"));
    let end = debug.run(Duration::from_secs(90))?;
    assert_eq!(end, Stop::Exited(0), "{end:?}");
    Ok(())
}

const STRIKE: &str = "extends SceneTree\nfunc _initialize():\n\tvar actor = Actor.new()\n\tprint(\"LEFT \", Functions.strike(actor, 2.0))\n\tquit()\n";

/// A session stopped at the line of `strike` that calls `hurt`.
fn at_the_call(name: &str) -> Made<(Session, PathBuf)> {
    let held = installed(name, STRIKE)?;
    let points = lines_with(&held, "crate::functions::hurt_0_");
    assert!(!points.is_empty(), "the call node has no line");
    let mut debug = session(&held, None)?;
    for point in points {
        debug.add_breakpoint(point)?;
    }
    let stop = debug.run(Duration::from_secs(90))?;
    let Stop::Breakpoint { frame, .. } = &stop else {
        return Err("expected a breakpoint".into());
    };
    assert!(
        frame
            .function
            .as_deref()
            .is_some_and(|held| held.contains("strike")),
        "{frame:?}"
    );
    Ok((debug, held.project))
}

fn stepped(stop: Stop) -> Made<debugger::Frame> {
    match stop {
        Stop::Stepped { frame } => Ok(frame),
        other => Err(["expected a step, got ", &other_text(&other)]
            .concat()
            .into()),
    }
}

fn other_text(stop: &Stop) -> String {
    match stop {
        Stop::Exited(code) => ["the game exited with ", &code.to_string()].concat(),
        _ => String::from("another stop"),
    }
}

#[test]
fn step_into_enters_the_call_and_step_out_returns_to_the_caller() -> Outcome {
    let (mut debug, project) = at_the_call("step-into")?;
    let files = [String::from("src/functions.rs")];
    let inside = stepped(debug.step_into(&files)?)?;
    assert!(
        inside
            .function
            .as_deref()
            .is_some_and(|held| held.contains("hurt")),
        "the step did not enter the callee: {inside:?}"
    );
    assert!(
        !log(&project)?.contains("LEFT"),
        "the game ran past the call"
    );
    let back = stepped(debug.step_out(&files)?)?;
    assert!(
        back.function
            .as_deref()
            .is_some_and(|held| held.contains("strike")),
        "the step did not return to the caller: {back:?}"
    );
    let end = debug.run(Duration::from_secs(90))?;
    assert_eq!(end, Stop::Exited(0), "{end:?}");
    assert!(log(&project)?.contains("LEFT 8.0"), "{}", log(&project)?);
    Ok(())
}

#[test]
fn a_call_into_code_outside_the_scope_is_stepped_over() -> Outcome {
    let held = installed("step-not-into", SAY)?;
    let project = &held.project;
    let mut debug = session(&held, None)?;
    for point in lines_with(&held, "support::print(") {
        debug.add_breakpoint(point)?;
    }
    let stop = debug.run(Duration::from_secs(90))?;
    assert!(matches!(stop, Stop::Breakpoint { .. }), "{stop:?}");
    // `support::print` is generated code too, but not a file nodes produced.
    let over = stepped(debug.step_into(&[String::from("src/functions.rs")])?)?;
    assert!(
        over.function
            .as_deref()
            .is_some_and(|held| held.contains("say")),
        "{over:?}"
    );
    assert!(
        over.file
            .as_deref()
            .is_some_and(|file| file.ends_with("functions.rs")),
        "{over:?}"
    );
    assert!(log(project)?.contains("hello from the graph"));
    let end = debug.run(Duration::from_secs(90))?;
    assert_eq!(end, Stop::Exited(0), "{end:?}");
    Ok(())
}

#[test]
fn leaving_the_outermost_generated_function_lets_the_game_continue() -> Outcome {
    let held = installed("step-out-end", SAY)?;
    let project = &held.project;
    let mut debug = session(&held, None)?;
    for point in lines_with(&held, "support::print(") {
        debug.add_breakpoint(point)?;
    }
    let stop = debug.run(Duration::from_secs(90))?;
    assert!(matches!(stop, Stop::Breakpoint { .. }), "{stop:?}");
    // The caller is the engine: there is no line of ours to stop on.
    let end = debug.step_out(&[String::from("src/functions.rs")])?;
    assert_eq!(end, Stop::Exited(0), "{end:?}");
    assert!(log(project)?.contains("AFTER_SAY"));
    Ok(())
}

const TWINS: &str = "extends SceneTree\nvar first\nvar second\nvar frames = 0\nfunc _initialize():\n\tfirst = Actor.new()\n\tsecond = Actor.new()\n\troot.add_child(first)\n\troot.add_child(second)\n\tprint(\"TWINS \", first.get_instance_id(), \" \", second.get_instance_id())\nfunc _process(delta):\n\tframes += 1\n\tif frames == 3:\n\t\tfirst.hurt(1.0)\n\tif frames == 4:\n\t\tsecond.hurt(1.0)\n\tif frames > 6:\n\t\treturn true\n\treturn false\n";

#[test]
fn a_breakpoint_stops_only_for_the_selected_instance_and_the_others_run_on() -> Outcome {
    let held = installed("twins", TWINS)?;
    let project = &held.project;
    let mut debug = session(&held, None)?;
    for point in lines_with(&held, "support::print(") {
        debug.add_breakpoint(point)?;
    }
    let only = std::sync::atomic::AtomicU64::new(0);
    let mut passed = Vec::new();
    let wait = Duration::from_secs(90);

    // Every instance: the first one to be hurt stops the game.
    let first = debug.run(wait)?;
    // Reading the same stop twice gives the same answer.
    assert_eq!(debug.local("p0"), debug.local("p0"));
    let first = debug.only_instance(first, wait, &only, &mut passed)?;
    assert!(matches!(first, Stop::Breakpoint { .. }), "{first:?}");
    assert!(passed.is_empty());
    let Local::Known(chosen) = debug.local("p0") else {
        return Err("the instance is not available".into());
    };

    // Only that one: the second is passed over and the game finishes.
    only.store(chosen, std::sync::atomic::Ordering::Release);
    loop {
        let next = debug.run(wait)?;
        match debug.only_instance(next, wait, &only, &mut passed)? {
            Stop::Exited(code) => {
                assert_eq!(code, 0);
                break;
            }
            // The chosen one may print again once its wait is over.
            stop => assert_eq!(debug.local("p0"), Local::Known(chosen), "{stop:?}"),
        }
    }
    assert_eq!(passed.len(), 1, "{passed:?}");
    assert!(passed.iter().all(|other| *other != chosen));
    let seen = log(project)?;
    let ids = seen
        .lines()
        .find_map(|line| line.strip_prefix("TWINS "))
        .ok_or("the script did not print the instances")?;
    let mut both = ids.split_whitespace();
    let one = both.next().ok_or("the first instance was not printed")?;
    let two = both.next().ok_or("the second instance was not printed")?;
    assert_eq!(chosen.to_string(), one, "{seen}");
    assert_eq!(
        passed.first().map(ToString::to_string).as_deref(),
        Some(two),
        "{seen}"
    );
    Ok(())
}

/// A library that only shares the name's beginning is not the one asked for:
/// the game runs, and its end says the library was never loaded.
#[test]
fn only_the_installed_library_is_debugged() -> Outcome {
    let held = installed("decoy", SAY)?;
    let decoy = held.project.join("frameworks_game_decoy.dll");
    fs::copy(&held.library, &decoy)?;
    let mut launch = launch_of(&held, None)?;
    launch.library = Some(decoy.clone());
    let mut debug = Session::launch(&launch)?;
    for point in lines_with(&held, "support::print(") {
        debug.add_breakpoint(point)?;
    }
    let end = debug.run(Duration::from_secs(90));
    assert!(
        matches!(&end, Err(Error::NotLoaded(path)) if *path == decoy),
        "{end:?}"
    );
    assert!(log(&held.project)?.contains("hello from the graph"));

    launch.library = None;
    let mut debug = Session::launch(&launch)?;
    let point = lines_with(&held, "support::print(").into_iter().next();
    let asked = debug.add_breakpoint(point.ok_or("no print line")?);
    assert!(matches!(asked, Err(Error::NoSymbols(_))), "{asked:?}");
    assert_eq!(debug.run(Duration::from_secs(90))?, Stop::Exited(0));
    Ok(())
}

const TWICE: &str = "extends SceneTree\nfunc _initialize():\n\tvar actor = Actor.new()\n\tprint(\"LEFT \", Functions.strike(actor, 2.0))\n\tprint(\"LEFT \", Functions.strike(actor, 2.0))\n\tquit()\n";

/// Two breakpoints on one instruction are one stop, a step over the call they
/// are on gives the byte back, and the next arrival stops there again.
#[test]
fn breakpoints_that_share_an_instruction_stop_once_and_survive_a_step_over_it() -> Outcome {
    let held = installed("shared-trap", TWICE)?;
    let points = lines_with(&held, "crate::functions::hurt_0_");
    let point = points.first().cloned().ok_or("the call node has no line")?;
    let mut debug = session(&held, None)?;
    let first = debug.add_breakpoint(point.clone())?;
    let second = debug.add_breakpoint(point.clone())?;
    assert_ne!(first, second);

    let wait = Duration::from_secs(90);
    let stop = debug.run(wait)?;
    assert!(
        matches!(stop, Stop::Breakpoint { index, .. } if index == first),
        "{stop:?}"
    );
    let files = [String::from("src/functions.rs")];
    let after = stepped(debug.step(&files)?)?;
    assert!(
        after.line.is_some_and(|line| line != point.line),
        "{after:?}"
    );

    // The second call of the script arrives at the same trap, once.
    let again = debug.run(wait)?;
    assert!(
        matches!(again, Stop::Breakpoint { index, .. } if index == first),
        "{again:?}"
    );
    assert_eq!(debug.run(wait)?, Stop::Exited(0));
    let seen = log(&held.project)?;
    assert_eq!(seen.matches("LEFT 8.0").count(), 1, "{seen}");
    assert!(seen.contains("LEFT 6.0"), "{seen}");
    Ok(())
}

/// A breakpoint inside what a step runs over stops the step there.
#[test]
fn a_breakpoint_in_the_code_a_step_runs_over_comes_first() -> Outcome {
    let held = installed("step-priority", STRIKE)?;
    let call = lines_with(&held, "crate::functions::hurt_0_");
    // The first line of the callee that reads the object.
    let inside = lines_with(&held, "value = object.bind().m_health_");
    let mut debug = session(&held, None)?;
    for point in call.into_iter().chain(inside.into_iter().take(1)) {
        debug.add_breakpoint(point)?;
    }
    let wait = Duration::from_secs(90);
    let stop = debug.run(wait)?;
    assert!(matches!(stop, Stop::Breakpoint { .. }), "{stop:?}");
    let over = debug.step(&[String::from("src/functions.rs")])?;
    let Stop::Breakpoint { frame, .. } = &over else {
        return Err("the breakpoint in the callee was stepped over".into());
    };
    let name = frame.function.as_deref();
    assert!(name.is_some_and(|held| held.contains("hurt")), "{frame:?}");
    assert_eq!(debug.run(wait)?, Stop::Exited(0));
    Ok(())
}

/// A step over a call that ends on the line a breakpoint is on stops there as
/// that breakpoint, and the breakpoint is still there the next time.
#[test]
fn a_step_that_arrives_at_a_breakpoint_stops_as_it_and_leaves_it_in_place() -> Outcome {
    let held = installed("step-arrives", TWINS)?;
    // The handler's wait is armed on the line after the one that prints.
    let next = lines_with(&held, ".w_listen_").into_iter().next();
    let next = next.ok_or("the handler has no wait")?;
    let print = Breakpoint {
        line: next.line - 1,
        ..next.clone()
    };
    assert!(lines_with(&held, "support::print(").contains(&print));
    let mut debug = session(&held, None)?;
    let before = debug.add_breakpoint(print)?;
    let after = debug.add_breakpoint(next)?;
    let wait = Duration::from_secs(90);
    let files = [String::from("src/functions.rs")];
    for instance in 0..2 {
        let stop = debug.run(wait)?;
        assert!(
            matches!(stop, Stop::Breakpoint { index, .. } if index == before),
            "{instance}: {stop:?}"
        );
        let over = debug.step(&files)?;
        assert!(
            matches!(over, Stop::Breakpoint { index, .. } if index == after),
            "{instance}: {over:?}"
        );
    }
    assert_eq!(debug.run(wait)?, Stop::Exited(0));
    Ok(())
}
