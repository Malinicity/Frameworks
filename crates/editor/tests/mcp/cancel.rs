//! Cancelling a build that is running. The engine here is a small program of
//! the test that says it started and never answers, so the server waits on it
//! until it is killed.

use super::client::{Desk, Outcome, Server, desk, named, request};
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

/// It ends by itself after two minutes, so a failed test leaves nothing behind.
const ENGINE: &str = r#"fn main() -> std::io::Result<()> {
    let own = std::env::current_exe()?;
    std::fs::write(own.with_extension("started"), "")?;
    std::thread::sleep(std::time::Duration::from_secs(120));
    Ok(())
}
"#;

/// The library is renamed first, so that the class may be called `Door`. A
/// request is one line.
const FED: &str = concat!(
    r#","edits":[{"op":"configure","library":"Doors"},"#,
    r#"{"op":"add_symbol","sort":"class","name":"Door"}]}"#,
);

fn engine(desk: &Desk) -> Result<PathBuf, Box<dyn Error>> {
    let source = desk.0.join("engine.rs");
    fs::write(&source, ENGINE)?;
    let program = desk.0.join("engine.exe");
    let rustc = Path::new(env!("CARGO")).with_file_name("rustc.exe");
    let built = Command::new(rustc)
        .args(["--edition", "2024", "-o"])
        .arg(&program)
        .arg(&source)
        .status()?;
    assert!(built.success(), "the engine of the test did not compile");
    Ok(program)
}

/// A server that may build a project of one class with the engine of the test.
fn building(desk: &Desk, program: &Path) -> Result<Server, Box<dyn Error>> {
    let mut author = desk.serve(&["--allow-edit"])?;
    let made = author.call(1, "create_document", r#"{"path":"door.fwdoc"}"#)?;
    let edit = [
        r#"{"path":"door.fwdoc","upgrade":true,"revision":"#,
        &made.revision()?,
        FED,
    ]
    .concat();
    let authored = author.call(2, "edit_document", &edit)?;
    assert!(!authored.error, "{:?}", authored.answer.write());
    author.close()?;
    let program = program.to_str().ok_or("the path is not text")?;
    desk.serve(&[
        "--allow-compile",
        "--allow-execute",
        "--trust",
        "--godot",
        program,
    ])
}

fn until(what: &str, held: impl Fn() -> bool) -> Outcome {
    let started = Instant::now();
    while !held() {
        if started.elapsed() > Duration::from_secs(60) {
            return Err([what, " did not happen"].concat().into());
        }
        thread::sleep(Duration::from_millis(50));
    }
    Ok(())
}

fn cancel(server: &mut Server, id: &str) -> Outcome {
    let told = [
        r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":"#,
        id,
        r#","reason":"test"}}"#,
    ];
    server.send(&told.concat())
}

const DEBUG: &str = r#"{"profile":"debug"}"#;

#[test]
fn a_cancelled_call_is_not_answered_and_what_it_started_is_killed() -> Outcome {
    let desk = desk("cancel")?;
    let program = engine(&desk)?;
    let mut server = building(&desk, &program)?;
    let started = program.with_extension("started");

    server.send(&request(1, "tools/call", &named("build", DEBUG)))?;
    until("the engine starting", || started.exists())?;
    // This one waits behind the build.
    server.send(&request(2, "tools/call", &named("describe_project", "{}")))?;
    // Two calls cannot go by one identity.
    let again = server.ask(1, "tools/call", &named("describe_project", "{}"))?;
    assert_eq!(super::client::code(&again), Some(-32600));
    cancel(&mut server, "2")?;
    cancel(&mut server, "1")?;
    // The next answer is that of the next call: neither cancelled one has one.
    let told = server.call(3, "describe_project", "{}")?;
    assert!(!told.error);
    // A program that is running cannot be taken away.
    until("the engine ending", || fs::remove_file(&program).is_ok())?;
    assert_eq!(server.close()?, Some(0));
    Ok(())
}

#[test]
fn closing_the_input_stops_what_is_running() -> Outcome {
    let desk = desk("closed")?;
    let program = engine(&desk)?;
    let mut server = building(&desk, &program)?;
    let started = program.with_extension("started");

    server.send(&request(1, "tools/call", &named("build", DEBUG)))?;
    until("the engine starting", || started.exists())?;
    assert_eq!(server.close()?, Some(0));
    until("the engine ending", || fs::remove_file(&program).is_ok())
}
