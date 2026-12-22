//! A process that leaves another holding its output must not hold its caller.
//! The test binary plays both the tool and what the tool leaves behind.

use super::{Failure, capture, follow};
use std::env;
use std::io;
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::thread;
use std::time::{Duration, Instant};

/// How long what is left behind keeps the output; it ends by itself.
const HOLDS: Duration = Duration::from_secs(20);

fn this_test(name: &str) -> io::Result<Command> {
    let mut command = Command::new(env::current_exe()?);
    command.args(["--exact", name, "--ignored"]);
    Ok(command)
}

#[test]
#[ignore = "started by the tests of this module"]
fn holds_the_output() {
    thread::sleep(HOLDS);
}

#[test]
#[ignore = "started by the tests of this module"]
#[allow(clippy::zombie_processes, reason = "leaving it behind is the case")]
fn leaves_a_descendant() -> io::Result<()> {
    this_test("run::tests::holds_the_output")?.spawn()?;
    Ok(())
}

#[test]
#[ignore = "started by the tests of this module"]
fn leaves_a_descendant_and_stays() -> io::Result<()> {
    leaves_a_descendant()?;
    thread::sleep(HOLDS);
    Ok(())
}

#[test]
fn output_left_open_is_told_and_does_not_hold_the_caller() -> io::Result<()> {
    let never = AtomicBool::new(false);
    let limit = Duration::from_secs(60);

    let started = Instant::now();
    let answer = capture(this_test("run::tests::leaves_a_descendant")?, &never, limit);
    assert!(
        started.elapsed() < HOLDS,
        "capture waited for the descendant"
    );
    assert!(matches!(answer, Err(Failure::Process(_))));

    let started = Instant::now();
    let tool = this_test("run::tests::leaves_a_descendant")?;
    let followed = follow(tool, &never, limit, &mut |_| {});
    assert!(
        started.elapsed() < HOLDS,
        "follow waited for the descendant"
    );
    assert!(matches!(followed, Err(Failure::Process(_))));
    Ok(())
}

#[test]
fn a_time_limit_returns_while_a_descendant_keeps_the_output() -> io::Result<()> {
    let tool = this_test("run::tests::leaves_a_descendant_and_stays")?;
    let started = Instant::now();
    let answer = capture(tool, &AtomicBool::new(false), Duration::from_secs(3));
    assert!(
        started.elapsed() < HOLDS / 2,
        "the limit waited for the pipes"
    );
    assert!(matches!(answer, Err(Failure::Process(_))));
    Ok(())
}
