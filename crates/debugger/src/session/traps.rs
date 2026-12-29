//! The bytes patched into the process: one trap for each address, whoever
//! asked for it.

use super::{INT3, Session};
use crate::sys;
use crate::{Breakpoint, Error, ReceiverRole, Writings};
use std::ops::Range;

/// What a breakpoint's place says of the instruction it stands at.
type Position = (ReceiverRole, Option<usize>);

/// One patched instruction.
pub(super) struct Trap {
    /// The byte the trap covers.
    original: u8,
    armed: bool,
    /// The breakpoints that stand here, in the order they were resolved.
    logical: Vec<usize>,
    /// Steps that are running to here.
    borrowed: u32,
    /// What the positions that stand here agree the frame keeps.
    role: ReceiverRole,
    /// The outermost use of a macro a breakpoint here was put on.
    use_depth: Option<usize>,
}

impl Session {
    /// Whether a trap is in place at `address`.
    pub(super) fn armed(&self, address: u64) -> bool {
        self.traps.get(&address).is_some_and(|trap| trap.armed)
    }

    /// The first breakpoint asked for at the armed trap at `address`.
    pub(super) fn asked_at(&self, address: u64) -> Option<usize> {
        let trap = self.traps.get(&address).filter(|trap| trap.armed)?;
        trap.logical.first().copied()
    }

    /// The breakpoints that stand at the trap at `address`.
    pub(super) fn points_at(&self, address: u64) -> Vec<&Writings> {
        let held = self.traps.get(&address).into_iter();
        let indices = held.flat_map(|trap| &trap.logical);
        indices.filter_map(|at| self.points.get(*at)).collect()
    }

    /// The byte a trap at `address` hides.
    pub(super) fn hidden(&self, address: u64) -> Option<u8> {
        let trap = self.traps.get(&address).filter(|trap| trap.armed)?;
        Some(trap.original)
    }

    pub(super) fn role_at(&self, address: u64) -> ReceiverRole {
        match self.traps.get(&address) {
            Some(trap) => trap.role,
            None => ReceiverRole::Unavailable,
        }
    }

    pub(super) fn use_depth_at(&self, address: u64) -> Option<usize> {
        self.traps.get(&address).and_then(|trap| trap.use_depth)
    }

    /// Put the breakpoints of `indices` into the code. Every address is found
    /// before any is patched, and a failure lifts what was patched here.
    pub(super) fn resolve(&mut self, indices: Range<usize>) -> Result<(), Error> {
        // Without its PDB no line holds code: that is what is said, not that
        // the line asked for has none.
        if let Some(module) = self.module.as_ref().filter(|_| !indices.is_empty())
            && !sys::has_lines(self.process, module.base)
        {
            let library = module.path.display().to_string();
            return Err(Error::NoSymbols(["no PDB for ", &library].concat()));
        }
        let mut found: Vec<(u64, usize, Position)> = Vec::new();
        let mut unresolved = Vec::new();
        for index in indices {
            let Some(writings) = self.points.get(index) else {
                continue;
            };
            let before = found.len();
            for places in writings {
                let first = places.iter().find_map(|place| {
                    let address = self.address_of(place)?;
                    Some((address, index, (place.role, place.use_depth)))
                });
                if first.is_none()
                    && let Some(place) = places.first()
                {
                    unresolved.push(place.clone());
                }
                found.extend(first);
            }
            let asked = writings.first().and_then(|places| places.first());
            if let Some(first) = asked.filter(|_| found.len() == before) {
                return Err(Error::NotExecutable(first.clone()));
            }
        }
        let mut patched = Vec::new();
        for (address, index, position) in found {
            match self.claim(address, index, position) {
                Ok(true) => patched.push(address),
                Ok(false) => {}
                Err(error) => {
                    for address in patched {
                        drop(self.set_armed(address, false));
                        self.forget(address);
                    }
                    return Err(error);
                }
            }
        }
        self.unresolved.extend(unresolved);
        Ok(())
    }

