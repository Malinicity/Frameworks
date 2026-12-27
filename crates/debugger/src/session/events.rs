//! Reacting to what the debugged process reports: library loads, exits,
//! breakpoints and steps, and ending the process cleanly.

use super::{Ev, Held, Module, Session};
use crate::Error;
use crate::sys::{self, Event, EventKind};
use std::path::PathBuf;
use std::time::{Duration, Instant};

impl Session {
    /// Deal with one event; when that fails the process is let go of the
    /// event all the same, so it is never left frozen.
    pub(super) fn handle(&mut self, event: &Event) -> Result<Option<Ev>, Error> {
        self.dispatch(event).map_err(|error| {
            // An exit is let go of before anything about it can fail.
            if self.ended.is_some() {
                return error;
            }
            match self.target.resume(event, true) {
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
        if self.ended.is_some() {
            return Ok(());
        }
        let mut failed = self.target.kill().err();
        if let Some(held) = self.held.take() {
            failed = failed.or(self.target.resume(&held.event, true).err());
        }
        let limit = Duration::from_secs(10);
        let until = Instant::now() + limit;
        let mut exited = false;
        while !exited && Instant::now() < until {
            match self.target.wait(Duration::from_millis(100)) {
                Ok(Some(event)) => {
                    failed = failed.or(self.target.resume(&event, true).err());
                    exited = matches!(event.kind, EventKind::Exited(_));
                }
                Ok(None) => {}
                // A wait that fails would fail again.
                Err(error) => {
                    failed = failed.or(Some(error));
                    break;
                }
            }
        }
        if !exited {
            return Err(failed.map_or(Error::Timeout(limit), Error::Io));
        }
        failed.map_or(Ok(()), |error| Err(Error::Io(error)))
    }

    fn dispatch(&mut self, event: &Event) -> Result<Option<Ev>, Error> {
        let reported = matches!(
            event.kind,
            EventKind::Trap { .. } | EventKind::Stepped | EventKind::Interrupted | EventKind::Fault
        );
        // Whatever the thread stepping over a trap reports, the step is over.
        if reported
            && self
                .passing
                .as_ref()
                .is_some_and(|passing| passing.thread == event.thread)
        {
            self.release()?;
        }
        let mut handled = true;
        match &event.kind {
            EventKind::Started => {
                self.main = event.thread;
                self.threads.insert(event.thread);
            }
            EventKind::ThreadStarted => self.started_thread(event.thread)?,
            EventKind::ThreadExited => self.ended_thread(event.thread)?,
            EventKind::Loaded { base, path } => self.loaded(*base, path.clone())?,
            EventKind::Unloaded { base } => self.unloaded(*base)?,
            EventKind::Exited(code) => {
                self.ended = Some(*code);
                self.passing = None;
                self.target.resume(event, true)?;
                if let Some(library) = self.library.as_ref().filter(|_| !self.seen) {
                    return Err(Error::NotLoaded(library.clone()));
                }
                return Ok(Some(Ev::Exited(*code)));
            }
            // One nobody waits for any more goes by.
            EventKind::Stepped => {
                if self.stepping == Some(event.thread) {
                    self.stepping = None;
                    self.hold(event, event.thread, false);
                    return Ok(Some(Ev::Step));
                }
                if let Some((thread, reported)) = &mut self.aside
                    && *thread == event.thread
                {
                    *reported = true;
                }
            }
            EventKind::Trap { address } => {
                if let Some(found) = self.breakpoint(event, *address)? {
                    return Ok(Some(found));
                }
            }
            EventKind::Interrupted => {
                if self.breaking {
                    self.breaking = false;
                    // It ran nothing to get here: a trap where it stands is
                    // still to be hit.
                    self.hold(event, self.main, true);
                    return Ok(Some(Ev::Interrupted));
                }
            }
            EventKind::Fault => handled = false,
        }
        self.target.resume(event, handled)?;
        Ok(None)
    }

    /// A thread ran a trap. `None` lets the event go.
    fn breakpoint(&mut self, event: &Event, address: u64) -> Result<Option<Ev>, Error> {
        self.closing(address)?;
        let ours = self.traps.contains_key(&address) || self.lifted.contains(&address);
        // It ran the trap before it was suspended for the step of another: it
        // runs it again, and is heard of, once that step is done.
        if self.passing.is_some() && ours {
            self.target.jump(event.thread, address)?;
        } else if self.armed(address) {
            self.target.jump(event.thread, address)?;
            self.hold(event, event.thread, false);
            return Ok(Some(Ev::Hit(address)));
        } else if ours {
            // Run the instruction the trap stood on.
            self.target.jump(event.thread, address)?;
        }
        Ok(None)
    }

    fn started_thread(&mut self, thread: u32) -> Result<(), Error> {
        self.threads.insert(thread);
        if let Some(passing) = &mut self.passing
            && self.target.suspend(thread)?
        {
            passing.held.push(thread);
        }
        Ok(())
    }

    fn ended_thread(&mut self, thread: u32) -> Result<(), Error> {
        self.threads.remove(&thread);
        self.interrupted.retain(|held| held.0 != thread);
        let Some(passing) = &mut self.passing else {
            return Ok(());
        };
        passing.held.retain(|held| *held != thread);
        if passing.thread == thread {
            self.release()?;
        }
        Ok(())
    }

    /// The library at `base`, when it is the one debugged, is gone, with the
    /// bytes that were patched and everything found in it.
    fn unloaded(&mut self, base: u64) -> Result<(), Error> {
        let Some(module) = self.module.take_if(|module| module.base == base) else {
            return Ok(());
        };
        self.traps.clear();
        self.lifted.clear();
        self.interrupted.clear();
        self.watch.unloaded();
        if let Some(tap) = &mut self.tap {
            tap.unloaded();
        }
        if let Some(values) = &mut self.values {
            values.unloaded();
        }
        self.release()?;
        if module.symbols {
            self.target.unload_symbols(base)?;
        }
        Ok(())
    }

    fn hold(&mut self, event: &Event, focus: u32, paused: bool) {
        self.held = Some(Held {
            event: event.clone(),
            focus,
            paused,
        });
    }

    /// A library was mapped at `base` from the file at `path`.
    fn loaded(&mut self, base: u64, path: PathBuf) -> Result<(), Error> {
        let Some(expected) = &self.library else {
            return Ok(());
        };
        if !sys::same_path(&path, expected) {
            return Ok(());
        }
        self.seen = true;
        match self.target.load_symbols(base, &path) {
            Ok(()) => {
                self.module = Some(Module {
                    base,
                    path,
                    symbols: true,
                });
                // Before any code of the library runs, so nothing is missed.
                self.attach_values();
                self.resolve(0..self.points.len())?;
                self.watch_for_close()
            }
            // A build that keeps no lines runs as long as nobody asks for one.
            Err(_) if self.points.is_empty() => {
                self.module = Some(Module {
                    base,
                    path,
                    symbols: false,
                });
                Ok(())
            }
            Err(error) => {
                let library = path.display().to_string();
                let why = [&error.to_string(), ": ", &library].concat();
                Err(Error::NoSymbols(why))
            }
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
    use crate::sys::{self, Event, EventKind};
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;
    use std::sync::mpsc;
    use std::time::Duration;

    /// This program under another name, alone in a folder of its own. A link and
    /// not a copy: a file open for writing cannot be run, and a process another
    /// test starts meanwhile would hold it open.
    fn linked(name: &str) -> std::io::Result<PathBuf> {
        let own = std::process::id().to_string();
        let built = std::env::current_exe()?;
        let folder = built.with_file_name(["debugger-", name, "-", &own].concat());
        std::fs::create_dir_all(&folder)?;
        let program = folder.join(name);
        std::fs::hard_link(built, &program)?;
        Ok(program)
    }

    /// A process of `program` that nothing is asked of.
    fn untouched(program: PathBuf) -> Launch {
        Launch {
            program,
            arguments: vec!["--list".into()],
            log: PathBuf::from("/dev/null"),
            library: None,
            pause: Arc::new(AtomicBool::new(false)),
        }
    }

    /// The processes of `program` that this one started and that are still
    /// there, ended and not reaped included.
    fn left(program: &str) -> std::io::Result<usize> {
        let own = std::process::id();
        let found = sys::processes()?.into_iter();
        Ok(found
            .filter(|held| held.parent == own && held.program == program)
            .count())
    }

    fn removed(program: &PathBuf) -> std::io::Result<()> {
        std::fs::remove_file(program)?;
        program.parent().map_or(Ok(()), std::fs::remove_dir)
    }

    #[test]
    fn ending_a_process_leaves_no_process_and_no_open_file()
    -> Result<(), Box<dyn std::error::Error>> {
        let program = linked("drained")?;
        let session = Session::launch(&untouched(program.clone()))?;
        // Time for its first event to be waiting to be heard of.
        std::thread::sleep(Duration::from_secs(1));
        drop(session);
        assert_eq!(left("drained")?, 0, "the process was left behind");
        let mut open = 0;
        for entry in std::fs::read_dir("/proc/self/fd")? {
            // The descriptor that lists them is gone by the time it is read.
            open +=
                usize::from(std::fs::read_link(entry?.path()).is_ok_and(|held| held == program));
        }
        assert_eq!(open, 0, "the program is still open");
        Ok(removed(&program)?)
    }

    #[test]
    fn a_process_that_cannot_be_prepared_is_ended() -> Result<(), Box<dyn std::error::Error>> {
        let program = linked("refused")?;
        let refused = Session::launch_with(&untouched(program.clone()), |_| {
            Err(std::io::Error::other("refused"))
        });
        assert!(refused.is_err_and(|error| error.to_string() == "refused"));
        assert_eq!(left("refused")?, 0, "the process was left behind");
        Ok(removed(&program)?)
    }

    #[test]
    fn what_ending_a_process_could_not_do_is_reported() -> Result<(), Box<dyn std::error::Error>> {
        let launch = untouched(std::env::current_exe()?);
        // An event of no thread cannot be let go.
        let unknown = Held {
            event: Event {
                thread: 0x7fff_fff0,
                kind: EventKind::Stepped,
            },
            focus: 0,
            paused: false,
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
