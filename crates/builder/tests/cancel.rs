//! Cancelling a build stops the compiler Cargo started, not only Cargo. This
//! is measured here, not assumed: the test waits for the real `rustc` of the
//! generated crate and checks that it is gone after the cancellation.

#[path = "../../compiler/tests/cases/corpus.rs"]
mod corpus;
mod engine;
#[path = "../../compiler/tests/cases/support.rs"]
mod support;

use builder::{Failure, Profile, Store, StoreError};
use engine::{generated, repository};
use std::collections::BTreeSet;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};
use support::{Made, Outcome};

const QUERY: &str = "Get-CimInstance Win32_Process -Filter \"Name='rustc.exe'\" \
    | Where-Object { $_.CommandLine -like '*frameworks_game*' } \
    | ForEach-Object { $_.ProcessId }";

/// The process ids of the `rustc.exe` processes compiling the generated crate.
fn compilers() -> Made<BTreeSet<u32>> {
    let listed = Command::new("powershell")
        .args(["-NoProfile", "-Command", QUERY])
        .output()?;
    let text = String::from_utf8_lossy(&listed.stdout).into_owned();
    Ok(text
        .lines()
        .filter_map(|line| line.trim().parse::<u32>().ok())
        .collect())
}

#[test]
fn cancelling_a_build_that_is_compiling_leaves_no_compiler_running() -> Outcome {
    let mut program = generated()?;
    // A source of its own, so that Cargo has something to compile.
    let file = program
        .files
        .iter_mut()
        .find(|item| item.path.ends_with("functions.rs"))
        .ok_or("no functions file")?;
    file.text.push_str("\n// cancelled while compiling\n");
    let store = Store::open(&repository().join("target/game-store-debug"))?;
    let cancel = AtomicBool::new(false);
    let mut seen = BTreeSet::new();
    let outcome = thread::scope(|scope| {
        let build = scope.spawn(|| store.build(&program, Profile::Debug, &cancel));
        let started = Instant::now();
        while seen.is_empty()
            && !build.is_finished()
            && started.elapsed() < Duration::from_secs(300)
        {
            if let Ok(now) = compilers() {
                seen = now;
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
        let alive = compilers()?;
        if alive.is_disjoint(&seen) {
            return Ok(());
        }
        if Instant::now() > until {
            return Err("rustc survived the cancellation".into());
        }
        thread::sleep(Duration::from_millis(100));
    }
}
