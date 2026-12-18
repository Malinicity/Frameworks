//! A debugging session over one process.

use crate::sys::{self, Registers};
use crate::{Breakpoint, Error, Frame, Launch, Local, Stop};
use std::fs::File;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

mod events;
mod stepping;

const DEBUG_ONLY_THIS_PROCESS: u32 = 0x2;
const TRAP: u32 = 0x100;
const INT3: u8 = 0xcc;
const RSP: u32 = 335;
const RBP: u32 = 334;

struct Module {
    base: u64,
    path: PathBuf,
}

struct Point {
    at: Breakpoint,
    address: Option<u64>,
    original: u8,
    armed: bool,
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
    Hit(usize),
    Interrupted,
    Exited(u32),
}

pub struct Session {
    child: Child,
    process: usize,
    pid: u32,
    library: String,
    main: u32,
    module: Option<Module>,
    points: Vec<Point>,
    held: Option<Held>,
    rearm: Option<usize>,
    breaking: bool,
    started: bool,
    ended: Option<u32>,
    pause: Arc<AtomicBool>,
}

impl Session {
    /// Start the process under the debugger. It runs until `run` is called
    /// for the first time; nothing of it is observed before.
    pub fn launch(launch: &Launch) -> Result<Self, Error> {
        let log = File::create(&launch.log)?;
        let child = Command::new(&launch.program)
            .args(&launch.arguments)
            .creation_flags(DEBUG_ONLY_THIS_PROCESS)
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
            library: launch.library.to_lowercase(),
            main: 0,
            module: None,
            points: Vec::new(),
            held: None,
            rearm: None,
            breaking: false,
            started: false,
            ended: None,
            pause: Arc::clone(&launch.pause),
        })
    }

    /// Ask for a stop before the code on a generated source line runs. The
    /// line must hold code once the library is loaded; until then the
    /// request is pending.
    pub fn add_breakpoint(&mut self, at: Breakpoint) -> Result<usize, Error> {
        self.points.push(Point {
            at,
            address: None,
            original: 0,
            armed: false,
        });
        let index = self.points.len() - 1;
        if self.module.is_some() {
            self.resolve(index)?;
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
    /// instance other than `only` (the word the frame keeps as `receiver`;
    /// 0 is every instance) is passed over, and the game runs on to its next
    /// stop, which is judged the same way. The instances passed over are
    /// added to `passed`. Any other stop is returned as it is.
    pub fn only_instance(
        &mut self,
        mut stop: Stop,
        limit: Duration,
        only: &AtomicU64,
        receiver: &str,
        passed: &mut Vec<u64>,
    ) -> Result<Stop, Error> {
        while let Stop::Breakpoint { .. } = &stop {
            let wanted = only.load(Ordering::Acquire);
            let Local::Known(id) = self.local(receiver) else {
                break;
            };
            if wanted == 0 || id == wanted {
                break;
            }
            if !passed.contains(&id) {
                passed.push(id);
            }
            stop = self.run(limit)?;
        }
        Ok(stop)
    }

    /// A word-sized parameter or local of the frame where execution stopped.
    pub fn local(&self, name: &str) -> Local {
        let Some(held) = self.held else {
            return Local::Unavailable;
        };
        let Ok(regs) = sys::registers(held.focus) else {
            return Local::Unavailable;
        };
        let Some((register, offset)) = sys::local(self.process, &regs, name) else {
            return Local::Unavailable;
        };
        let base = match register {
            RSP => regs.rsp,
            RBP => regs.rbp,
            _ => return Local::Unavailable,
        };
        let mut word = [0u8; 8];
        let address = base.wrapping_add_signed(offset);
        match sys::read(self.process, address, &mut word) {
            Ok(()) => Local::Known(u64::from_le_bytes(word)),
            Err(_) => Local::Unavailable,
        }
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

    fn point_at(&self, address: u64) -> Option<usize> {
        let found = |point: &Point| point.armed && point.address == Some(address);
        self.points.iter().position(found)
    }

    fn resolve(&mut self, index: usize) -> Result<(), Error> {
        let process = self.process;
        let Some(point) = self.points.get_mut(index) else {
            return Ok(());
        };
        let found = sys::address_of(process, &point.at.file, point.at.line);
        let Some((address, _)) = found.filter(|(_, line)| *line == point.at.line) else {
            return Err(Error::NotExecutable(point.at.clone()));
        };
        let mut byte = 0u8;
        sys::read(process, address, std::slice::from_mut(&mut byte))?;
        point.original = byte;
        point.address = Some(address);
        sys::write(process, address, &[INT3])?;
        point.armed = true;
        Ok(())
    }

    fn set_armed(&mut self, index: usize, armed: bool) -> Result<(), Error> {
        let process = self.process;
        let Some(point) = self.points.get_mut(index) else {
            return Ok(());
        };
        let Some(address) = point.address else {
            return Ok(());
        };
        let byte = if armed { INT3 } else { point.original };
        sys::write(process, address, &[byte])?;
        point.armed = armed;
        Ok(())
    }

    /// Let the process execute: one instruction when `single`, otherwise
    /// until the next event that stops it.
    fn go(&mut self, single: bool, deadline: Instant) -> Result<Ev, Error> {
        if self.ended.is_some() {
            return Err(Error::Ended);
        }
        if self.started {
            let held = self.held.take().ok_or(Error::NotStopped)?;
            let regs = sys::registers(held.focus)?;
            let over = self.point_at(regs.rip);
            if let Some(index) = over {
                self.set_armed(index, false)?;
                self.rearm = Some(index);
            }
            let flags = if single || over.is_some() {
                regs.eflags | TRAP
            } else {
                regs.eflags & !TRAP
            };
            if flags != regs.eflags {
                sys::jump(held.focus, regs.rip, flags)?;
            }
            sys::resume(self.pid, held.event, true)?;
            let event = self.wait_event(deadline)?;
            if !single && over.is_some() && matches!(event, Ev::Step) {
                return self.go(false, deadline);
            }
            return Ok(event);
        }
        self.started = true;
        self.wait_event(deadline)
    }

    fn stop_of(&mut self, event: Ev, stepping: bool) -> Result<Option<Stop>, Error> {
        Ok(match event {
            Ev::Hit(index) => {
                if self
                    .points
                    .get(index)
                    .is_some_and(|point| point.at.line == 0)
                {
                    return Ok(None);
                }
                Some(Stop::Breakpoint {
                    index,
                    frame: self.frame()?,
                })
            }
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
            let asked = self.pause.swap(false, Ordering::AcqRel);
            if !self.breaking && (asked || Instant::now() >= deadline) {
                sys::interrupt(self.process)?;
                self.breaking = true;
            }
            let Some(event) = sys::wait(50) else {
                continue;
            };
            if let Some(found) = self.handle(&event)? {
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
