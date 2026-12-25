//! Cargo and the tools as subprocesses that can be cancelled, never block on a
//! pipe and never keep more of their output than they can report.

use crate::report::Report;
use std::io::{self, BufRead, BufReader, Read};
#[cfg(windows)]
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug)]
pub enum Failure {
    /// The process could not be started or waited for, or took too long.
    Process(io::Error),
    /// The request was cancelled before the process finished.
    Cancelled,
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        Self::Process(error)
    }
}

/// What Cargo wrote on the stream that is not JSON, kept for the user when a
/// build fails before rustc produces any message of its own.
pub struct Output {
    pub report: Report,
    pub stderr: String,
    /// Whether the process itself exited successfully. A build counts only
    /// when this, the structured `build-finished` message and the artifact
    /// agree.
    pub exited: bool,
}

/// The most of the unstructured stream that is kept.
const STDERR: usize = 1 << 20;
/// The longest message line that is read; a longer one is not a message.
const LINE: usize = 1 << 20;
/// The longest a build may run.
pub const BUILD: Duration = Duration::from_secs(30 * 60);
/// The longest the output of an ended process is waited for. A process it
/// started inherits the pipes and keeps them open for as long as it lives.
const DRAIN: Duration = Duration::from_secs(5);

/// Read `reader` to its end, keeping at most `limit` bytes, and say whether
/// any were left out.
fn keep(mut reader: impl Read, limit: usize) -> io::Result<(Vec<u8>, bool)> {
    let mut kept = Vec::new();
    let mut buf = [0_u8; 8192];
    let mut cut = false;
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            return Ok((kept, cut));
        }
        let take = n.min(limit.saturating_sub(kept.len()));
        if let Some(bytes) = buf.get(..take) {
            kept.extend_from_slice(bytes);
        }
        cut |= take < n;
    }
}

fn drain(reader: impl Read, limit: usize) -> io::Result<String> {
    let (kept, cut) = keep(reader, limit)?;
    let mut text = String::from_utf8_lossy(&kept).into_owned();
    if cut {
        text.push_str("\n[stderr truncated]\n");
    }
    Ok(text)
}

/// Fold Cargo's JSON stream into a report, line by line, to its end.
fn messages(reader: impl Read) -> io::Result<Report> {
    let mut reader = BufReader::new(reader);
    let mut report = Report::default();
    let mut line = Vec::new();
    loop {
        line.clear();
        let read = (&mut reader)
            .take(LINE as u64 + 1)
            .read_until(b'\n', &mut line)?;
        if read == 0 {
            return Ok(report);
        }
        if line.len() > LINE {
            report.incomplete = true;
            while line.last() != Some(&b'\n') && !line.is_empty() {
                line.clear();
                (&mut reader)
                    .take(LINE as u64)
                    .read_until(b'\n', &mut line)?;
            }
            continue;
        }
        report.line(String::from_utf8_lossy(&line).trim_end());
    }
}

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

fn stop(child: &mut Child) -> io::Result<()> {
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

/// Wait for `child`, looking at `cancel` and the clock between short waits.
/// It is killed with what it started, and reaped, before this returns an error.
fn supervise(
    child: &mut Child,
    cancel: &AtomicBool,
    limit: Duration,
) -> Result<ExitStatus, Failure> {
    let started = Instant::now();
    loop {
        if cancel.load(Ordering::Acquire) {
            stop(child)?;
            return Err(Failure::Cancelled);
        }
        if started.elapsed() > limit {
            stop(child)?;
            return Err(io::Error::new(io::ErrorKind::TimedOut, "a process took too long").into());
        }
        match child.try_wait()? {
            Some(status) => return Ok(status),
            None => thread::sleep(Duration::from_millis(20)),
        }
    }
}

/// What `reader` read, once its stream closed. One still open after [`DRAIN`]
/// is told as a failure; its thread ends with whatever holds the stream.
fn joined<T>(reader: thread::JoinHandle<io::Result<T>>) -> io::Result<T> {
    let started = Instant::now();
    while !reader.is_finished() {
        if started.elapsed() > DRAIN {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "a process ended and another it started still holds its output",
            ));
        }
        thread::sleep(Duration::from_millis(5));
    }
    reader
        .join()
        .map_err(|_| io::Error::other("stream reader failed"))?
}

fn piped(command: &mut Command) -> io::Result<Child> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
}

