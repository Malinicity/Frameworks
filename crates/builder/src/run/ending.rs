//! How a process is ended, with what it started.

use std::io;
#[cfg(windows)]
use std::path::Path;
use std::process::Child;
#[cfg(windows)]
use std::process::{Command, Stdio};

/// End the process `root` and what it started, found by who started whom. Only
/// Cargo ends what it starts by itself: the linker of a compiler, or what a
/// command interpreter runs, would go on holding files of the build.
#[cfg(windows)]
fn end_tree(root: u32) -> io::Result<()> {
    let system = std::env::var_os("SystemRoot")
        .ok_or_else(|| io::Error::other("Windows does not say where it is"))?;
    // What it answers also counts processes that ended by themselves while it
    // worked, so only that it ran is looked at; `stop` checks `root` itself.
    Command::new(Path::new(&system).join("System32").join("taskkill.exe"))
        .args(["/T", "/F", "/PID", &root.to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|_| ())
}

#[cfg(not(windows))]
fn end_tree(_root: u32) -> io::Result<()> {
    Ok(())
}

pub(super) fn stop(child: &mut Child) -> io::Result<()> {
    // Only while it runs is it the root by which what it started is found.
    let tree = match child.try_wait()? {
        None => end_tree(child.id()),
        Some(_) => Ok(()),
    };
    // A process that already ended cannot be killed, and needs no kill; one
    // still running after a refused kill is not stopped, and the caller says
    // so instead of claiming it.
    if let Err(error) = child.kill()
        && child.try_wait()?.is_none()
    {
        return Err(error);
    }
    child.wait()?;
    tree
}
