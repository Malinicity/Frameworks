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
        self.dispatch(event).map_err(|error| {
            // An exit is let go of before anything about it can fail.
            if self.ended.is_some() {
                return error;
            }
            match sys::resume(event.process, event.thread, true) {
                Ok(()) => error,
                Err(left) => Error::Frozen(Box::new(error), left),
            }
        })
    }

    /// Tell `report` what ending the process could not do, should the session
    /// be dropped and fail at it: nothing can be returned from there.
    pub fn report_to(&mut self, report: Box<dyn FnOnce(Error) + Send>) {
        self.report = Some(report);
    }

    /// End the process. A process cannot finish exiting while the debugger
    /// holds one of its events, so the held event is let go and the rest
    /// are drained until the exit is reported. Every step is tried, and the
    /// first that failed is returned.
    fn finish(&mut self) -> Result<(), Error> {
        sys::symbols_stop(self.process);
        if self.ended.is_some() {
            return Ok(());
        }
        let mut failed = self.child.kill().err();
        if let Some(held) = self.held.take() {
            failed = failed.or(sys::resume(self.pid, held.event, true).err());
        }
        let limit = Duration::from_secs(10);
        let until = Instant::now() + limit;
        let mut exited = false;
        while !exited && Instant::now() < until {
            let Some(event) = sys::wait(100) else {
                continue;
            };
            failed = failed.or(sys::resume(event.process, event.thread, true).err());
            exited = event.code == EXIT_PROCESS;
        }
        // Waiting for a process that did not exit would never return.
        if exited {
            failed = failed.or(self.child.wait().err());
        } else if self.child.try_wait()?.is_none() {
            return Err(failed.map_or(Error::Timeout(limit), Error::Io));
        }
        failed.map_or(Ok(()), |error| Err(Error::Io(error)))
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
                    self.watch.unloaded();
                }
            }
            EXIT_PROCESS => {
                let code = word(0) as u32;
                self.ended = Some(code);
                sys::resume(event.process, event.thread, true)?;
                self.child.wait()?;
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
    fn drop(&mut self) {
        if let Err(error) = self.finish()
            && let Some(report) = self.report.take()
        {
            report(error);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Held, Session};
    use crate::Launch;
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;
    use std::sync::mpsc;

    #[test]
    fn what_ending_a_process_could_not_do_is_reported() -> Result<(), Box<dyn std::error::Error>> {
        let launch = Launch {
            program: PathBuf::from("cmd"),
            arguments: ["/c", "exit 0"].iter().map(Into::into).collect(),
            log: PathBuf::from("NUL"),
            library: None,
            symbols: Vec::new(),
            pause: Arc::new(AtomicBool::new(false)),
        };
        // An event of no thread cannot be let go.
        let unknown = Held {
            event: 0x7fff_fff0,
            focus: 0,
        };
        for (held, told) in [(None, false), (Some(unknown), true)] {
            let mut session = Session::launch(&launch)?;
            let (send, receive) = mpsc::channel();
            session.report_to(Box::new(move |error| drop(send.send(error.to_string()))));
            session.held = held;
            drop(session);
            let said = receive.try_recv().ok();
            assert_eq!(said.is_some(), told, "{said:?}");
        }
        Ok(())
    }
}
