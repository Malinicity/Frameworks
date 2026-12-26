//! What the process reports, holding all of it at each report, and letting it
//! go on.

use super::ptrace::{self, Waited};
use super::threads::{State, Thread};
use super::{Event, EventKind, Target};
use std::io;
use std::time::{Duration, Instant};

/// How long the threads are given to stop.
const HALT: Duration = Duration::from_secs(5);
/// How long halting may stall before ending threads are let go: one that runs
/// another program waits for the others to be gone.
const STALL: Duration = Duration::from_millis(100);
/// How long a wait only yields before it sleeps, and its longest sleep.
const SPIN: Duration = Duration::from_micros(200);
const NAP: Duration = Duration::from_millis(1);

/// The pauses between looks while nothing is reported.
#[derive(Default)]
struct Idle {
    since: Option<Instant>,
    nap: Duration,
}

impl Idle {
    /// Pause, longer the longer nothing happened, and say for how long that
    /// has been.
    fn pause(&mut self) -> Duration {
        let idle = self.since.get_or_insert_with(Instant::now).elapsed();
        if idle < SPIN {
            std::thread::yield_now();
        } else {
            self.nap = (self.nap * 2).clamp(Duration::from_micros(20), NAP);
            std::thread::sleep(self.nap);
        }
        idle
    }
}

impl Target {
    /// The next event, waiting at most `limit` for one.
    pub fn wait(&mut self, limit: Duration) -> io::Result<Option<Event>> {
        let deadline = Instant::now() + limit;
        let mut idle = Idle::default();
        loop {
            if let Some(event) = self.next_event()? {
                return Ok(Some(event));
            }
            if self.poll()? {
                idle = Idle::default();
                continue;
            }
            if Instant::now() >= deadline {
                return Ok(None);
            }
            if idle.pause() >= STALL {
                self.find_strays()?;
            }
        }
    }

    /// Answer `event` and let the process go on. A fault that is not `handled`
    /// is delivered to the process.
    pub fn resume(&mut self, event: &Event, handled: bool) -> io::Result<()> {
        if self.handed != Some(event.thread) {
            let why = "resume: no event of that thread is held";
            return Err(io::Error::new(io::ErrorKind::InvalidInput, why));
        }
        match event.kind {
            EventKind::Exited(_) => {
                self.handed = None;
                return Ok(());
            }
            EventKind::Fault if handled => {
                if let Some(thread) = self.threads.get_mut(&event.thread) {
                    thread.signal = 0;
                }
            }
            EventKind::ThreadExited => self.answered(event.thread),
            _ => {}
        }
        // What is queued is handed out before any thread runs; so is a stop
        // that was asked for, with every thread still where it is.
        let asked = self.interrupting && !self.step_owed();
        if self.killing || (self.queue.is_empty() && !asked) {
            self.running = true;
            self.let_go()?;
        }
        self.handed = None;
        Ok(())
    }

    /// Whether the process that is held was killed from outside, so nothing is
    /// left but to hear of its end. It is then ordered to end here too.
    pub fn lost(&mut self) -> io::Result<bool> {
        if self.exited || self.killing {
            return Ok(true);
        }
        let woken = self.threads.iter().any(|(id, thread)| {
            let held = thread.state == State::Stopped && !thread.ending && !thread.reaped;
            held && ptrace::is_gone(*id)
        });
        if woken {
            self.kill()?;
        }
        Ok(woken)
    }

    /// Ask the running process to stop: it reports
    /// [`super::EventKind::Interrupted`].
    pub fn interrupt(&mut self) -> io::Result<()> {
        self.interrupting = !self.exited && !self.killing;
        Ok(())
    }

    /// Note something to hand out. A process that is being ended has only its
    /// exit left to tell.
    pub(super) fn report(&mut self, thread: u32, kind: EventKind) {
        if !self.killing || matches!(kind, EventKind::Exited(_)) {
            self.queue.push_back(Event { thread, kind });
        }
    }

    fn hand(&mut self) -> Option<Event> {
        let event = self.queue.pop_front()?;
        self.handed = Some(event.thread);
        Some(event)
    }

