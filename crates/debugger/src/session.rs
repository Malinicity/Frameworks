//! A debugging session over one process.

use crate::passes::Tap;
use crate::sys::{Event, Registers, Target};
use crate::watch::Watch;
use crate::{
    Breakpoint, Continuation, Error, Frame, Judge, Launch, Local, Operations, ReceiverRole, Sink,
    Stop, Writings,
};
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

#[cfg(test)]
mod dwarf_tests;
mod events;
mod judge;
mod running;
mod shown;
#[cfg(test)]
mod stack_tests;
mod stepping;
#[cfg(test)]
mod stepping_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tracer_tests;
mod traps;
mod waits;
mod walk;

use running::Passing;
use traps::Trap;

const INT3: u8 = 0xcc;

struct Module {
    base: u64,
    path: PathBuf,
    /// Whether its symbols were loaded.
    symbols: bool,
}

/// Where the process is frozen: the event that is held, and the thread whose
/// registers are inspected and stepped.
#[derive(Clone)]
struct Held {
    event: Event,
    focus: u32,
    /// Whether the focus was paused before it ran what it stands at: a trap
    /// there is still to be hit.
    paused: bool,
}

/// What ended a wait.
enum Ev {
    Step,
    /// An armed trap at this address.
    Hit(u64),
    Interrupted,
    Exited(u32),
}

pub struct Session {
    target: Target,
    library: Option<PathBuf>,
    /// Whether that library was ever loaded.
    seen: bool,
    main: u32,
    module: Option<Module>,
    /// The breakpoints asked for, by the number each was given: for every
    /// time its code was written, the positions of that writing in order.
    points: Vec<Writings>,
    unresolved: Vec<Breakpoint>,
    traps: BTreeMap<u64, Trap>,
    held: Option<Held>,
    /// What each line is code of, when steps go by the program's operations.
    operations: Operations,
    /// At a stop that is at a use of a macro and not inside it, how many uses
    /// that use is inside of.
    use_depth: Option<usize>,
    /// The registers of each frame of the last stack that was asked for, at
    /// the code each is in.
    walked: Vec<Registers>,
    /// A thread that a signal took into its handler as it was getting off the
    /// trap at an address, with its stack pointer there: the handler returns
    /// to the trap, which is no new arrival.
    interrupted: Vec<(u32, u64, u64)>,
    /// The threads of the process.
    threads: BTreeSet<u32>,
    /// A trap lifted for one thread to run the instruction it covers.
    passing: Option<Passing>,
    /// The thread that was last let go to run one instruction.
    stepping: Option<u32>,
    /// A thread whose step waits while another gets off a trap, and whether
    /// the step was reported meanwhile.
    aside: Option<(u32, bool)>,
    breaking: bool,
    started: bool,
    ended: Option<u32>,
    pause: Arc<AtomicBool>,
    /// The table of arrivals that is read while the game runs.
    tap: Option<Tap>,
    /// Those of waits and costs.
    watch: Watch,
    /// Those of the values the frames cannot give.
    values: Option<shown::Values>,
    /// The waits a step goes over to their continuation.
    links: Vec<Continuation>,
    /// Where the breakpoints to hold from now on arrive.
    changes: Option<Receiver<Vec<Writings>>>,
    /// What the host says of each breakpoint that is reached.
    judge: Option<Judge>,
    /// Addresses that held a trap: a thread may still report one it had
    /// already run when the byte was put back.
    lifted: BTreeSet<u64>,
    /// Who is told what ending the process could not do.
    report: Option<Box<dyn FnOnce(Error) + Send>>,
}

impl Session {
    /// Start the process under the debugger. It runs until `run` is called
    /// for the first time; nothing of it is observed before.
    pub fn launch(launch: &Launch) -> Result<Self, Error> {
        Self::launch_with(launch, |_| Ok(()))
    }

