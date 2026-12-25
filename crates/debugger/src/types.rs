//! What a debugging session accepts and reports.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fmt;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// How to move from the current source line.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Step {
    Over,
    Into,
    Out,
}

/// How to start the process that loads the generated library.
#[derive(Clone, Debug)]
pub struct Launch {
    pub program: PathBuf,
    pub arguments: Vec<OsString>,
    /// Where stdout and stderr of the process are written.
    pub log: PathBuf,
    /// The library whose code is debugged: that file and no other. `None`
    /// is a process that loads no generated library.
    pub library: Option<PathBuf>,
    /// Directories searched for the library's PDB.
    pub symbols: Vec<PathBuf>,
    /// Set from another thread to pause a run in progress; the run then
    /// returns `Stop::Paused`. The session clears it when it acts.
    pub pause: Arc<AtomicBool>,
}

/// What the frame at a position keeps of the instance its function runs for.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ReceiverRole {
    /// The function runs for no instance.
    #[default]
    Free,
    /// The instance is in the parameter `p0` of the frame.
    Receiver,
    /// It runs for an instance the frame does not keep.
    Unavailable,
}

/// One process that was running when [`crate::processes`] was asked.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Process {
    pub id: u32,
    pub parent: u32,
    /// The file name of its program.
    pub program: String,
}

/// The lines of one breakpoint, grouped by each writing of its code.
pub type Writings = Vec<Vec<Breakpoint>>;

/// A position in generated source, as the compiler's map reports it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Breakpoint {
    /// The file name, or any tail of its path, e.g. `functions.rs`.
    pub file: String,
    pub line: u32,
    pub role: ReceiverRole,
    /// For a breakpoint on a use of a macro or collapsed graph, how many uses
    /// that use is itself inside of: the stop is at it and not inside it.
    pub use_depth: Option<usize>,
}

/// What of the authored program a generated line is code of.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Operation {
    /// The uses of macros and collapsed graphs it was written through,
    /// outermost first.
    pub through: Vec<u32>,
    /// The nodes written on the line. One number names one node on every line.
    pub nodes: Vec<u32>,
}

/// The operation of each line that has one, by the file as the scope of a step
/// names it and then by line.
pub type Operations = BTreeMap<String, BTreeMap<u32, Operation>>;

/// The instance a frame at a position of `role` runs for, when the position
/// proves there is one and `read` finds it in the frame.
pub(crate) fn instance(role: ReceiverRole, read: impl FnOnce(&str) -> Local) -> Option<u64> {
    if role != ReceiverRole::Receiver {
        return None;
    }
    match read("p0") {
        Local::Known(id) if id != 0 => Some(id),
        _ => None,
    }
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
    /// The process ended without ever loading the library it was to load.
    NotLoaded(PathBuf),
    /// The process is not stopped, so there is nothing to continue or step.
    NotStopped,
    /// The process has ended.
    Ended,
    /// No event arrived within the limit.
    Timeout(Duration),
    /// This failed, and then the process could not be let go.
    Frozen(Box<Error>, io::Error),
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
            Self::NotLoaded(library) => {
                out.write_str("the process never loaded ")?;
                library.display().fmt(out)
            }
            Self::NotStopped => out.write_str("the process is not stopped"),
            Self::Ended => out.write_str("the process has ended"),
            Self::Timeout(_) => out.write_str("the process did not stop in time"),
            Self::Frozen(first, left) => {
                first.fmt(out)?;
                out.write_str("; the process could not be let go: ")?;
                left.fmt(out)
            }
        }
    }
}

impl std::error::Error for Error {}

#[cfg(test)]
mod tests {
    use super::{Local, ReceiverRole, instance};

    #[test]
    fn only_a_position_that_proves_a_receiver_names_an_instance() {
        let held = |_: &str| Local::Known(41);
        assert_eq!(instance(ReceiverRole::Receiver, held), Some(41));
        // The first parameter of a function of no instance may be any number.
        assert_eq!(instance(ReceiverRole::Free, held), None);
        assert_eq!(instance(ReceiverRole::Unavailable, held), None);
        let none = |_: &str| Local::Known(0);
        assert_eq!(instance(ReceiverRole::Receiver, none), None);
        let gone = |_: &str| Local::Unavailable;
        assert_eq!(instance(ReceiverRole::Receiver, gone), None);
        let named = |name: &str| match name {
            "p0" => Local::Known(7),
            _ => Local::Unavailable,
        };
        assert_eq!(instance(ReceiverRole::Receiver, named), Some(7));
    }
}

/// One arrival of execution at a node, as a Debug build of the game records it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Pass {
    pub site: u32,
    /// The instance it ran for, 0 for none.
    pub instance: u64,
}

/// The arrivals since the last look, oldest first.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Passage {
    pub passes: Vec<Pass>,
    /// Arrivals that were written over before they could be handed on.
    pub dropped: u64,
}

/// What takes the arrivals; it leaves them when it cannot take them yet.
pub type Sink = Box<dyn FnMut(&mut Passage) + Send>;

/// What a host says of a place that is reached: whether the game is held there.
/// It is given the breakpoints that stand at it, reads the parameters and
/// locals of the stopped frame by name and size in bytes, and runs nothing of
/// the game.
pub type Judge = Box<dyn FnMut(&Frame, &[&Writings], &dyn Fn(&str, u64) -> Local) -> bool + Send>;