    /// Hold the breakpoints that last arrived, if any did, in place of the
    /// ones held. A trap both lists want is not touched.
    pub(super) fn take_points(&mut self) -> Result<(), Error> {
        let Some(changes) = &self.changes else {
            return Ok(());
        };
        let Some(points) = changes.try_iter().last() else {
            return Ok(());
        };
        for trap in self.traps.values_mut() {
            trap.logical.clear();
        }
        self.points = points;
        if self.module.is_some() {
            for index in 0..self.points.len() {
                match self.resolve(index..index + 1) {
                    Err(Error::NotExecutable(at)) => self.unresolved.push(at),
                    done => done?,
                }
            }
        }
        let unwanted: Vec<u64> = self
            .traps
            .iter()
            .filter(|(_, trap)| trap.logical.is_empty() && trap.borrowed == 0)
            .map(|(address, _)| *address)
            .collect();
        for address in unwanted {
            self.set_armed(address, false)?;
            self.forget(address);
        }
        Ok(())
    }

    /// Drop the trap at `address`, whose byte is back. A thread may have run it
    /// and not been heard of yet, so the address stays known.
    fn forget(&mut self, address: u64) {
        self.traps.remove(&address);
        self.lifted.insert(address);
        self.interrupted.retain(|held| held.1 != address);
    }

    /// The address of the code on exactly this line of the loaded library.
    pub(super) fn address_of(&self, place: &Breakpoint) -> Option<u64> {
        let found = sys::address_of(self.process, &place.file, place.line);
        let exact = found.filter(|(_, line)| *line == place.line);
        exact.map(|(address, _)| address)
    }

    /// Note that breakpoint `index` stands at `address`, patching it when it
    /// is the first to ask; whether it was patched now.
    pub(super) fn claim(
        &mut self,
        address: u64,
        index: usize,
        position: Position,
    ) -> Result<bool, Error> {
        let (role, use_depth) = position;
        if let Some(trap) = self.traps.get_mut(&address) {
            // A step's own trap takes the role of the first to ask for it.
            let first = trap.logical.is_empty();
            let before = trap.use_depth.filter(|_| !first);
            trap.use_depth = before.into_iter().chain(use_depth).min();
            trap.role = match (first, trap.role == role) {
                (true, _) => role,
                (false, true) => role,
                (false, false) => ReceiverRole::Unavailable,
            };
            if !trap.logical.contains(&index) {
                trap.logical.push(index);
            }
            return Ok(false);
        }
        let trap = self.patch(address)?;
        let held = Trap {
            logical: vec![index],
            role,
            use_depth,
            ..trap
        };
        self.traps.insert(address, held);
        Ok(true)
    }

    /// Write a trap over the instruction at `address`. One that is already a
    /// trap belongs to someone else and is not claimed.
    fn patch(&self, address: u64) -> Result<Trap, Error> {
        let mut byte = 0u8;
        sys::read(self.process, address, std::slice::from_mut(&mut byte))?;
        if byte == INT3 {
            let why = String::from("the code already holds a trap of its own");
            return Err(Error::NoSymbols(why));
        }
        sys::write(self.process, address, &[INT3])?;
        Ok(Trap {
            original: byte,
            armed: true,
            logical: Vec::new(),
            borrowed: 0,
            role: ReceiverRole::Unavailable,
            use_depth: None,
        })
    }

    pub(super) fn set_armed(&mut self, address: u64, armed: bool) -> Result<(), Error> {
        let process = self.process;
        let Some(trap) = self.traps.get_mut(&address) else {
            return Ok(());
        };
        let byte = if armed { INT3 } else { trap.original };
        sys::write(process, address, &[byte])?;
        trap.armed = armed;
        Ok(())
    }

    /// A trap at `address` for the time of one step.
    pub(super) fn borrow_trap(&mut self, address: u64) -> Result<(), Error> {
        if !self.traps.contains_key(&address) {
            let trap = self.patch(address)?;
            self.traps.insert(address, trap);
        }
        if let Some(trap) = self.traps.get_mut(&address) {
            trap.borrowed = trap.borrowed.saturating_add(1);
        }
        Ok(())
    }

    /// The step is over: the byte goes back when nobody else stands there.
    pub(super) fn return_trap(&mut self, address: u64) -> Result<(), Error> {
        let Some(trap) = self.traps.get_mut(&address) else {
            return Ok(());
        };
        trap.borrowed = trap.borrowed.saturating_sub(1);
        if trap.borrowed > 0 || !trap.logical.is_empty() {
            return Ok(());
        }
        if self.ended.is_none() {
            self.set_armed(address, false)?;
        }
        self.forget(address);
        Ok(())
    }
}
