//! Reacting to what the debugged process reports: library loads, exits,
//! breakpoints and steps, and ending the process cleanly.

use super::{Ev, Held, Module, Session};
use crate::Error;
use crate::sys::{self, Event, Registers};
use std::time::{Duration, Instant};

const EXCEPTION: u32 = 1;
const CREATE_PROCESS: u32 = 3;
const EXIT_PROCESS: u32 = 5;
const LOAD_DLL: u32 = 6;
const UNLOAD_DLL: u32 = 7;
const BREAKPOINT: u32 = 0x8000_0003;
const SINGLE_STEP: u32 = 0x8000_0004;

impl Session {
    /// Deal with one event; when that fails the process is let go of the
    /// event all the same, so it is never left frozen.
    pub(super) fn handle(&mut self, event: &Event) -> Result<Option<Ev>, Error> {
        let outcome = self.dispatch(event);
        if outcome.is_err() {
            let _ = sys::resume(event.process, event.thread, true);
        }
        outcome
    }

    fn dispatch(&mut self, event: &Event) -> Result<Option<Ev>, Error> {
        let word = |at: usize| match event.words.get(at) {
            Some(held) => *held,
            None => 0,
        };
        let mut handled = true;
        match event.code {
            CREATE_PROCESS => {
                self.main = event.thread;
                sys::close(word(0) as usize);
            }
            LOAD_DLL => self.loaded(word(0), word(1))?,
            UNLOAD_DLL => {
                if self
                    .module
                    .as_ref()
                    .is_some_and(|module| module.base == word(0))
                {
                    // The code went away with the bytes that were patched.
                    self.module = None;
                    self.traps.clear();
                    self.rearm = None;
                }
            }
            EXIT_PROCESS => {
                let code = word(0) as u32;
                self.ended = Some(code);
                sys::resume(event.process, event.thread, true)?;
                let _ = self.child.wait();
                if let Some(library) = self.library.as_ref().filter(|_| !self.seen) {
                    return Err(Error::NotLoaded(library.clone()));
                }
                return Ok(Some(Ev::Exited(code)));
            }
            EXCEPTION => {
                let code = word(0) as u32;
                let address = word(2);
                match code {
                    SINGLE_STEP => {
                        if let Some(address) = self.rearm.take() {
                            self.set_armed(address, true)?;
                        }
                        self.hold(event, event.thread);
                        return Ok(Some(Ev::Step));
                    }
                    BREAKPOINT => {
                        self.closing(address)?;
                        if self.armed(address) {
                            sys::jump(
                                event.thread,
                                address,
                                self.registers_of(event.thread)?.eflags,
                            )?;
                            self.hold(event, event.thread);
                            return Ok(Some(Ev::Hit(address)));
                        }
                        if self.lifted.contains(&address) {
                            // Run the instruction the trap stood on.
                            let eflags = self.registers_of(event.thread)?.eflags;
                            sys::jump(event.thread, address, eflags)?;
                        } else if self.breaking {
                            self.breaking = false;
                            self.hold(event, self.main);
                            return Ok(Some(Ev::Interrupted));
                        }
                    }
                    _ => handled = false,
                }
            }
            _ => {}
        }
        sys::resume(event.process, event.thread, handled)?;
        Ok(None)
    }

    fn registers_of(&self, thread: u32) -> Result<Registers, Error> {
        Ok(sys::registers(thread)?)
    }

    fn hold(&mut self, event: &Event, focus: u32) {
        self.held = Some(Held {
            event: event.thread,
            focus,
        });
    }

    /// A library was mapped. The handle of its file is closed whatever came
    /// of it.
    fn loaded(&mut self, file: u64, base: u64) -> Result<(), Error> {
        let file = file as usize;
        let outcome = self.loaded_inner(file, base);
        sys::close(file);
        outcome
    }

    fn loaded_inner(&mut self, file: usize, base: u64) -> Result<(), Error> {
        let Some(expected) = &self.library else {
            return Ok(());
        };
        // Both names are resolved, so that two spellings of one file, the
        // extended-length prefix included, are one and no other file is.
        let Some(path) = sys::path_of(file) else {
            return Ok(());
        };
        let same = match (path.canonicalize(), expected.canonicalize()) {
            (Ok(found), Ok(wanted)) => found == wanted,
            _ => false,
        };
        if !same {
            return Ok(());
        }
        self.seen = true;
        let loaded = sys::symbols_load(self.process, file, base);
        match loaded {
            Ok(()) => {
                self.module = Some(Module { base, path });
                // Before any code of the library runs, so nothing is missed.
                self.attach_values();
                self.resolve(0..self.points.len())?;
                self.watch_for_close()
            }
            // A build that keeps no lines runs as long as nobody asks for one.
            Err(_) if self.points.is_empty() => {
                self.module = Some(Module { base, path });
                Ok(())
            }
            Err(error) => Err(Error::NoSymbols(error.to_string())),
        }
    }
}

impl Drop for Session {
    /// End the process. A process cannot finish exiting while the debugger
    /// holds one of its events, so the held event is let go and the rest
    /// are drained until the exit is reported.
    fn drop(&mut self) {
        sys::symbols_stop(self.process);
        if self.ended.is_some() {
            return;
        }
        let _ = self.child.kill();
        if let Some(held) = self.held.take() {
            let _ = sys::resume(self.pid, held.event, true);
        }
        let until = Instant::now() + Duration::from_secs(10);
        while Instant::now() < until {
            let Some(event) = sys::wait(100) else {
                continue;
            };
            let _ = sys::resume(event.process, event.thread, true);
            if event.code == EXIT_PROCESS {
                break;
            }
        }
        let _ = self.child.wait();
    }
}
