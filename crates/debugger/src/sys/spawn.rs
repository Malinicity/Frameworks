//! Starting the debugged process and ending it.

use super::modules::Modules;
use super::ptrace::{self, Waited, named};
use super::threads::Thread;
use super::{Event, EventKind, Target};
use crate::Launch;
use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::fs::File;
use std::io;
use std::marker::PhantomData;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// How long a new or ending process is given to report.
const PATIENCE: Duration = Duration::from_secs(10);

/// The memory of the process `id`, to read and write.
pub(super) fn memory_of(id: u32) -> io::Result<File> {
    let path = ["/proc/", &id.to_string(), "/mem"].concat();
    let opened = File::options().read(true).write(true).open(path);
    opened.map_err(|error| named("open the memory of the process", &error))
}

/// The next status of `thread`, waited for.
pub(super) fn status_of(thread: u32) -> io::Result<i32> {
    let until = Instant::now() + PATIENCE;
    loop {
        match ptrace::wait(thread)? {
            Waited::Status(status) => return Ok(status),
            Waited::Gone => return Err(io::Error::other("a thread vanished")),
            Waited::Nothing if Instant::now() >= until => {
                let why = "a thread did not report in time";
                return Err(io::Error::new(io::ErrorKind::TimedOut, why));
            }
            Waited::Nothing => std::thread::sleep(Duration::from_micros(100)),
        }
    }
}

/// Bring the new process to the stop it makes once its program is in place.
fn settle(process: u32) -> io::Result<File> {
    loop {
        let status = status_of(process)?;
        if !libc::WIFSTOPPED(status) {
            let why = "the process ended before it could be traced";
            return Err(io::Error::other(why));
        }
        match libc::WSTOPSIG(status) {
            libc::SIGTRAP => break,
            signal => {
                ptrace::go(process, false, signal)?;
            }
        }
    }
    ptrace::follow(process)?;
    memory_of(process)
}

/// End a process that no [`Target`] holds yet, and reap it.
fn discard(process: u32) -> io::Result<()> {
    ptrace::kill(process)?;
    loop {
        let status = status_of(process)?;
        if libc::WIFEXITED(status) || libc::WIFSIGNALED(status) {
            return Ok(());
        }
        ptrace::go(process, false, 0)?;
    }
}

fn start(launch: &Launch) -> io::Result<u32> {
    let log = File::create(&launch.log).map_err(|error| named("create the log", &error))?;
    let errors = log.try_clone()?;
    let mut command = Command::new(&launch.program);
    command
        .args(&launch.arguments)
        .stdin(Stdio::null())
        .stdout(log)
        .stderr(errors);
    // SAFETY: the closure runs between fork and exec and makes one system
    // call; it neither allocates nor takes a lock.
    unsafe {
        command.pre_exec(ptrace::trace_me);
    }
    // The child is reaped by the tracer, never through this handle.
    let child = command.spawn().map_err(|error| {
        if error.raw_os_error() == Some(libc::EPERM) {
            let why = "the system refused to trace the new process: see \
                       kernel.yama.ptrace_scope, or a sandbox that denies ptrace";
            return io::Error::new(io::ErrorKind::PermissionDenied, why);
        }
        named("start the process", &error)
    })?;
    Ok(child.id())
}

impl Target {
    fn new(process: u32, traced: bool, memory: File) -> Self {
        Self {
            process,
            traced,
            memory,
            threads: BTreeMap::new(),
            queue: VecDeque::new(),
            handed: None,
            running: false,
            interrupting: false,
            killing: false,
            exited: false,
            traps: RefCell::new(BTreeMap::new()),
            modules: Modules::default(),
            symbols: BTreeMap::new(),
            _thread: PhantomData,
        }
    }

    /// Start the process of `launch` traced by this thread, with its output in
    /// the log. It runs nothing before its first event is resumed. A failure
    /// leaves no process behind.
    pub fn spawn(launch: &Launch) -> io::Result<Self> {
        let process = start(launch)?;
        let memory = match settle(process) {
            Ok(memory) => memory,
            Err(error) => {
                return Err(match discard(process) {
                    Ok(()) => error,
                    Err(left) => named(&error.to_string(), &left),
                });
            }
        };
        // From here on a failure drops the value, which ends the process.
        let mut target = Self::new(process, true, memory);
        target.threads.insert(process, Thread::stopped());
        target.watch_loader()?;
        target.queue.push_back(Event {
            thread: process,
            kind: EventKind::Started,
        });
        Ok(target)
    }

    /// Order the process to end. Its events are still to be waited for, until
    /// the one that says it exited.
    pub fn kill(&mut self) -> io::Result<()> {
        if !self.traced || self.exited {
            return Ok(());
        }
        ptrace::kill(self.process)?;
        // Nothing but the exit is of interest from here on.
        self.killing = true;
        self.interrupting = false;
        self.queue.clear();
        Ok(())
    }

    /// This process, for tests that reach their own memory and symbols.
    #[cfg(test)]
    pub fn own() -> io::Result<Self> {
        let process = std::process::id();
        let mut target = Self::new(process, false, memory_of(process)?);
        target.map_modules()?;
        Ok(target)
    }

    /// The process id of the debuggee, for tests that read what the system
    /// says of it.
    #[cfg(test)]
    pub fn id(&self) -> io::Result<u32> {
        Ok(self.process)
    }
}

impl Drop for Target {
    fn drop(&mut self) {
        // A session ends its process itself and reports what failed. This is
        // for a process whose start failed part way: nothing can be returned
        // from here, and the system kills it with its thread all the same.
        if !self.traced || self.exited || self.kill().is_err() {
            return;
        }
        let until = Instant::now() + PATIENCE;
        while !self.exited && Instant::now() < until {
            if self.wait(Duration::from_millis(50)).is_err() {
                return;
            }
        }
    }
}