    /// The event that can be handed out now, with the process held for it.
    fn next_event(&mut self) -> io::Result<Option<Event>> {
        if self.killing {
            self.let_go()?;
            return Ok(self.hand());
        }
        if self.threads.values().any(|thread| thread.at_loader) {
            self.halt()?;
            self.pass_loader()?;
            // Nothing to tell of: what was running goes on.
            self.running = self.queue.is_empty();
        }
        if self.queue.is_empty() && self.interrupting && !self.exited && !self.step_owed() {
            self.halt()?;
            self.pass_loader()?;
            if self.queue.is_empty() {
                self.interrupting = false;
                self.report(self.foremost(), EventKind::Interrupted);
            }
        }
        if !self.queue.is_empty() {
            self.halt()?;
            self.pass_loader()?;
            return Ok(self.hand());
        }
        if self.running {
            self.let_go()?;
        }
        Ok(None)
    }

    /// The first thread of the process, or one that is left of it.
    fn foremost(&self) -> u32 {
        let alive = |thread: &Thread| !thread.ending && !thread.reaped;
        if self.threads.get(&self.process).is_some_and(alive) {
            return self.process;
        }
        let mut threads = self.threads.iter();
        match threads.find(|(_, thread)| alive(thread)) {
            Some((id, _)) => *id,
            None => self.process,
        }
    }

    /// Stop every thread, keeping what they report meanwhile.
    fn halt(&mut self) -> io::Result<()> {
        self.running = false;
        let deadline = Instant::now() + HALT;
        let mut idle = Idle::default();
        loop {
            let mut waiting = false;
            let process = self.process;
            for (id, thread) in &mut self.threads {
                if thread.ending || thread.reaped || thread.state == State::Stopped {
                    continue;
                }
                waiting = true;
                if thread.state == State::Running && !thread.stop_owed {
                    thread.stop_owed = ptrace::stop(process, *id)?;
                }
            }
            if !waiting || self.exited {
                return Ok(());
            }
            if self.poll()? {
                idle = Idle::default();
                continue;
            }
            if Instant::now() >= deadline {
                let why = "stop the process: a thread did not stop";
                return Err(io::Error::new(io::ErrorKind::TimedOut, why));
            }
            if idle.pause() >= STALL {
                self.find_strays()?;
                for (id, thread) in &mut self.threads {
                    if thread.ending && !thread.reaped && thread.state == State::Stopped {
                        ptrace::go(*id, false, 0)?;
                        thread.state = State::Running;
                    }
                }
            }
        }
    }

    /// Set going every stopped thread that is to run.
    fn let_go(&mut self) -> io::Result<()> {
        let killing = self.killing;
        for (id, thread) in &mut self.threads {
            if thread.reaped || thread.state != State::Stopped || thread.at_loader {
                continue;
            }
            if thread.holds > 0 && !thread.ending && !killing {
                continue;
            }
            let one = thread.step && !thread.ending && !killing;
            // One that cannot be asked is on its way out, and reports that.
            ptrace::go(*id, one, std::mem::take(&mut thread.signal))?;
            thread.state = State::Running;
        }
        Ok(())
    }

    /// Take what each thread has to report; whether any had something.
    fn poll(&mut self) -> io::Result<bool> {
        let threads = self.threads.iter();
        let waited: Vec<u32> = threads
            .filter(|(_, thread)| !thread.reaped)
            .map(|(id, _)| *id)
            .collect();
        let mut any = false;
        for id in waited {
            // The exit of the process clears what is left.
            if !self.threads.contains_key(&id) {
                continue;
            }
            match ptrace::wait(id)? {
                Waited::Nothing => continue,
                Waited::Status(status) => self.take(id, status)?,
                // Another thread ran a program and took its place.
                Waited::Gone if id != self.process => self.reaped(id),
                Waited::Gone => {
                    let why = "wait for a thread: the process was reaped elsewhere";
                    return Err(io::Error::other(why));
                }
            }
            any = true;
        }
        Ok(any)
    }

    /// A process that ends while it starts a thread may never say so, and is
    /// not over until that thread is reaped: find such threads.
    fn find_strays(&mut self) -> io::Result<()> {
        let first = self.threads.get(&self.process);
        if !self.killing && !first.is_some_and(|thread| thread.ending) {
            return Ok(());
        }
        let folder = ["/proc/", &self.process.to_string(), "/task"].concat();
        let entries = match std::fs::read_dir(folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(ptrace::named("list the threads", &error)),
        };
        for entry in entries {
            let name = entry?.file_name();
            if let Some(id) = name.to_str().and_then(|name| name.parse().ok()) {
                self.threads.entry(id).or_insert_with(Thread::starting);
            }
        }
        Ok(())
    }
}
