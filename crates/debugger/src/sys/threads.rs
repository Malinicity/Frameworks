//! The threads of the process: their registers, single steps and holds.

use super::{Registers, Target, ptrace};
use std::io;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum State {
    /// New, and its first stop not reported yet.
    Starting,
    Running,
    Stopped,
}

/// What the tracer keeps of one thread.
pub(super) struct Thread {
    pub(super) state: State,
    /// A `SIGSTOP` was sent to it that it has not reported yet.
    pub(super) stop_owed: bool,
    /// The signal to deliver when it goes on, 0 for none.
    pub(super) signal: i32,
    /// It is to run one instruction and report it.
    pub(super) step: bool,
    /// How many times it was asked to be kept from running.
    pub(super) holds: u32,
    /// It stands at the loader's trap, which it has still to be got past.
    pub(super) at_loader: bool,
    /// It reported that it is ending, or is gone.
    pub(super) ending: bool,
    pub(super) reaped: bool,
    /// Its exit event was answered.
    pub(super) answered: bool,
}

impl Thread {
    fn in_state(state: State) -> Self {
        Self {
            state,
            stop_owed: false,
            signal: 0,
            step: false,
            holds: 0,
            at_loader: false,
            ending: false,
            reaped: false,
            answered: false,
        }
    }

    pub(super) fn starting() -> Self {
        Self::in_state(State::Starting)
    }

    pub(super) fn stopped() -> Self {
        Self::in_state(State::Stopped)
    }
}

fn unknown<T>(why: &'static str) -> io::Result<T> {
    Err(io::Error::new(io::ErrorKind::NotFound, why))
}

impl Target {
    /// Whether a thread that is let run has still to run its one instruction.
    pub(super) fn step_owed(&self) -> bool {
        self.threads
            .values()
            .any(|thread| thread.step && thread.holds == 0 && !thread.ending)
    }

    /// The exit of `thread` was answered.
    pub(super) fn answered(&mut self, thread: u32) {
        let Some(held) = self.threads.get_mut(&thread) else {
            return;
        };
        held.answered = true;
        if held.reaped {
            self.threads.remove(&thread);
        }
    }

    /// Have `thread` run one instruction and report it, the next time the
    /// process goes on. The request stands until the instruction has run.
    pub fn step(&mut self, thread: u32) -> io::Result<()> {
        let Some(held) = self.threads.get_mut(&thread) else {
            return unknown("step a thread: there is no such thread");
        };
        held.step = !held.ending;
        Ok(())
    }

    /// Keep `thread` from running when the process goes on. False when it is
    /// ending.
    pub fn suspend(&mut self, thread: u32) -> io::Result<bool> {
        let Some(held) = self.threads.get_mut(&thread) else {
            return unknown("hold a thread: there is no such thread");
        };
        if held.ending {
            return Ok(false);
        }
        held.holds += 1;
        Ok(true)
    }

    /// Undo one `suspend`.
    pub fn unsuspend(&mut self, thread: u32) -> io::Result<()> {
        let Some(held) = self.threads.get_mut(&thread) else {
            return unknown("let a thread go: there is no such thread");
        };
        if held.holds == 0 && !held.ending {
            return unknown("let a thread go: it is not held");
        }
        held.holds = held.holds.saturating_sub(1);
        Ok(())
    }

    pub fn registers(&self, thread: u32) -> io::Result<Registers> {
        if !self.threads.contains_key(&thread) {
            return unknown("read the registers of a thread: there is no such thread");
        }
        let held = ptrace::registers(thread)?;
        Ok(Registers {
            rip: held.rip,
            rsp: held.rsp,
            rbp: held.rbp,
        })
    }

    /// Set the instruction pointer of `thread`.
    pub fn jump(&mut self, thread: u32, rip: u64) -> io::Result<()> {
        if !self.threads.contains_key(&thread) {
            return unknown("write the registers of a thread: there is no such thread");
        }
        let mut held = ptrace::registers(thread)?;
        held.rip = rip;
        ptrace::set_registers(thread, &held)
    }
}
