//! Moving through generated code: to the next operation of the program, or
//! line where no operations are given, into a call, or out of the function.
//!
//! Everything is built from single steps of the processor. A call that is not
//! being entered is run to its return, and what is called is never assumed
//! to be generated code: code the symbols have no line for is not stepped
//! through. Code the compiler gives no line, or compiles in from elsewhere,
//! is gone through, and so is the handler of a signal that arrives.

use super::walk::Walk;
use super::{Ev, Session, same_directory};
use crate::sys::Registers;
use crate::{Error, Operation, Operations, Step, Stop};
use std::sync::atomic::AtomicU64;
use std::time::{Duration, Instant};

const STEP_LIMIT: usize = 500_000;
const PATIENCE: Duration = Duration::from_secs(60);
const RET: u8 = 0xc3;
const RET_POP: u8 = 0xc2;
const REPEAT: u8 = 0xf3;
/// What the C library has a signal handler return to: the call that restores
/// what the signal interrupted (`mov rax, 15; syscall`).
const SIGRETURN: [u8; 9] = [0x48, 0xc7, 0xc0, 0x0f, 0, 0, 0, 0x0f, 0x05];
/// More than one instruction of a function moves its stack pointer by, and
/// less than the frame of a signal takes of the stack.
const FAR: u64 = 128;

pub(super) struct Selection<'a> {
    pub(super) only: &'a AtomicU64,
    pub(super) passed: &'a mut Vec<u64>,
}

/// Whether a stop is wanted in `file`: in one of the files of `scope`, or when
/// there are none, in any file of the directory the step started in.
fn wanted(file: &str, from: &str, scope: &[String]) -> bool {
    if scope.is_empty() {
        return same_directory(file, from);
    }
    scope.iter().any(|name| ends(file, name))
}

/// Whether `name` ends the path `file`, by whole names only: `functions.rs` is
/// not the end of `my_functions.rs`.
pub(super) fn ends(file: &str, name: &str) -> bool {
    let rest = file.strip_suffix(name);
    rest.is_some_and(|rest| rest.is_empty() || rest.ends_with('/'))
}

impl Session {
    /// Step from one operation of the program to the next, as `operations`
    /// tells them apart, however many lines each was written as. Without this
    /// a step goes to the next line.
    pub fn step_by(&mut self, operations: Operations) {
        self.operations = operations;
    }

    /// At a stop that is at a use of a macro or collapsed graph and not inside
    /// it, how many uses that use is itself inside of.
    pub fn use_depth(&self) -> Option<usize> {
        self.use_depth
    }

    fn operation(&self, file: &str, line: u32) -> Option<&Operation> {
        let mut files = self.operations.iter();
        let (_, lines) = files.find(|(name, _)| ends(file, name))?;
        lines.get(&line)
    }

    /// Run to the next operation, or line. Calls are stepped over; arriving in
    /// code that is out of `scope` (the generated files a stop is wanted in, as
    /// the sites name them, e.g. `src/functions.rs`; none means any file of the
    /// directory the step started in) continues until the next stop. From a
    /// stop that no line describes there is nothing to step: the game stays.
    pub fn step(&mut self, scope: &[String]) -> Result<Stop, Error> {
        self.advance(Step::Over, scope)
    }

    /// As [`Session::step`], but a call into code of `scope` is entered: the
    /// step ends on the first line of the callee. A call into anything else
    /// is stepped over.
    pub fn step_into(&mut self, scope: &[String]) -> Result<Stop, Error> {
        self.advance(Step::Into, scope)
    }

    /// Run until the function that is stopped returns, and stop in its
    /// caller. When the caller is out of `scope` the game continues, as it
    /// does when a step leaves generated code.
    pub fn step_out(&mut self, scope: &[String]) -> Result<Stop, Error> {
        self.advance(Step::Out, scope)
    }

    fn advance(&mut self, how: Step, scope: &[String]) -> Result<Stop, Error> {
        self.step_selected(how, scope, &AtomicU64::new(0), &mut Vec::new())
    }

