//! A debugging session over one process.

use crate::passes::Tap;
use crate::sys::{self, Registers};
use crate::{Breakpoint, Error, Frame, Launch, Local, ReceiverRole, Sink, Stop, Writings};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

mod events;
mod stepping;
mod traps;

use traps::Trap;

const DEBUG_ONLY_THIS_PROCESS: u32 = 0x2;
/// Windows gives a process started by a debugger its debugging heap, under which
/// the engine took seconds longer to start. This variable keeps the normal one.
const NORMAL_HEAP: (&str, &str) = ("_NO_DEBUG_HEAP", "1");
const TRAP: u32 = 0x100;
const INT3: u8 = 0xcc;
const RSP: u32 = 335;
const RBP: u32 = 334;

struct Module {
    base: u64,
    path: PathBuf,
}

/// Where the process is frozen: the thread whose event is held, and the one
/// whose registers are inspected and stepped.
#[derive(Clone, Copy)]
struct Held {
    event: u32,
    focus: u32,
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
    child: Child,
    process: usize,
    pid: u32,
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
    /// The registers of each frame of the last stack that was asked for.
    walked: Vec<Registers>,
    /// A trap lifted to run the instruction it covers.
    rearm: Option<u64>,
    breaking: bool,
    started: bool,
    ended: Option<u32>,
    pause: Arc<AtomicBool>,
    /// The table of arrivals that is read while the game runs.
    tap: Option<Tap>,
    /// Where the breakpoints to hold from now on arrive.
    changes: Option<Receiver<Vec<Writings>>>,
    /// Addresses that held a trap: a thread may still report one it had
    /// already run when the byte was put back.
    lifted: BTreeSet<u64>,
}

