//! A process that leaves another holding its output must not hold its caller.
//! The test binary plays both the tool and what the tool leaves behind.

use super::{Failure, PROGRESS, capture, capture_heard, follow};
use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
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

/// Where the processes of the cancellation test write how far they got.
const MARKS: &str = "FRAMEWORKS_RUN_MARKS";
/// How long after it started a descendant says that it is still there.
const LATER: Duration = Duration::from_secs(3);

#[test]
#[ignore = "started by the tests of this module"]
fn marks_that_it_outlived() -> io::Result<()> {
    let Some(marks) = env::var_os(MARKS).map(PathBuf::from) else {
        return Ok(());
    };
    fs::write(marks.join("started"), "")?;
    thread::sleep(LATER);
    fs::write(marks.join("outlived"), "")
}

#[test]
#[ignore = "started by the tests of this module"]
#[allow(clippy::zombie_processes, reason = "leaving it behind is the case")]
fn starts_a_marking_descendant_and_stays() -> io::Result<()> {
    this_test("run::tests::marks_that_it_outlived")?.spawn()?;
    thread::sleep(HOLDS);
    Ok(())
}

#[test]
fn cancelling_a_tool_ends_what_it_started() -> io::Result<()> {
    let name = ["frameworks-run-", &std::process::id().to_string()].concat();
    let marks = env::temp_dir().join(name);
    fs::create_dir_all(&marks)?;
    let mut tool = this_test("run::tests::starts_a_marking_descendant_and_stays")?;
    tool.env(MARKS, &marks);
    let cancel = AtomicBool::new(false);
    let answer = thread::scope(|scope| {
        scope.spawn(|| {
            let asked = Instant::now();
            while !marks.join("started").exists() && asked.elapsed() < HOLDS {
                thread::sleep(Duration::from_millis(10));
            }
            cancel.store(true, Ordering::Release);
        });
        capture(tool, &cancel, HOLDS)
    });
    assert!(matches!(answer, Err(Failure::Cancelled)));
    assert!(marks.join("started").exists(), "nothing was started");
    thread::sleep(LATER * 2);
    assert!(
        !marks.join("outlived").exists(),
        "what the tool started outlived the cancellation"
    );
    fs::remove_dir_all(&marks)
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
fn a_tool_that_does_not_answer_in_time_is_stopped() -> io::Result<()> {
    let tool = this_test("run::tests::holds_the_output")?;
    let started = Instant::now();
    let limit = Duration::from_millis(200);
    let outcome = capture(tool, &AtomicBool::new(false), limit);
    let timed_out = |error: &io::Error| error.kind() == io::ErrorKind::TimedOut;
    assert!(matches!(outcome, Err(Failure::Process(ref error)) if timed_out(error)));
    assert!(started.elapsed() < HOLDS / 2);
    Ok(())
}

/// Four seconds in all, never more than half a second without a step told.
#[test]
#[ignore = "started by the tests of this module"]
fn tells_each_step() -> io::Result<()> {
    let mut out = io::stdout();
    for step in 1..=8 {
        thread::sleep(Duration::from_millis(500));
        let told = ["\n", PROGRESS, "step ", &step.to_string(), "\n"].concat();
        out.write_all(told.as_bytes())?;
        out.flush()?;
    }
    Ok(())
}

#[test]
#[ignore = "started by the tests of this module"]
fn tells_a_step_and_falls_silent() -> io::Result<()> {
    let mut out = io::stdout();
    out.write_all(["\n", PROGRESS, "edit 2 of 9\n"].concat().as_bytes())?;
    out.flush()?;
    thread::sleep(HOLDS);
    Ok(())
}

#[test]
fn a_long_tool_that_tells_its_steps_is_not_stopped() -> Result<(), Failure> {
    let tool = this_test("run::tests::tells_each_step")?;
    let quiet = Duration::from_secs(2);
    let answer = capture_heard(tool, &AtomicBool::new(false), quiet, HOLDS)?;
    assert!(answer.success);
    assert!(answer.stdout.contains("step 8"));
    Ok(())
}

#[test]
fn a_tool_that_falls_silent_is_stopped_and_how_far_it_got_is_said() -> io::Result<()> {
    let tool = this_test("run::tests::tells_a_step_and_falls_silent")?;
    let started = Instant::now();
    let quiet = Duration::from_secs(2);
    let outcome = capture_heard(tool, &AtomicBool::new(false), quiet, HOLDS * 3);
    assert!(started.elapsed() < HOLDS / 2);
    assert!(matches!(outcome, Err(Failure::Process(ref error))
        if error.kind() == io::ErrorKind::TimedOut && error.to_string().contains("edit 2 of 9")));
    Ok(())
}

#[test]
fn telling_steps_does_not_pass_the_longest_run() -> io::Result<()> {
    let tool = this_test("run::tests::tells_each_step")?;
    let quiet = Duration::from_secs(2);
    let longest = Duration::from_secs(1);
    let outcome = capture_heard(tool, &AtomicBool::new(false), quiet, longest);
    assert!(matches!(outcome, Err(Failure::Process(ref error))
        if error.kind() == io::ErrorKind::TimedOut));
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
