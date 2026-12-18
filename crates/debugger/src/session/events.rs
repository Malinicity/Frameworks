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
                    self.module = None;
                    for point in &mut self.points {
                        point.armed = false;
                        point.address = None;
                    }
                }
            }
            EXIT_PROCESS => {
                let code = word(0) as u32;
                self.ended = Some(code);
                sys::resume(event.process, event.thread, true)?;
                let _ = self.child.wait();
                return Ok(Some(Ev::Exited(code)));
            }
            EXCEPTION => {
                let code = word(0) as u32;
                let address = word(2);
                match code {
                    SINGLE_STEP => {
                        if let Some(index) = self.rearm.take() {
                            self.set_armed(index, true)?;
                        }
                        self.hold(event, event.thread);
                        return Ok(Some(Ev::Step));
                    }
                    BREAKPOINT => {
                        if let Some(index) = self.point_at(address) {
                            sys::jump(
                                event.thread,
                                address,
                                self.registers_of(event.thread)?.eflags,
                            )?;
                            self.hold(event, event.thread);
                            return Ok(Some(Ev::Hit(index)));
                        }
                        if self.breaking {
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

    fn loaded(&mut self, file: u64, base: u64) -> Result<(), Error> {
        let file = file as usize;
        let path = sys::path_of(file);
        let ours = path
            .as_ref()
            .and_then(|found| found.file_name())
            .is_some_and(|name| {
                let name = name.to_string_lossy().to_lowercase();
                name.starts_with(&self.library) && name.ends_with(".dll")
            });
        if ours && let Some(path) = path {
            sys::symbols_load(self.process, file, base)
                .map_err(|error| Error::NoSymbols(error.to_string()))?;
            self.module = Some(Module { base, path });
            for index in 0..self.points.len() {
                self.resolve(index)?;
            }
        }
        sys::close(file);
        Ok(())
    }
}

impl Drop for Session {
    /// End the process. A process cannot finish exiting while the debugger
    /// holds one of its events, so the held event is let go and the rest
    /// are drained until the exit is reported.
    fn drop(&mut self) {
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
