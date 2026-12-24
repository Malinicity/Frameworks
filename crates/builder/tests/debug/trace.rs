//! What a running Debug build says of its waits and of what each node and
//! function costs.

use crate::fixture::{continuations, installed, lines_with, session};
use crate::support::Outcome;
use compiler::Origin;
use debugger::{Stop, WaitEvent, WaitKind};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// `stage` prints A, waits, prints B, waits and prints C, once.
#[test]
fn waits_tell_their_causality_and_each_node_is_counted_and_timed() -> Outcome {
    let held = installed("traced", "stages")?;
    let mut debug = session(&held, None)?;
    let waits = Arc::new(Mutex::new((Vec::<WaitEvent>::new(), 0)));
    let into = Arc::clone(&waits);
    debug.follow_waits(
        compiler::WAITS_SYMBOL,
        Box::new(move |found| {
            if let Ok(mut into) = into.lock() {
                into.0.append(&mut found.events);
                into.1 += std::mem::take(&mut found.dropped);
            }
        }),
    );
    let costs = Arc::new(Mutex::new(debugger::Profile::default()));
    let into = Arc::clone(&costs);
    debug.follow_profile(
        compiler::PROFILE_SYMBOL,
        Box::new(move |profile| {
            if let Ok(mut into) = into.lock() {
                *into = profile;
            }
        }),
    );
    // The game ends before the last costs are looked at otherwise.
    debug.last_look_at(compiler::CLOSING_SYMBOL)?;
    // One stop, so that the whole of it is read while the game is there.
    for point in lines_with(&held, "String::from(\"stage C\")") {
        debug.add_breakpoint(point)?;
    }
    let stop = debug.run(Duration::from_secs(90))?;
    assert!(matches!(stop, Stop::Breakpoint { .. }), "{stop:?}");

    // The waits of `stage`: those that continue in a function of `stage`.
    let linked = continuations(&held);
    let functions = held.generated.files.iter();
    let text = functions
        .filter(|file| file.path == "src/functions.rs")
        .flat_map(|file| file.text.lines())
        .collect::<Vec<_>>();
    let of_stage = |line: u32| {
        let line = usize::try_from(line).ok();
        let mut above = text.iter().take(line.into_iter().sum()).rev();
        let head = above.find(|held| held.starts_with("pub fn "));
        head.is_some_and(|head| head.starts_with("pub fn stage_0"))
    };
    let sites: Vec<u32> = linked
        .iter()
        .filter(|held| of_stage(held.wait.line))
        .map(|held| held.site)
        .collect();
    assert_eq!(sites.len(), 2, "{linked:?}");
    let (events, dropped) = waits.lock().map_err(|_| "the sink failed")?.clone();
    assert_eq!(dropped, 0);
    let ours: Vec<&WaitEvent> = events
        .iter()
        .filter(|held| sites.contains(&held.site))
        .collect();
    let kinds: Vec<WaitKind> = ours.iter().map(|held| held.kind).collect();
    // The second continuation is stopped in: it has not finished.
    use WaitKind::{Armed, Finished, Resumed};
    assert_eq!(
        kinds,
        [Armed, Resumed, Armed, Finished, Resumed],
        "{ours:?}"
    );
    let [first, resumed, second, finished, last] = ours.as_slice() else {
        return Err("five events".into());
    };
    assert!(first.instance != 0);
    assert_eq!((first.cause, resumed.token), (0, first.token));
    // What armed the second wait is the continuation of the first.
    assert_eq!(second.cause, first.token);
    assert_eq!(finished.token, first.token);
    assert_eq!((last.token, last.cause), (second.token, first.token));
    assert!(ours.iter().all(|held| held.instance == first.instance));
    assert!(last.at_ns >= second.at_ns && second.at_ns >= first.at_ns);

    assert_eq!(debug.run(Duration::from_secs(90))?, Stop::Exited(0));
    let profile = costs.lock().map_err(|_| "the sink failed")?.clone();
    assert!(profile.probe_ns > 0 && profile.overhead_ns() > 0);
    assert_eq!(profile.lost, 0);
    let prints = lines_with(&held, "support::print(");
    assert!(!prints.is_empty());
    let graph_of = |site: u32| match held.generated.map.origin(site) {
        Some(Origin::Node { graph, .. }) => Some(*graph),
        _ => None,
    };
    // Each continuation of `stage` ran once, and is a function of its own.
    let resumes: Vec<u32> = held
        .generated
        .continuations()
        .iter()
        .filter(|link| of_stage(link.wait.line))
        .map(|link| link.resume.site.number())
        .collect();
    let staged: Vec<u64> = profile
        .functions
        .iter()
        .filter(|held| resumes.contains(&held.entry))
        .map(|held| held.cost.calls)
        .collect();
    assert_eq!(staged, [1, 1], "{resumes:?}");
    // Each of them makes the text it prints, seven bytes of Rust's own.
    let printing = profile
        .functions
        .iter()
        .filter(|held| resumes.contains(&held.entry));
    for held in printing {
        assert!(held.cost.rust_allocations >= 1, "{held:?}");
        assert!(held.cost.rust_bytes >= 7, "{held:?}");
    }
    assert!(
        profile.nodes.iter().any(|held| held.cost.rust_bytes >= 7),
        "no node was told what it asked for"
    );
    for held in &profile.functions {
        assert!(graph_of(held.entry).is_some(), "{held:?}");
        let cost = &held.cost;
        assert!(cost.percentile(50) <= cost.percentile(99));
        assert!(cost.percentile(99) <= cost.max_ns);
    }
    for node in sites {
        let found = profile.nodes.iter().find(|held| held.site == node);
        assert_eq!(found.map(|held| held.cost.calls), Some(1), "wait {node}");
    }
    let graphs = debugger::merged(
        profile
            .functions
            .iter()
            .filter_map(|held| Some((graph_of(held.entry)?, &held.cost))),
    );
    assert!(!graphs.is_empty());
    let exported = profile.export(|site| site.to_string());
    assert!(exported.lines().count() > profile.nodes.len() + 2);
    Ok(())
}
