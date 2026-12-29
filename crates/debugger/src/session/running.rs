//! Letting the process execute, and getting a thread off a trap it stands on.
//!
//! To run the instruction a trap covers, the trap is lifted for one step of
//! one thread. Every other thread is kept suspended for that step: none can
//! run over the address while no trap is there, and only one such step is
//! ever under way.

use super::stepping::Selection;
use super::{Ev, Held, Session, TRAP};
use crate::Error;
use crate::sys::{self, Registers};
use std::sync::atomic::Ordering;
use std::time::Instant;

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
            // While the event is still held, so that no thread is running yet.
            if self.module.is_some() {
                self.watch.resuming(self.process)?;
            }
            self.walked.clear();
            let held = self.held.ok_or(Error::NotStopped)?;
            let regs = sys::registers(held.focus)?;
            let over = !held.paused && self.armed(regs.rip);
            if let Err(error) = self.depart(held, regs, over, single) {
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
                // Its own step can be reported while the other gets off.
                if single && self.held.is_some_and(|now| now.focus != held.focus) {
                    self.aside.get_or_insert((held.focus, false));
                }
                continue;
            }
            if single || !over || !matches!(event, Ev::Step) {
                return Ok(event);
            }
            // The step was only to get off the trap. What it arrived at is
            // reached as anything else is: a trap there is hit. An
            // instruction that repeats arrives at itself, which is no hit.
            let at = self.registers()?.rip;
            if at != regs.rip {
                self.closing(at)?;
                if self.armed(at) {
                    return Ok(Ev::Hit(at));
                }
            }
        }
    }

    /// The instruction `thread` was getting off a trap to run, at `address`,
    /// raised instead: when a handler of the process comes back to run it,
    /// that is the same arrival.
    pub(super) fn raised(&mut self, thread: u32, address: u64) -> Result<(), Error> {
        let passing = self.passing.as_ref();
        if passing.is_some_and(|passing| passing.address == address) {
            let rsp = sys::registers(thread)?.rsp;
            self.interrupted.push((thread, address, rsp));
        }
        Ok(())
    }

    /// Whether the thread that hit the trap at `address` is one an exception
    /// took away from it, back from the handler. The stack tells its return
    /// from a new arrival of a deeper call, and the trap flag from a later call
    /// at the same depth: it was set to get off the trap, a handler that makes
    /// the instruction again restores it with the rest, and one that went
    /// elsewhere has spent it on another instruction or unwound without it.
    fn returned_to(&mut self, address: u64) -> Result<bool, Error> {
        if self.interrupted.is_empty() {
            return Ok(false);
        }
        let thread = self.held.ok_or(Error::NotStopped)?.focus;
        let regs = self.registers()?;
        let now = (thread, address, regs.rsp);
        let awaited = self.interrupted.len();
        // Return or new arrival, nothing is awaited at this place any more.
        self.interrupted.retain(|held| *held != now);
        Ok(self.interrupted.len() < awaited && regs.eflags & TRAP != 0)
    }

    /// Set the held thread going: `over` the trap it stands on, for one
    /// instruction when that or `single`, and its event let go.
    fn depart(
        &mut self,
        held: Held,
        regs: Registers,
        over: bool,
        single: bool,
    ) -> Result<(), Error> {
        if over {
            self.pass(held.focus, regs.rip)?;
        }
        let flags = if single || over {
            regs.eflags | TRAP
        } else {
            regs.eflags & !TRAP
        };
        if flags != regs.eflags {
            sys::jump(held.focus, regs.rip, flags)?;
        }
        self.stepping = (single || over).then_some(held.focus);
        Ok(sys::resume(self.pid, held.event, true)?)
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
        let own = self.held.ok_or(Error::NotStopped)?;
        let outcome = self.step_of(own, deadline, selection);
        self.aside = None;
        outcome
    }

    fn step_of(
        &mut self,
        own: Held,
        deadline: Instant,
        selection: &mut Selection<'_>,
    ) -> Result<Ev, Error> {
        let mut event = self.go(true, deadline)?;
        loop {
            let held = self.held;
            let beside = held.is_some_and(|held| held.focus != own.focus);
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
    pub(super) fn pass(&mut self, thread: u32, address: u64) -> Result<(), Error> {
        let passing = self.passing.insert(Passing {
            thread,
            address,
            held: Vec::new(),
        });
        for other in self.threads.iter().filter(|other| **other != thread) {
            if sys::suspend(*other)? {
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
            outcome = outcome.and(sys::unsuspend(thread).map_err(Error::from));
        }
        outcome
    }

    fn wait_event(&mut self, deadline: Instant) -> Result<Ev, Error> {
        loop {
            self.look(false);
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
                self.look(true);
                return Ok(found);
            }
        }
    }
}
