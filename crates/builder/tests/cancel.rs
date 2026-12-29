//! Cancelling a build stops the compiler Cargo started, not only Cargo. This
//! is measured here, not assumed: the test waits for a real `rustc` of this
//! build that is at work and checks that it is gone after the cancellation.

#[path = "../../compiler/tests/cases/corpus.rs"]
mod corpus;
mod engine;
#[path = "../../compiler/tests/cases/support.rs"]
mod support;

use builder::{Failure, Profile, Store, StoreError};
use engine::{generated, repository};
use std::collections::{BTreeMap, BTreeSet};
use std::iter::successors;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use support::{Made, Outcome};

const COMPILER: &str = "rustc.exe";
/// A question Cargo asks its compiler is over sooner than this; one that is
/// still there is compiling.
const AT_WORK: Duration = Duration::from_secs(1);

/// The compilers this process started, directly or through Cargo.
fn compilers() -> Made<BTreeSet<u32>> {
    let running = debugger::processes()?;
    let parents: BTreeMap<u32, u32> = running.iter().map(|one| (one.id, one.parent)).collect();
    let own = std::process::id();
    let started_here = |id: u32| {
        successors(Some(id), |id| parents.get(id).copied())
            .take(16)
            .any(|id| id == own)
    };
    Ok(running
        .iter()
        .filter(|one| one.program == COMPILER && started_here(one.id))
        .map(|one| one.id)
        .collect())
}

#[test]
fn cancelling_a_build_that_is_compiling_leaves_no_compiler_running() -> Outcome {
    let mut program = generated()?;
    // Work of its own on every run: a build the store already holds would be handed
    // back, and a small change compiles incrementally before it can be seen at work.
    let run = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let file = program
        .files
        .iter_mut()
        .find(|item| item.path.ends_with("functions.rs"))
        .ok_or("no functions file")?;
    let slow = [
        "\n#[allow(dead_code, long_running_const_eval)]\nconst CANCELLED_WHILE_COMPILING: u128 = {\n    let mut at: u128 = ",
        &run.to_string(),
        ";\n    let mut left = 40_000_000u32;\n    while left > 0 {\n        at = at.wrapping_add(1);\n        left -= 1;\n    }\n    at\n};\n",
    ];
    file.text.push_str(&slow.concat());
    let store = Store::open(&repository().join("target/game-store-debug"))?;
    let cancel = AtomicBool::new(false);
    let mut seen = BTreeSet::new();
    let outcome = thread::scope(|scope| {
        let build = scope.spawn(|| store.build(&program, Profile::Debug, &cancel));
        let started = Instant::now();
        let mut since = BTreeMap::new();
        while seen.is_empty()
            && !build.is_finished()
            && started.elapsed() < Duration::from_secs(300)
        {
            if let Ok(now) = compilers() {
                since.retain(|id, _| now.contains(id));
                for id in now {
                    since.entry(id).or_insert_with(Instant::now);
                }
                let old = since.iter().filter(|(_, at)| at.elapsed() >= AT_WORK);
                seen = old.map(|(id, _)| *id).collect();
            }
            thread::sleep(Duration::from_millis(100));
        }
        cancel.store(true, Ordering::SeqCst);
        build.join()
    });
    let outcome = outcome.map_err(|_| "the build thread panicked")?;
    assert!(
        matches!(outcome, Err(StoreError::Cargo(Failure::Cancelled))),
        "the build was not reported as cancelled: {:?}",
        outcome.as_ref().err().map(ToString::to_string)
    );
    assert!(
        !seen.is_empty(),
        "rustc never started, so nothing was proved"
    );
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        // By id and name alone: what started them is gone with the build.
        let alive: BTreeSet<u32> = debugger::processes()?
            .into_iter()
            .filter(|one| one.program == COMPILER)
            .map(|one| one.id)
            .collect();
        if alive.is_disjoint(&seen) {
            return Ok(());
        }
        if Instant::now() > until {
            return Err("rustc survived the cancellation".into());
        }
        thread::sleep(Duration::from_millis(100));
    }
}
