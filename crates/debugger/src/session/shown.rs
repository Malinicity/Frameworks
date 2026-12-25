//! Telling the game that a debugger is there, so that it writes what its frames
//! cannot give, and reading what it wrote.

use super::Session;
use crate::shown::{HEADER, Shown, decode, length};
use crate::sys;
use crate::waits::word;

/// The tables of the game that hold what it shows and how far it got.
pub(super) struct Values {
    table: String,
    arrivals: String,
    /// Where the table is, once the game has been told of the debugger.
    address: Option<u64>,
}

impl Values {
    /// The library is gone: the next one is told anew.
    pub(super) fn unloaded(&mut self) {
        self.address = None;
    }
}

impl Session {
    /// Have the game write its values into the table named `table`; the table
    /// named `arrivals` says how many nodes execution has arrived at.
    pub fn follow_values(&mut self, table: &str, arrivals: &str) {
        self.values = Some(Values {
            table: String::from(table),
            arrivals: String::from(arrivals),
            address: None,
        });
        self.attach_values();
    }

    /// Tell the game, once its library is loaded. A game that cannot be told is
    /// told on the next look.
    pub(super) fn attach_values(&mut self) {
        let loaded = self.module.is_some();
        let Some(values) = &mut self.values else {
            return;
        };
        if !loaded || values.address.is_some() {
            return;
        }
        let found = sys::symbol_address(self.process, &values.table);
        values.address =
            found.filter(|address| sys::write(self.process, *address, &1u64.to_le_bytes()).is_ok());
    }

    /// What the game has written, when it has been told to and can be read.
    pub fn shown(&mut self) -> Option<Shown> {
        self.attach_values();
        let values = self.values.as_ref()?;
        let address = values.address?;
        let mut header = [0u8; HEADER];
        sys::read(self.process, address, &mut header).ok()?;
        let mut table = vec![0; length(&header)?];
        sys::read(self.process, address, &mut table).ok()?;
        let mut shown = decode(&table)?;
        let mut arrived = [0u8; 16];
        let counted = sys::symbol_address(self.process, &values.arrivals)?;
        sys::read(self.process, counted, &mut arrived).ok()?;
        shown.steps = word(&arrived, 8)?;
        Some(shown)
    }
}
