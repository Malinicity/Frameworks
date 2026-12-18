//! What a debugging session accepts and reports.

use std::ffi::OsString;
use std::fmt;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// How to start the process that loads the generated library.
#[derive(Clone, Debug)]
pub struct Launch {
    pub program: PathBuf,
    pub arguments: Vec<OsString>,
    /// Where stdout and stderr of the process are written.
    pub log: PathBuf,
    /// The library is recognised by this file-name prefix.
    pub library: String,
    /// Directories searched for the library's PDB.
    pub symbols: Vec<PathBuf>,
    /// Set from another thread to pause a run in progress; the run then
    /// returns `Stop::Paused`. The session clears it when it acts.
    pub pause: Arc<AtomicBool>,
}

/// A position in generated source, as the compiler's map reports it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Breakpoint {
    /// The file name, or any tail of its path, e.g. `functions.rs`.
    pub file: String,
    pub line: u32,
}

/// A word-sized local of the frame where execution stopped.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Local {
    Known(u64),
    /// The frame holds no such value, or the build did not keep it.
    Unavailable,
}

/// Where execution stopped.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Frame {
    pub thread: u32,
    pub address: u64,
    pub function: Option<String>,
    pub file: Option<String>,
    pub line: Option<u32>,
    /// The library that holds the code, when it does.
    pub library: Option<PathBuf>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Stop {
    /// A breakpoint was reached, before the code on its line ran.
    Breakpoint { index: usize, frame: Frame },
    /// A step finished on a different source line.
    Stepped { frame: Frame },
    /// The process was paused by request.
    Paused { frame: Frame },
    /// The process ended with this exit code.
    Exited(u32),
}

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    /// The platform has no supported native debugger.
    Unsupported,
    /// The breakpoint's line holds no code in the library's symbols.
    NotExecutable(Breakpoint),
    /// The library's symbols could not be loaded.
    NoSymbols(String),
    /// The process is not stopped, so there is nothing to continue or step.
    NotStopped,
    /// The process has ended.
    Ended,
    /// No event arrived within the limit.
    Timeout(Duration),
}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => error.fmt(out),
            Self::Unsupported => out.write_str("no native debugger exists for this platform"),
            Self::NotExecutable(point) => {
                out.write_str("no code at ")?;
                out.write_str(&point.file)?;
                out.write_str(":")?;
                point.line.fmt(out)
            }
            Self::NoSymbols(reason) => {
                out.write_str("the library has no usable symbols: ")?;
                out.write_str(reason)
            }
            Self::NotStopped => out.write_str("the process is not stopped"),
            Self::Ended => out.write_str("the process has ended"),
            Self::Timeout(_) => out.write_str("the process did not stop in time"),
        }
    }
}

impl std::error::Error for Error {}