    /// `launch`, with what is done to the new process before it is used.
    fn launch_with(
        launch: &Launch,
        prepare: fn(&mut Target) -> io::Result<()>,
    ) -> Result<Self, Error> {
        let target = Target::spawn(launch)?;
        let mut session = Self {
            target,
            library: launch.library.clone(),
            seen: false,
            main: 0,
            module: None,
            points: Vec::new(),
            unresolved: Vec::new(),
            traps: BTreeMap::new(),
            held: None,
            operations: Operations::new(),
            use_depth: None,
            walked: Vec::new(),
            interrupted: Vec::new(),
            threads: BTreeSet::new(),
            passing: None,
            stepping: None,
            aside: None,
            breaking: false,
            started: false,
            ended: None,
            pause: Arc::clone(&launch.pause),
            tap: None,
            watch: Watch::default(),
            values: None,
            links: Vec::new(),
            changes: None,
            judge: None,
            lifted: BTreeSet::new(),
            report: None,
        };
        // From here on a failure drops the session, which ends the process.
        prepare(&mut session.target)?;
        Ok(session)
    }

    /// Take the breakpoints anew from `changes` each time one arrives there,
    /// whether the game is held or running.
    pub fn take_points_from(&mut self, changes: Receiver<Vec<Writings>>) {
        self.changes = Some(changes);
    }

    /// Hand `sink` what execution arrives at while the game runs, read from the
    /// table named `symbol`.
    pub fn follow(&mut self, symbol: &str, sink: Sink) {
        self.tap = Some(Tap::new(symbol, sink));
    }

    /// Occurrences skipped when other writings of their node resolved.
    pub fn take_unresolved(&mut self) -> Vec<Breakpoint> {
        std::mem::take(&mut self.unresolved)
    }

    /// Ask for a stop before the code on a generated source line runs. The
    /// line must hold code once the library is loaded; until then the
    /// request is pending.
    pub fn add_breakpoint(&mut self, at: Breakpoint) -> Result<usize, Error> {
        self.add_group(vec![vec![at]])
    }

    /// One breakpoint for code that was written more than once, such as a
    /// node on two paths: each entry of `writings` holds the lines of one
    /// writing, and the first of them that has code is where it stops. A
    /// writing without code is left out as long as another one has it.
    pub fn add_group(&mut self, writings: Vec<Vec<Breakpoint>>) -> Result<usize, Error> {
        if self.library.is_none() {
            let why = String::from("no library is expected to be loaded");
            return Err(Error::NoSymbols(why));
        }
        self.points.push(writings);
        let index = self.points.len() - 1;
        if self.module.is_some() {
            self.resolve(index..index + 1)?;
        }
        Ok(index)
    }

    /// Run until a stop, an exit, or `limit` has passed (then pause).
    pub fn run(&mut self, limit: Duration) -> Result<Stop, Error> {
        let deadline = Instant::now() + limit;
        loop {
            let event = self.go(false, deadline)?;
            if let Some(stop) = self.stop_of(event, false)? {
                return Ok(stop);
            }
        }
    }

    /// The instance the stopped frame runs for, when its position is one that
    /// proves there is one.
    pub fn instance(&self, role: ReceiverRole) -> Option<u64> {
        crate::types::instance(role, |name| self.local(name))
    }

    /// A word-sized parameter or local of the frame where execution stopped.
    pub fn local(&self, name: &str) -> Local {
        match self.registers() {
            Ok(regs) => self.read_in(&regs, name, 8),
            Err(_) => Local::Unavailable,
        }
    }

    /// A parameter or local of `size` bytes, one or eight, of the frame
    /// `depth` calls out in the last stack that was asked for.
    pub fn local_of(&self, depth: usize, name: &str, size: u64) -> Local {
        let Some(regs) = self.walked.get(depth) else {
            return Local::Unavailable;
        };
        self.read_in(regs, name, size)
    }

