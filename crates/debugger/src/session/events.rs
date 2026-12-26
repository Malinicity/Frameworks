//! Reacting to what the debugged process reports: library loads, exits,
//! breakpoints and steps, and ending the process cleanly.

use super::{Ev, Held, Module, Session};
use crate::Error;
use crate::sys::{self, Event};
use std::path::PathBuf;
use std::time::{Duration, Instant};

const EXCEPTION: u32 = 1;
const CREATE_THREAD: u32 = 2;
const CREATE_PROCESS: u32 = 3;
const EXIT_THREAD: u32 = 4;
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
            // An event that is only drained hands over its file all the same.
            // Its process and thread handles are the system's to close.
            if let CREATE_PROCESS | LOAD_DLL = event.code {
                let [file, ..] = event.words;
                sys::close(file as usize);
            }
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
                self.threads.insert(event.thread);
                self.with_file(word(0), |session, file| session.image(file, word(3)))?;
            }
            CREATE_THREAD => self.started_thread(event.thread)?,
            EXIT_THREAD => self.ended_thread(event.thread)?,
            LOAD_DLL => {
                self.with_file(word(0), |session, file| session.loaded(file, word(1)))?;
            }
            UNLOAD_DLL => self.unloaded(word(0))?,
            EXIT_PROCESS => {
                let code = word(0) as u32;
                self.ended = Some(code);
                self.passing = None;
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
                // Whatever the thread stepping over a trap reports, the step
                // is over.
                if self
                    .passing
                    .as_ref()
                    .is_some_and(|passing| passing.thread == event.thread)
                {
                    self.release()?;
                }
                match code {
                    // One nobody waits for any more goes by.
                    SINGLE_STEP => {
                        if self.stepping == Some(event.thread) {
                            self.stepping = None;
                            self.hold(event, event.thread);
                            return Ok(Some(Ev::Step));
                        }
                        if let Some((thread, reported)) = &mut self.aside
                            && *thread == event.thread
                        {
                            *reported = true;
                        }
                    }
                    BREAKPOINT => {
                        if let Some(found) = self.breakpoint(event, address)? {
                            return Ok(Some(found));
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

    /// A thread ran a trap. `None` lets the event go.
    fn breakpoint(&mut self, event: &Event, address: u64) -> Result<Option<Ev>, Error> {
        self.closing(address)?;
        let ours = self.traps.contains_key(&address) || self.lifted.contains(&address);
        // It ran the trap before it was suspended for the step of another: it
        // runs it again, and is heard of, once that step is done.
        if self.passing.is_some() && (ours || self.breaking) {
            self.rewind(event.thread, address)?;
        } else if self.armed(address) {
            self.rewind(event.thread, address)?;
            self.hold(event, event.thread);
            return Ok(Some(Ev::Hit(address)));
        } else if ours {
            // Run the instruction the trap stood on.
            self.rewind(event.thread, address)?;
        } else if self.breaking {
            self.breaking = false;
            self.hold(event, self.main);
            return Ok(Some(Ev::Interrupted));
        }
        Ok(None)
    }

    /// Put `thread` back before the instruction at `address`.
    fn rewind(&self, thread: u32, address: u64) -> Result<(), Error> {
        let eflags = sys::registers(thread)?.eflags;
        Ok(sys::jump(thread, address, eflags)?)
    }

    fn started_thread(&mut self, thread: u32) -> Result<(), Error> {
        self.threads.insert(thread);
        if let Some(passing) = &mut self.passing
            && sys::suspend(thread)?
        {
            passing.held.push(thread);
        }
        Ok(())
    }

    fn ended_thread(&mut self, thread: u32) -> Result<(), Error> {
        self.threads.remove(&thread);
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
        if self.images.remove(&base) {
            sys::symbols_unload(self.process, base)?;
        }
        let Some(module) = self.module.take_if(|module| module.base == base) else {
            return Ok(());
        };
        self.traps.clear();
        self.lifted.clear();
        self.watch.unloaded();
        if let Some(tap) = &mut self.tap {
            tap.unloaded();
        }
        if let Some(values) = &mut self.values {
            values.unloaded();
        }
        self.release()?;
        if module.symbols {
            sys::symbols_unload(self.process, base)?;
        }
        Ok(())
    }

    fn hold(&mut self, event: &Event, focus: u32) {
        self.held = Some(Held {
            event: event.thread,
            focus,
            paused: focus != event.thread,
        });
    }

    /// Do what an event that handed over a file asks. The handle of the file
    /// is closed whatever came of it.
    fn with_file(
        &mut self,
        file: u64,
        act: impl FnOnce(&mut Self, usize) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let file = file as usize;
        let outcome = act(self, file);
        sys::close(file);
        outcome
    }

    /// An image whose lines nobody asks for.
    fn image(&mut self, file: usize, base: u64) -> Result<(), Error> {
        // Without its file nothing can be known of it.
        if file != 0 {
            sys::image_load(self.process, file, base)?;
            self.images.insert(base);
        }
        Ok(())
    }

    /// The path of `file`, when it is the library that is debugged. Both names
    /// are resolved, so that two spellings of one file, the extended-length
    /// prefix included, are one and no other file is.
    fn expected(&self, file: usize) -> Option<PathBuf> {
        let expected = self.library.as_ref()?;
        let path = sys::path_of(file)?;
        match (path.canonicalize(), expected.canonicalize()) {
            (Ok(found), Ok(wanted)) if found == wanted => Some(path),
            _ => None,
        }
    }

    /// A library was mapped.
    fn loaded(&mut self, file: usize, base: u64) -> Result<(), Error> {
        let Some(path) = self.expected(file) else {
            return self.image(file, base);
        };
        self.seen = true;
        let loaded = sys::symbols_load(self.process, file, base);
        match loaded {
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
    use crate::{Breakpoint, Error, Launch, ReceiverRole};
    use std::os::windows::fs::OpenOptionsExt;
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    /// A copy of this program, alone in a folder of its own.
    fn copied(name: &str) -> std::io::Result<PathBuf> {
        let own = std::process::id().to_string();
        let folder = std::env::temp_dir().join(["debugger-", name, "-", &own].concat());
        std::fs::create_dir_all(&folder)?;
        let program = folder.join([name, ".exe"].concat());
        std::fs::copy(std::env::current_exe()?, &program)?;
        Ok(program)
    }

    /// A process of `program` that nothing is asked of.
    fn untouched(program: PathBuf) -> Launch {
        Launch {
            program,
            arguments: vec!["--list".into()],
            log: PathBuf::from("NUL"),
            library: None,
            symbols: Vec::new(),
            pause: Arc::new(AtomicBool::new(false)),
        }
    }

    /// An event that is only drained hands over the handle of its file too.
    #[test]
    fn ending_a_process_closes_the_files_its_events_handed_over()
    -> Result<(), Box<dyn std::error::Error>> {
        let program = copied("drained")?;
        let session = Session::launch(&untouched(program.clone()))?;
        // Time for its creation to be waiting to be heard of.
        std::thread::sleep(Duration::from_secs(1));
        drop(session);
        // A file can be opened sharing nothing only when no handle of it is left.
        let alone = || {
            std::fs::OpenOptions::new()
                .read(true)
                .share_mode(0)
                .open(&program)
        };
        let until = Instant::now() + Duration::from_secs(10);
        let mut opened = alone();
        while opened.is_err() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(100));
            opened = alone();
        }
        drop(opened?);
        std::fs::remove_file(&program)?;
        Ok(program.parent().map_or(Ok(()), std::fs::remove_dir)?)
    }

    /// A system library names its exports, and no line of it is known.
    #[test]
    fn a_library_without_a_pdb_has_no_symbols_to_break_on() -> Result<(), Box<dyn std::error::Error>>
    {
        let root = std::env::var_os("SystemRoot").ok_or("no system folder")?;
        let mut launch = untouched(std::env::current_exe()?);
        launch.library = Some(PathBuf::from(root).join(r"System32\ntdll.dll"));
        let mut session = Session::launch(&launch)?;
        session.add_breakpoint(Breakpoint {
            file: String::from("events.rs"),
            line: 1,
            role: ReceiverRole::Unavailable,
            use_depth: None,
        })?;
        let refused = session.run(Duration::from_secs(60));
        assert!(matches!(refused, Err(Error::NoSymbols(_))), "{refused:?}");
        Ok(())
    }

    #[test]
    fn a_process_whose_symbols_cannot_be_started_is_ended() -> Result<(), Box<dyn std::error::Error>>
    {
        let program = copied("refused")?;
        let refused = Session::launch_with(&untouched(program.clone()), |_, _| {
            Err(std::io::Error::other("refused"))
        });
        assert!(refused.is_err());
        let own = std::process::id();
        let left = crate::sys::processes()?
            .into_iter()
            .filter(|held| held.parent == own && held.program == "refused.exe")
            .count();
        assert_eq!(left, 0, "the process was left behind");
        std::fs::remove_file(&program)?;
        Ok(program.parent().map_or(Ok(()), std::fs::remove_dir)?)
    }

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
