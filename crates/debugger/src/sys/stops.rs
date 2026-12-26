//! What each status a thread reports means: what is handed out, what is dealt
//! with here, and what the process is left to answer itself.

use super::ptrace::{self, Cause};
use super::spawn::{memory_of, status_of};
use super::threads::{State, Thread};
use super::{EventKind, Target};
use std::io;
use std::os::unix::fs::FileExt;
use std::path::Path;

/// The code of a signal the processor raised for a trap instruction.
const OF_TRAP_INSTRUCTION: i32 = 0x80;

/// Whether the signal tells of what the thread itself just did wrong.
fn is_fault(signal: i32) -> bool {
    matches!(
        signal,
        libc::SIGSEGV | libc::SIGBUS | libc::SIGFPE | libc::SIGILL
    )
}

impl Target {
    /// Deal with the status `thread` reported.
    pub(super) fn take(&mut self, thread: u32, status: i32) -> io::Result<()> {
        if libc::WIFEXITED(status) {
            self.gone(thread, libc::WEXITSTATUS(status) as u32);
            return Ok(());
        }
        if libc::WIFSIGNALED(status) {
            self.gone(thread, 128 + libc::WTERMSIG(status) as u32);
            return Ok(());
        }
        if !libc::WIFSTOPPED(status) {
            return Ok(());
        }
        let Some(held) = self.threads.get_mut(&thread) else {
            return Ok(());
        };
        let first = held.state == State::Starting;
        held.state = State::Stopped;
        match status >> 16 {
            0 if first && libc::WSTOPSIG(status) == libc::SIGSTOP => Ok(()),
            0 => self.signalled(thread, libc::WSTOPSIG(status)),
            libc::PTRACE_EVENT_CLONE => self.cloned(thread),
            libc::PTRACE_EVENT_FORK => {
                let child = ptrace::event_message(thread)? as u32;
                self.release_child(child, true)
            }
            // The child borrows the memory: it must not be written.
            libc::PTRACE_EVENT_VFORK => {
                let child = ptrace::event_message(thread)? as u32;
                self.release_child(child, false)
            }
            libc::PTRACE_EVENT_EXEC => self.replaced(),
            libc::PTRACE_EVENT_EXIT => {
                self.ending(thread);
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// A thread, or with its first the whole process, was reaped.
    fn gone(&mut self, thread: u32, code: u32) {
        if thread != self.process {
            self.reaped(thread);
            return;
        }
        self.exited = true;
        self.interrupting = false;
        self.threads.clear();
        self.queue.clear();
        self.report(thread, EventKind::Exited(code));
    }

    pub(super) fn reaped(&mut self, thread: u32) {
        self.ending(thread);
        let Some(held) = self.threads.get_mut(&thread) else {
            return;
        };
        held.reaped = true;
        if held.answered {
            self.threads.remove(&thread);
        }
    }

    /// A thread is on its way out: what it had still to tell is moot.
    fn ending(&mut self, thread: u32) {
        let Some(held) = self.threads.get_mut(&thread) else {
            return;
        };
        if std::mem::replace(&mut held.ending, true) {
            return;
        }
        (held.step, held.at_loader, held.signal) = (false, false, 0);
        self.queue.retain(|event| {
            let own = matches!(
                event.kind,
                EventKind::Trap { .. } | EventKind::Stepped | EventKind::Fault
            );
            event.thread != thread || !own
        });
        self.report(thread, EventKind::ThreadExited);
    }

    fn signalled(&mut self, thread: u32, signal: i32) -> io::Result<()> {
        if signal == libc::SIGTRAP {
            return self.trapped(thread);
        }
        let cause = ptrace::cause(thread)?;
        let Some(held) = self.threads.get_mut(&thread) else {
            return Ok(());
        };
        let Some(cause) = cause else {
            return Ok(());
        };
        let own = |cause: &Cause| {
            cause.code == libc::SI_TKILL && cause.sender == std::process::id() as i32
        };
        if signal == libc::SIGSTOP && held.stop_owed && own(&cause) {
            held.stop_owed = false;
            return Ok(());
        }
        // Delivered unchanged when the thread goes on.
        held.signal = signal;
        if is_fault(signal) && cause.code > 0 {
            self.report(thread, EventKind::Fault);
        }
        Ok(())
    }

    /// A trap signal: a trap of ours, the step asked for, or one that is none
    /// of the debugger's and goes no further.
    fn trapped(&mut self, thread: u32) -> io::Result<()> {
        let Some(cause) = ptrace::cause(thread)? else {
            return Ok(());
        };
        let address = if cause.code == OF_TRAP_INSTRUCTION {
            Some(ptrace::registers(thread)?.rip.wrapping_sub(1))
        } else {
            None
        };
        let loader = address.is_some_and(|address| self.modules.is_loader(address));
        let ours = address.filter(|address| self.traps.borrow().contains_key(address));
        let Some(held) = self.threads.get_mut(&thread) else {
            return Ok(());
        };
        if loader {
            held.at_loader = true;
        } else if let Some(address) = ours {
            // The instruction under it has not run: a step stays owed.
            self.report(thread, EventKind::Trap { address });
        } else if held.step && (address.is_some() || cause.code > 0 || cause.sender == 0) {
            held.step = false;
            self.report(thread, EventKind::Stepped);
        }
        Ok(())
    }

    /// `thread` started another thread, or a process that shares much with it.
    fn cloned(&mut self, thread: u32) -> io::Result<()> {
        let child = ptrace::event_message(thread)? as u32;
        let folder = ["/proc/", &self.process.to_string(), "/task/"].concat();
        if !Path::new(&[folder, child.to_string()].concat()).exists() {
            return self.release_child(child, true);
        }
        self.threads.entry(child).or_insert_with(Thread::starting);
        self.report(child, EventKind::ThreadStarted);
        Ok(())
    }

    /// Let go of a new process: it is not debugged, so no trap may stay in its
    /// memory, which `restore` says is its own.
    fn release_child(&mut self, child: u32, restore: bool) -> io::Result<()> {
        let status = status_of(child)?;
        if !libc::WIFSTOPPED(status) {
            return Ok(());
        }
        if restore {
            let memory = memory_of(child)?;
            let traps = self.traps.borrow();
            let loader = self.modules.loader_byte();
            let written = traps.iter().map(|(at, byte)| (*at, *byte));
            for (address, original) in written.chain(loader) {
                let mut held = [0u8];
                // What is not mapped in the child holds no trap there.
                if memory.read_exact_at(&mut held, address).is_ok() && held == [0xcc] {
                    memory
                        .write_all_at(&[original], address)
                        .map_err(|error| ptrace::named("restore a new process", &error))?;
                }
            }
        }
        ptrace::detach(child)
    }

    /// The process runs another program: nothing known of the old one holds.
    fn replaced(&mut self) -> io::Result<()> {
        let process = self.process;
        let others: Vec<u32> = self.threads.keys().copied().collect();
        for thread in others.into_iter().filter(|thread| *thread != process) {
            self.reaped(thread);
        }
        // The thread that did it goes on under the id of the first.
        if let Some(held) = self.threads.get_mut(&process)
            && std::mem::replace(&mut held.ending, false)
        {
            *held = Thread::stopped();
            self.report(process, EventKind::ThreadStarted);
        }
        self.memory = memory_of(process)?;
        self.traps.borrow_mut().clear();
        self.forget_modules(process);
        self.watch_loader()
    }
}
