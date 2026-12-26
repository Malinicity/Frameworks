//! The memory of the process.

use super::Target;
use super::ptrace::named;
use std::io;
use std::os::unix::fs::FileExt;

const INT3: u8 = 0xcc;

impl Target {
    /// Fill `into` from `address`, whole or not at all.
    pub fn read(&self, address: u64, into: &mut [u8]) -> io::Result<()> {
        let read = self.memory.read_exact_at(into, address);
        read.map_err(|error| named("read the memory of the process", &error))
    }

    /// Write `bytes` at `address`, code included. A single `int3` is a trap:
    /// the byte it covers is kept, to know the trap when a thread runs it and
    /// to take it out of a new process.
    pub fn write(&self, address: u64, bytes: &[u8]) -> io::Result<()> {
        if bytes == [INT3] {
            let mut covered = [0u8];
            self.read(address, &mut covered)?;
            if covered != [INT3] {
                let [covered] = covered;
                self.traps.borrow_mut().insert(address, covered);
            }
        }
        self.poke(address, bytes)
    }

    /// `write`, for the traps of this module, which are not the session's.
    pub(super) fn poke(&self, address: u64, bytes: &[u8]) -> io::Result<()> {
        let written = self.memory.write_all_at(bytes, address);
        written.map_err(|error| named("write the memory of the process", &error))
    }
}