/// Run a Cargo command, parsing its JSON stream. Both streams are drained
/// while the process runs, so a chatty build cannot fill a pipe and stall.
pub fn run(mut command: Command, cancel: &AtomicBool) -> Result<Output, Failure> {
    let mut child = piped(&mut command)?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| io::Error::other("no stdout"))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| io::Error::other("no stderr"))?;
    let report = thread::spawn(move || messages(stdout));
    let errors = thread::spawn(move || drain(stderr, STDERR));
    // A stopped or overdue process is told at once: its streams are not waited
    // for, because what it started may still hold them.
    let exited = supervise(&mut child, cancel, BUILD)?.success();
    let report = joined(report);
    let stderr = joined(errors);
    Ok(Output {
        exited,
        report: report?,
        stderr: stderr?,
    })
}

/// The last lines of what a tool said, enough to explain a refusal.
pub(crate) fn tail(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let from = lines.len().saturating_sub(20);
    lines
        .get(from..)
        .map_or_else(String::new, |held| held.join("\n"))
}

/// What a tool answered: whether it exited successfully and both streams.
pub struct Answer {
    pub success: bool,
    /// What the tool exited with, when the system says; it tells a crash from a
    /// refusal.
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

/// Run a tool that answers on its standard streams, within `limit`.
pub fn capture(
    mut command: Command,
    cancel: &AtomicBool,
    limit: Duration,
) -> Result<Answer, Failure> {
    let mut child = piped(&mut command)?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| io::Error::other("no stdout"))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| io::Error::other("no stderr"))?;
    let answer = thread::spawn(move || drain(stdout, STDERR));
    let errors = thread::spawn(move || drain(stderr, STDERR));
    let status = supervise(&mut child, cancel, limit)?;
    let answer = joined(answer);
    let errors = joined(errors);
    Ok(Answer {
        success: status.success(),
        code: status.code(),
        stdout: answer?,
        stderr: errors?,
    })
}

/// Run a tool whose standard output is not UTF-8, within `limit`: whether it
/// exited successfully and the bytes it wrote.
pub fn capture_raw(
    mut command: Command,
    cancel: &AtomicBool,
    limit: Duration,
) -> Result<(bool, Vec<u8>), Failure> {
    let mut child = piped(&mut command)?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| io::Error::other("no stdout"))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| io::Error::other("no stderr"))?;
    let answer = thread::spawn(move || keep(stdout, STDERR));
    let errors = thread::spawn(move || drain(stderr, STDERR));
    let status = supervise(&mut child, cancel, limit)?;
    let answer = joined(answer);
    joined(errors)?;
    Ok((status.success(), answer?.0))
}

/// The lines of one stream, sent as they are written; a line longer than
/// [`LINE`] is sent cut.
fn lines(reader: impl Read, send: &mpsc::Sender<String>) -> io::Result<()> {
    let mut reader = BufReader::new(reader);
    let mut line = Vec::new();
    loop {
        line.clear();
        if (&mut reader)
            .take(LINE as u64)
            .read_until(b'\n', &mut line)?
            == 0
        {
            return Ok(());
        }
        let said = String::from_utf8_lossy(&line).trim_end().to_string();
        if send.send(said).is_err() {
            return Ok(());
        }
    }
}

/// Run a tool, telling `said` each line it writes on either stream as it is
/// written. It is killed when cancelled or after `limit`.
pub fn follow(
    mut command: Command,
    cancel: &AtomicBool,
    limit: Duration,
    said: &mut dyn FnMut(&str),
) -> Result<bool, Failure> {
    let mut child = piped(&mut command)?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| io::Error::other("no stdout"))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| io::Error::other("no stderr"))?;
    let (send, receive) = mpsc::channel();
    let other = send.clone();
    let answer = thread::spawn(move || lines(stdout, &send));
    let errors = thread::spawn(move || lines(stderr, &other));
    let started = Instant::now();
    let exited = loop {
        if let Ok(line) = receive.recv_timeout(Duration::from_millis(20)) {
            said(&line);
        }
        if cancel.load(Ordering::Acquire) {
            stop(&mut child)?;
            return Err(Failure::Cancelled);
        }
        if started.elapsed() > limit {
            stop(&mut child)?;
            return Err(io::Error::new(io::ErrorKind::TimedOut, "a process took too long").into());
        }
        if let Some(status) = child.try_wait()? {
            break status.success();
        }
    };
    let answer = joined(answer);
    let errors = joined(errors);
    for line in receive.try_iter() {
        said(&line);
    }
    answer?;
    errors?;
    Ok(exited)
}

#[cfg(test)]
mod tests;