    pub fn step_selected(
        &mut self,
        how: Step,
        scope: &[String],
        only: &AtomicU64,
        passed: &mut Vec<u64>,
    ) -> Result<Stop, Error> {
        let mut selection = Selection { only, passed };
        let deadline = Instant::now() + PATIENCE;
        // Killed from outside while held: the run is all that is left.
        if self.held.is_some() && self.target.lost()? {
            return self.run(PATIENCE);
        }
        let regs = self.registers()?;
        // A pause lands anywhere, the engine's own code included.
        let Some(mut start) = self.target.line_at(regs.rip)? else {
            let frame = self.frame()?;
            return Ok(Stop::Paused { frame });
        };
        // Paused in code compiled in from elsewhere: the step is of the line
        // that holds it.
        if let Some(site) = self
            .target
            .call_site(regs.rip)?
            .filter(|(file, _)| wanted(file, file, scope) && !wanted(&start.0, file, scope))
        {
            start = site;
        }
        let from = self.operation(&start.0, start.1).cloned();
        let depth = self.use_depth;
        // Going into a use runs nothing: the game is already before its first
        // node.
        if let (Step::Into, Some(depth), Some(from)) = (how, depth, &from)
            && depth < from.through.len()
        {
            self.use_depth = (depth + 1 < from.through.len()).then_some(depth + 1);
            let frame = self.frame()?;
            return Ok(Stop::Stepped { frame });
        }
        let by_operation = !self.operations.is_empty();
        let mut walk = by_operation.then(|| Walk::new(how, from.as_ref(), depth));
        let mut deadline = deadline;
        let mut armed = self.wait_at(&start.0, start.1);
        // Whether a step out has seen its function return.
        let mut left = false;
        for _ in 0..STEP_LIMIT {
            // Nothing of the activation follows a wait: a step that goes on
            // past the line that arms one, a use that holds it included, goes
            // on where its continuation does.
            if let Some(link) = armed.take()
                && walk.as_ref().map_or(
                    matches!(how, Step::Over | Step::Into) && depth.is_none(),
                    Walk::goes_on,
                )
            {
                let stop = self.step_over_wait(link, &mut selection)?;
                let (Some(walk), Stop::Stepped { frame }) = (&mut walk, &stop) else {
                    return Ok(stop);
                };
                let here = frame.file.as_deref().zip(frame.line);
                let code = here.and_then(|(file, line)| self.operation(file, line));
                if let Some(depth) = walk.arrive(code) {
                    self.use_depth = depth;
                    return Ok(stop);
                }
                armed = here.and_then(|(file, line)| self.wait_at(file, line));
                // The wait lasted as long as it did; the step goes on.
                deadline = Instant::now() + PATIENCE;
                continue;
            }
            let before = self.registers()?;
            let asked = by_operation || matches!(how, Step::Out);
            let leaving = asked && self.is_return(before.rip)?;
            let event = self.step_one(deadline, &mut selection)?;
            if !matches!(event, Ev::Step) {
                return self.stop_of(event, true)?.ok_or(Error::Ended);
            }
            let mut after = self.registers()?;
            // A signal took the thread into its handler before the instruction
            // ran: the handler is run to where it returns to.
            if self.entered_handler(&before, &after)? {
                let (at, sp) = (before.rip, before.rsp);
                match self.run_to(at, sp, deadline, &mut selection)? {
                    None => continue,
                    Some(stop) => return Ok(stop),
                }
            }
            if let Some(back) = self.returns_to(&before, &after)? {
                if matches!(how, Step::Into)
                    && let Some(entry) = self.entered(after.rip, &start.0, scope)?
                {
                    // Inside the callee: the step ends at its first line.
                    start = entry;
                    if let Some(walk) = &mut walk {
                        walk.entered();
                    }
                    continue;
                }
                match self.run_to(back, before.rsp, deadline, &mut selection)? {
                    None => after = self.registers()?,
                    Some(stop) => return Ok(stop),
                }
            }
            if let Some(walk) = walk.as_mut().filter(|_| leaving) {
                walk.returned();
            }
            left |= leaving;
            if let Some(index) = self.asked_at(after.rip)
                && !self.skip_hit(after.rip, selection.only, selection.passed)
            {
                return self.breakpoint_stop(after.rip, index);
            }
            if self.passes_through(after.rip, &start.0, scope)? {
                continue;
            }
            match self.target.line_at(after.rip)? {
                Some((file, line)) if wanted(&file, &start.0, scope) => {
                    let end = match &mut walk {
                        Some(walk) => walk.arrive(self.operation(&file, line)),
                        None => {
                            let done = match how {
                                Step::Out => left,
                                Step::Over | Step::Into => line != start.1 || file != start.0,
                            };
                            done.then_some(None)
                        }
                    };
                    if let Some(depth) = end {
                        self.use_depth = depth;
                        let frame = self.frame()?;
                        return Ok(Stop::Stepped { frame });
                    }
                    armed = self.wait_at(&file, line);
                }
                _ => return self.continue_selected(deadline, &mut selection),
            }
        }
        Err(Error::Timeout(PATIENCE))
    }

    fn continue_selected(
        &mut self,
        deadline: Instant,
        selection: &mut Selection<'_>,
    ) -> Result<Stop, Error> {
        loop {
            let event = self.go(false, deadline)?;
            if let Ev::Hit(at) = &event
                && self.asked_at(*at).is_some()
                && self.skip_hit(*at, selection.only, selection.passed)
            {
                continue;
            }
            if let Some(stop) = self.stop_of(event, false)? {
                return Ok(stop);
            }
        }
    }