    fn read_in(&self, regs: &Registers, name: &str, size: u64) -> Local {
        let Some(module) = &self.module else {
            return Local::Unavailable;
        };
        let Ok(Some(address)) = self.target.local(regs, module.base, name, size) else {
            return Local::Unavailable;
        };
        let mut word = [0u8; 8];
        let held = usize::try_from(size)
            .ok()
            .and_then(|size| word.get_mut(..size));
        let Some(held) = held else {
            return Local::Unavailable;
        };
        match self.target.read(address, held) {
            Ok(()) => Local::Known(u64::from_le_bytes(word)),
            Err(_) => Local::Unavailable,
        }
    }

    /// The calls the stopped thread is inside of whose code is the library's,
    /// innermost first. What the engine does between two of them is not told.
    pub fn stack(&mut self) -> Result<Vec<Frame>, Error> {
        let thread = self.focus()?;
        let module = self.module.as_ref().ok_or(Error::NotStopped)?;
        let (base, library) = (module.base, module.path.clone());
        let mut walked = Vec::new();
        let mut addresses = Vec::new();
        for held in self.target.stack(thread)? {
            let mut regs = held.registers;
            let address = regs.rip;
            // A caller is at the address it returns to: its line and names
            // are those of the call, which is just before.
            regs.rip = address.saturating_sub(u64::from(held.returns));
            if self.target.module_of(regs.rip)? == Some(base) {
                walked.push(regs);
                addresses.push(address);
            }
        }
        self.walked = walked;
        let frames =
            self.walked.iter().zip(addresses).map(|(regs, address)| {
                self.frame_at(thread, address, regs.rip, Some(library.clone()))
            });
        frames.collect()
    }

    /// The frame where execution is stopped.
    pub fn frame(&self) -> Result<Frame, Error> {
        let thread = self.focus()?;
        let rip = self.target.registers(thread)?.rip;
        let library = self.module.as_ref().map(|module| module.path.clone());
        self.frame_at(thread, rip, rip, library)
    }

    /// The frame of `thread` at `address`, named by the code at `code`.
    fn frame_at(
        &self,
        thread: u32,
        address: u64,
        code: u64,
        library: Option<PathBuf>,
    ) -> Result<Frame, Error> {
        let place = self.target.line_at(code)?;
        Ok(Frame {
            thread,
            address,
            function: self.target.function_at(code)?,
            file: place.as_ref().map(|found| found.0.clone()),
            line: place.map(|found| found.1),
            library,
        })
    }

    /// The thread that is inspected and stepped.
    fn focus(&self) -> Result<u32, Error> {
        let held = self.held.as_ref().ok_or(Error::NotStopped)?;
        Ok(held.focus)
    }

    fn registers(&self) -> Result<Registers, Error> {
        Ok(self.target.registers(self.focus()?)?)
    }

    fn stop_of(&mut self, event: Ev, stepping: bool) -> Result<Option<Stop>, Error> {
        Ok(match event {
            // A trap that is only the step's own stops nobody.
            Ev::Hit(address) => match self.asked_at(address) {
                Some(index) => Some(self.breakpoint_stop(address, index)?),
                None => None,
            },
            Ev::Interrupted => Some(Stop::Paused {
                frame: self.frame()?,
            }),
            Ev::Exited(code) => Some(Stop::Exited(code)),
            Ev::Step if stepping => Some(Stop::Stepped {
                frame: self.frame()?,
            }),
            Ev::Step => None,
        })
    }

    /// The stop of breakpoint `index`, reached at `address`.
    fn breakpoint_stop(&mut self, address: u64, index: usize) -> Result<Stop, Error> {
        self.use_depth = self.use_depth_at(address);
        Ok(Stop::Breakpoint {
            index,
            frame: self.frame()?,
        })
    }

    /// Read the tables of the game when it is time to, or `now`.
    fn look(&mut self, now: bool) {
        if let Some(tap) = &mut self.tap {
            tap.look(&self.target, now);
        }
        self.watch.look(&self.target, now);
    }
}

fn same_directory(left: &str, right: &str) -> bool {
    let parent = |path: &str| {
        let Some(cut) = path.rfind('/') else {
            return Some(String::from(path));
        };
        path.get(..cut).map(String::from)
    };
    parent(left) == parent(right)
}