impl Session {
    /// Start the process under the debugger. It runs until `run` is called
    /// for the first time; nothing of it is observed before.
    pub fn launch(launch: &Launch) -> Result<Self, Error> {
        let log = File::create(&launch.log)?;
        let child = Command::new(&launch.program)
            .args(&launch.arguments)
            .creation_flags(DEBUG_ONLY_THIS_PROCESS)
            .env(NORMAL_HEAP.0, NORMAL_HEAP.1)
            .stdin(Stdio::null())
            .stdout(log.try_clone()?)
            .stderr(log)
            .spawn()?;
        let process = child.as_raw_handle() as usize;
        let search: Vec<String> = launch
            .symbols
            .iter()
            .map(|path| path.to_string_lossy().into_owned())
            .collect();
        sys::symbols_start(process, &search.join(";"))?;
        Ok(Self {
            pid: child.id(),
            child,
            process,
            library: launch.library.clone(),
            seen: false,
            main: 0,
            module: None,
            points: Vec::new(),
            unresolved: Vec::new(),
            traps: BTreeMap::new(),
            held: None,
            walked: Vec::new(),
            rearm: None,
            breaking: false,
            started: false,
            ended: None,
            pause: Arc::clone(&launch.pause),
            tap: None,
            changes: None,
            lifted: BTreeSet::new(),
        })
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

    /// Whether the game is to be held at `stop`: a breakpoint reached by an
    /// instance other than `only` (0 is every instance) is passed over, and
    /// the game runs on to its next stop, which is judged the same way. Only
    /// a position that proves which instance it runs for is filtered. The
    /// instances passed over are added to `passed`. Any other stop is
    /// returned as it is.
    pub fn only_instance(
        &mut self,
        mut stop: Stop,
        limit: Duration,
        only: &AtomicU64,
        passed: &mut Vec<u64>,
    ) -> Result<Stop, Error> {
        while let Stop::Breakpoint { frame, .. } = &stop {
            if !self.skip_hit(frame.address, only, passed) {
                break;
            }
            stop = self.run(limit)?;
        }
        Ok(stop)
    }

    fn skip_hit(&self, at: u64, only: &AtomicU64, passed: &mut Vec<u64>) -> bool {
        let wanted = only.load(Ordering::Acquire);
        if wanted == 0 {
            return false;
        }
        let Some(id) = self.instance(self.role_at(at)) else {
            return false;
        };
        if id == wanted {
            return false;
        }
        if !passed.contains(&id) {
            passed.push(id);
        }
        true
    }

    /// The instance the stopped frame runs for, when its position is one that
    /// proves there is one.
    pub fn instance(&self, role: ReceiverRole) -> Option<u64> {
        crate::types::instance(role, |name| self.local(name))
    }

    /// A word-sized parameter or local of the frame where execution stopped.
    pub fn local(&self, name: &str) -> Local {
        let Some(held) = self.held else {
            return Local::Unavailable;
        };
        match sys::registers(held.focus) {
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
        let mut regs = *regs;
        // A caller is at the address it returns to: its names are those of the
        // call, which is just before.
        if depth > 0 {
            regs.rip = regs.rip.saturating_sub(1);
        }
        self.read_in(&regs, name, size)
    }

    fn read_in(&self, regs: &Registers, name: &str, size: u64) -> Local {
        let Some(module) = &self.module else {
            return Local::Unavailable;
        };
        let found = sys::local(self.process, regs, module.base, (name, size));
        let Some((register, offset)) = found else {
            return Local::Unavailable;
        };
        let base = match register {
            RSP => regs.rsp,
            RBP => regs.rbp,
            _ => return Local::Unavailable,
        };
        let mut word = [0u8; 8];
        let held = usize::try_from(size)
            .ok()
            .and_then(|size| word.get_mut(..size));
        let (Some(address), Some(held)) = (base.checked_add_signed(offset), held) else {
            return Local::Unavailable;
        };
        match sys::read(self.process, address, held) {
            Ok(()) => Local::Known(u64::from_le_bytes(word)),
            Err(_) => Local::Unavailable,
        }
    }

    /// The calls the stopped thread is inside of whose code is the library's,
    /// innermost first. What the engine does between two of them is not told.
    pub fn stack(&mut self) -> Result<Vec<Frame>, Error> {
        let held = self.held.ok_or(Error::NotStopped)?;
        let module = self.module.as_ref().ok_or(Error::NotStopped)?;
        self.walked = sys::stack(self.process, held.focus, module.base)?;
        let library = module.path.clone();
        let numbered = self.walked.iter().enumerate();
        let frames = numbered.map(|(depth, regs)| {
            let at = regs.rip.saturating_sub(u64::from(depth > 0));
            let place = sys::line_at(self.process, at);
            Frame {
                thread: held.focus,
                address: regs.rip,
                function: sys::function_at(self.process, at),
                file: place.as_ref().map(|found| found.0.clone()),
                line: place.map(|found| found.1),
                library: Some(library.clone()),
            }
        });
        Ok(frames.collect())
    }

    /// The frame where execution is stopped.
    pub fn frame(&self) -> Result<Frame, Error> {
        let held = self.held.ok_or(Error::NotStopped)?;
        let regs = sys::registers(held.focus)?;
        let place = sys::line_at(self.process, regs.rip);
        Ok(Frame {
            thread: held.focus,
            address: regs.rip,
            function: sys::function_at(self.process, regs.rip),
            file: place.as_ref().map(|found| found.0.clone()),
            line: place.map(|found| found.1),
            library: self.module.as_ref().map(|module| module.path.clone()),
        })
    }

    fn registers(&self) -> Result<Registers, Error> {
        let held = self.held.ok_or(Error::NotStopped)?;
        Ok(sys::registers(held.focus)?)
    }

    /// Let the process execute: one instruction when `single`, otherwise
    /// until the next event that stops it.
    fn go(&mut self, single: bool, deadline: Instant) -> Result<Ev, Error> {
        if self.ended.is_some() {
            return Err(Error::Ended);
        }
        self.take_points()?;
        if self.started {
            self.walked.clear();
            let held = self.held.take().ok_or(Error::NotStopped)?;
            let regs = sys::registers(held.focus)?;
            let over = self.armed(regs.rip);
            if over {
                self.set_armed(regs.rip, false)?;
                self.rearm = Some(regs.rip);
            }
            let flags = if single || over {
                regs.eflags | TRAP
            } else {
                regs.eflags & !TRAP
            };
            if flags != regs.eflags {
                sys::jump(held.focus, regs.rip, flags)?;
            }
            sys::resume(self.pid, held.event, true)?;
            let event = self.wait_event(deadline)?;
            if !single && over && matches!(event, Ev::Step) {
                return self.go(false, deadline);
            }
            return Ok(event);
        }
        self.started = true;
        self.wait_event(deadline)
    }

    fn stop_of(&mut self, event: Ev, stepping: bool) -> Result<Option<Stop>, Error> {
        Ok(match event {
            // A trap that is only the step's own stops nobody.
            Ev::Hit(address) => match self.asked_at(address) {
                Some(index) => Some(Stop::Breakpoint {
                    index,
                    frame: self.frame()?,
                }),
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

    fn wait_event(&mut self, deadline: Instant) -> Result<Ev, Error> {
        loop {
            if let Some(tap) = &mut self.tap {
                tap.look(self.process, false);
            }
            self.take_points()?;
            let asked = self.pause.swap(false, Ordering::AcqRel);
            if !self.breaking && (asked || Instant::now() >= deadline) {
                sys::interrupt(self.process)?;
                self.breaking = true;
            }
            let Some(event) = sys::wait(50) else {
                continue;
            };
            if let Some(found) = self.handle(&event)? {
                // What led to the stop is handed on with it.
                if let Some(tap) = &mut self.tap {
                    tap.look(self.process, true);
                }
                return Ok(found);
            }
        }
    }
}

fn same_directory(left: &str, right: &str) -> bool {
    let parent = |path: &str| {
        let Some(cut) = path.rfind(['\\', '/']) else {
            return Some(path.to_lowercase());
        };
        path.get(..cut).map(str::to_lowercase)
    };
    parent(left) == parent(right)
}