    /// The line of a callee that is code of the scope.
    fn entered(
        &self,
        address: u64,
        from: &str,
        scope: &[String],
    ) -> Result<Option<(String, u32)>, Error> {
        let place = self.target.line_at(address)?;
        Ok(place.filter(|(file, _)| wanted(file, from, scope)))
    }

    /// Whether the step can neither end at `address` nor leave the code it is
    /// in there: the compiler gives it no line, or it was compiled in, from a
    /// file a stop is not wanted in, into code of one where it is.
    fn passes_through(&self, address: u64, from: &str, scope: &[String]) -> Result<bool, Error> {
        if self.target.is_unnumbered(address)? {
            return Ok(true);
        }
        if self.entered(address, from, scope)?.is_some() {
            return Ok(false);
        }
        let site = self.target.call_site(address)?;
        Ok(site.is_some_and(|(file, _)| wanted(&file, from, scope)))
    }

    /// Whether the last instruction did not run because a signal took the
    /// thread into its handler.
    pub(super) fn entered_handler(
        &self,
        before: &Registers,
        after: &Registers,
    ) -> Result<bool, Error> {
        if before.rsp.abs_diff(after.rsp) <= FAR {
            return Ok(false);
        }
        // A handler's frame is written. A large frame only just taken need not
        // even be there to read, and the word need not be an address at all.
        let mut word = [0u8; 8];
        let mut code = [0u8; SIGRETURN.len()];
        let read = self.target.read(after.rsp, &mut word).and_then(|()| {
            let returns_to = u64::from_le_bytes(word);
            self.target.read(returns_to, &mut code)
        });
        Ok(read.is_ok() && code == SIGRETURN)
    }

    /// Whether the instruction at `address` returns from its function. A
    /// trap there hides the first byte; the saved one is what counts.
    fn is_return(&self, address: u64) -> Result<bool, Error> {
        let mut code = [0u8; 2];
        self.target.read(address, &mut code)?;
        if let Some(original) = self.hidden(address)
            && let Some(first) = code.first_mut()
        {
            *first = original;
        }
        Ok(matches!(code, [RET | RET_POP, _] | [REPEAT, RET]))
    }

    /// Run until `address` is reached with the stack as it was before the
    /// call, by the thread that is being stepped, or another stop
    /// intervenes. `None` means the call returned. The stack tells the
    /// return of this call from that of a deeper one of the same function,
    /// and from another thread's. A breakpoint asked for at the address
    /// returned to is the caller's to ask about, as of any it arrives at.
    fn run_to(
        &mut self,
        address: u64,
        sp: u64,
        deadline: Instant,
        selection: &mut Selection<'_>,
    ) -> Result<Option<Stop>, Error> {
        self.borrow_trap(address)?;
        let outcome = self.run_to_trap(address, sp, deadline, selection);
        // Given back however the run ended.
        let released = self.return_trap(address);
        let stop = outcome?;
        released?;
        Ok(stop)
    }

    fn run_to_trap(
        &mut self,
        address: u64,
        sp: u64,
        deadline: Instant,
        selection: &mut Selection<'_>,
    ) -> Result<Option<Stop>, Error> {
        loop {
            match self.go(false, deadline)? {
                Ev::Hit(hit) => {
                    if hit == address && self.registers()?.rsp == sp {
                        return Ok(None);
                    }
                    if let Some(index) = self.asked_at(hit)
                        && !self.skip_hit(hit, selection.only, selection.passed)
                    {
                        return self.breakpoint_stop(hit, index).map(Some);
                    }
                }
                other => {
                    if let Some(stop) = self.stop_of(other, true)? {
                        return Ok(Some(stop));
                    }
                }
            }
        }
    }

    /// The return address, when the last instruction was a call.
    fn returns_to(&self, before: &Registers, after: &Registers) -> Result<Option<u64>, Error> {
        if after.rsp != before.rsp.wrapping_sub(8) {
            return Ok(None);
        }
        let mut word = [0u8; 8];
        self.target.read(after.rsp, &mut word)?;
        let target = u64::from_le_bytes(word);
        let near = target > before.rip && target <= before.rip + 16;
        Ok(near.then_some(target))
    }
}

#[cfg(test)]
mod tests {
    use super::wanted;

    #[test]
    fn a_file_of_the_scope_is_one_whose_whole_names_end_the_path() {
        let scope = [String::from("src/functions.rs")];
        let found = |file: &str| wanted(file, "", &scope);
        assert!(found("/home/crate/src/functions.rs"));
        assert!(found("src/functions.rs"));
        assert!(!found("/home/crate/src/Functions.rs"));
        assert!(!found("/home/crate/othersrc/functions.rs"));
        assert!(!found("/home/crate/src/my_functions.rs"));
    }
}
