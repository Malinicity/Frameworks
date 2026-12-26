//! Letting the process execute, and getting a thread off a trap it stands on.
//!
//! To run the instruction a trap covers, the trap is lifted for one step of
//! one thread. Every other thread is kept suspended for that step: none can
//! run over the address while no trap is there, and only one such step is
//! ever under way.

use super::stepping::Selection;
use super::{Ev, Held, Session};
use crate::Error;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

/// How long one wait for an event lasts before the tables are looked at.
const WAIT: Duration = Duration::from_millis(50);

/// The step of one thread over a lifted trap.
pub(super) struct Passing {
    pub(super) thread: u32,
    address: u64,
    /// The threads suspended for as long as it lasts.
    pub(super) held: Vec<u32>,
}

impl Session {
    /// Let the process execute: one instruction when `single`, otherwise
    /// until the next event that stops it.
    pub(super) fn go(&mut self, single: bool, deadline: Instant) -> Result<Ev, Error> {
        if self.ended.is_some() {
            return Err(Error::Ended);
        }
        loop {
            self.take_points()?;
            self.use_depth = None;
            if !self.started {
                self.started = true;
                return self.wait_event(deadline);
            }
            // Killed from outside while held: only its exit is left to hear.
            if self.held.is_some() && self.target.lost()? {
                self.abandon()?;
                return self.wait_event(deadline);
            }
            // While the event is still held, so that no thread is running yet.
            if self.module.is_some() {
                self.watch.resuming(&self.target)?;
            }
            self.walked.clear();
            let held = self.held.clone().ok_or(Error::NotStopped)?;
            let regs = self.target.registers(held.focus)?;
            let over = !held.paused && self.armed(regs.rip);
            if let Err(error) = self.depart(&held, regs.rip, over, single) {
                // The trap goes back and the threads go on: the next try would
                // otherwise suspend them once more and let them go only once.
                return Err(match self.release() {
                    Err(Error::Io(left)) => Error::Frozen(Box::new(error), left),
                    _ => error,
                });
            }
            self.held = None;
            let event = self.wait_event(deadline)?;
            if let Ev::Hit(at) = event
                && self.returned_to(at)?
            {
                continue;
            }
            if single || !over || !matches!(event, Ev::Step) {
                return Ok(event);
            }
            // The step was only to get off the trap. What it arrived at is
            // reached as anything else is: a trap there is hit. An
            // instruction that repeats arrives at itself, which is no hit.
            let now = self.registers()?;
            let at = now.rip;
            if self.entered_handler(&regs, &now)? {
                self.interrupted.push((held.focus, regs.rip, regs.rsp));
            } else if at != regs.rip {
                self.closing(at)?;
                if self.armed(at) {
                    return Ok(Ev::Hit(at));
                }
            }
        }
    }

    /// Let go of what is held of a process that is ending.
    fn abandon(&mut self) -> Result<(), Error> {
        let Some(held) = self.held.take() else {
            return Ok(());
        };
        (self.passing, self.stepping) = (None, None);
        Ok(self.target.resume(&held.event, true)?)
    }

    /// Whether the thread that hit the trap at `address` is the one a signal
    /// took away from it, back from the handler.
    fn returned_to(&mut self, address: u64) -> Result<bool, Error> {
        if self.interrupted.is_empty() {
            return Ok(false);
        }
        let thread = self.focus()?;
        let now = (thread, address, self.registers()?.rsp);
        let found = self.interrupted.iter().position(|held| *held == now);
        Ok(found.map(|at| self.interrupted.remove(at)).is_some())
    }

    /// Set the held thread going: `over` the trap it stands on at `rip`, for
    /// one instruction when that or `single`, and its event let go.
    fn depart(&mut self, held: &Held, rip: u64, over: bool, single: bool) -> Result<(), Error> {
        if over {
            self.pass(held.focus, rip)?;
        }
        if single || over {
            self.target.step(held.focus)?;
        }
        self.stepping = (single || over).then_some(held.focus);
        Ok(self.target.resume(&held.event, true)?)
    }

    /// One instruction of the thread that is held. A breakpoint reached
    /// meanwhile and passed over is counted and the step goes on: another
    /// thread that reached it is got off its trap while this one waits, and
    /// this one is held again. A stop of another thread ends the step there.
    pub(super) fn step_one(
        &mut self,
        deadline: Instant,
        selection: &mut Selection<'_>,
    ) -> Result<Ev, Error> {
        let own = self.held.clone().ok_or(Error::NotStopped)?;
        let outcome = self.step_of(&own, deadline, selection);
        self.aside = None;
        outcome
    }

    fn step_of(
        &mut self,
        own: &Held,
        deadline: Instant,
        selection: &mut Selection<'_>,
    ) -> Result<Ev, Error> {
        let mut event = self.go(true, deadline)?;
        loop {
            let beside = self
                .held
                .as_ref()
                .is_some_and(|held| held.focus != own.focus);
            if let Ev::Hit(at) = event
                && self.asked_at(at).is_some()
                && self.skip_hit(at, selection.only, selection.passed)
            {
                // Its own step can be reported while the other gets off.
                if beside {
                    self.aside.get_or_insert((own.focus, false));
                }
            } else if let (Ev::Step, true, Some(held)) = (&event, beside, &mut self.held) {
                // The other is off its trap.
                held.focus = own.focus;
                let reported = self.aside.is_some_and(|(_, reported)| reported);
                held.paused = own.paused && !reported;
                if reported {
                    return Ok(event);
                }
            } else {
                return Ok(event);
            }
            event = self.go(true, deadline)?;
        }
    }

    /// Lift the trap at `address` for `thread` alone.
    fn pass(&mut self, thread: u32, address: u64) -> Result<(), Error> {
        let passing = self.passing.insert(Passing {
            thread,
            address,
            held: Vec::new(),
        });
        for other in self.threads.iter().filter(|other| **other != thread) {
            if self.target.suspend(*other)? {
                passing.held.push(*other);
            }
        }
        self.set_armed(address, false)
    }

    /// The step over a trap is done with, however it ended: the trap goes
    /// back, unless it was given up meanwhile, and the other threads go on.
    pub(super) fn release(&mut self) -> Result<(), Error> {
        let Some(passing) = self.passing.take() else {
            return Ok(());
        };
        let mut outcome = self.set_armed(passing.address, true);
        for thread in passing.held {
            outcome = outcome.and(self.target.unsuspend(thread).map_err(Error::from));
        }
        outcome
    }

    fn wait_event(&mut self, deadline: Instant) -> Result<Ev, Error> {
        loop {
            self.look(false);
            self.take_points()?;
            let asked = self.pause.swap(false, Ordering::AcqRel);
            if !self.breaking && (asked || Instant::now() >= deadline) {
                self.target.interrupt()?;
                self.breaking = true;
            }
            let Some(event) = self.target.wait(WAIT)? else {
                continue;
            };
            if let Some(found) = self.handle(&event)? {
                // What led to the stop is handed on with it.
                self.look(true);
                return Ok(found);
            }
        }
    }
}
