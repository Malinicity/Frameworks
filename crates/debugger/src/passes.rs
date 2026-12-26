//! Where execution has been, read from the table a Debug build of the game
//! writes. Nothing is stopped or written to read it.

use crate::sys::Target;
use crate::types::{Pass, Passage, Sink};
use std::time::{Duration, Instant};

/// The table starts with its capacity and the number of arrivals.
const HEADER: usize = 16;
/// An entry is the number and node of an arrival, then its instance.
const ENTRY: usize = 16;
/// A table that says it holds more than this is not one.
const MOST: u64 = 1 << 16;
/// The most arrivals kept while the sink cannot take them.
const HELD: usize = 4096;
const PERIOD: Duration = Duration::from_millis(50);

/// The little-endian word at `at`.
fn word(table: &[u8], at: usize) -> Option<u64> {
    let bytes = table.get(at..at.checked_add(8)?)?;
    Some(u64::from_le_bytes(bytes.try_into().ok()?))
}

/// Add to `passage` the arrivals `table` holds from number `seen` on, and
/// return the number the next look starts at.
fn since(table: &[u8], seen: u64, passage: &mut Passage) -> u64 {
    let (Some(capacity), Some(count)) = (word(table, 0), word(table, 8)) else {
        return seen;
    };
    // A count that went back is that of another game.
    if capacity == 0 || count < seen {
        return count;
    }
    let from = seen.max(count.saturating_sub(capacity));
    passage.dropped += from - seen;
    for number in from..count {
        let Ok(at) = usize::try_from(number % capacity) else {
            return number;
        };
        let at = HEADER + at * ENTRY;
        let (Some(held), Some(instance)) = (word(table, at), word(table, at + 8)) else {
            return number;
        };
        let expected = (number + 1) & u64::from(u32::MAX);
        let behind = expected.wrapping_sub(held >> 32) & u64::from(u32::MAX);
        if behind == 0 {
            if let Ok(site) = u32::try_from(held & u64::from(u32::MAX)) {
                passage.passes.push(Pass { site, instance });
            }
        } else if behind < 1 << 31 {
            // Not written yet: it is read on a later look.
            return number;
        } else {
            passage.dropped += 1;
        }
    }
    count
}

/// The table of a running game and what takes what it holds.
pub(crate) struct Tap {
    symbol: String,
    sink: Sink,
    /// Where the table is, once its library is loaded.
    address: Option<u64>,
    seen: u64,
    /// Arrivals the sink has not taken yet.
    held: Passage,
    buffer: Vec<u8>,
    next: Instant,
}

impl Tap {
    pub(crate) fn new(symbol: &str, sink: Sink) -> Self {
        Self {
            symbol: String::from(symbol),
            sink,
            address: None,
            seen: 0,
            held: Passage::default(),
            buffer: Vec::new(),
            next: Instant::now(),
        }
    }

    /// The library is gone, and the table with it: the next one counts its
    /// arrivals from the start.
    pub(crate) fn unloaded(&mut self) {
        self.address = None;
        self.seen = 0;
    }

    /// Hand on what arrived since the last look, when it is time for one or
    /// `now` says so. A table that cannot be read is looked for again.
    pub(crate) fn look(&mut self, target: &Target, now: bool) {
        if !now && Instant::now() < self.next {
            return;
        }
        self.next = Instant::now() + PERIOD;
        if self.address.is_none() {
            self.address = target.symbol_address(&self.symbol).ok().flatten();
        }
        let Some(address) = self.address else {
            return;
        };
        self.read(target, address);
        let over = self.held.passes.len().saturating_sub(HELD);
        self.held.passes.drain(..over);
        self.held.dropped += over as u64;
        if !self.held.passes.is_empty() {
            (self.sink)(&mut self.held);
        }
    }

    fn read(&mut self, target: &Target, address: u64) {
        let mut header = [0u8; HEADER];
        if target.read(address, &mut header).is_err() {
            return;
        }
        let (Some(capacity), Some(count)) = (word(&header, 0), word(&header, 8)) else {
            return;
        };
        if count == self.seen || capacity == 0 || capacity > MOST {
            return;
        }
        let Ok(entries) = usize::try_from(capacity) else {
            return;
        };
        self.buffer.resize(HEADER + entries * ENTRY, 0);
        if target.read(address, &mut self.buffer).is_ok() {
            self.seen = since(&self.buffer, self.seen, &mut self.held);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A table of `capacity` entries after `written` arrivals, each at the
    /// node numbered ten more than itself, that says `count` arrived.
    fn table(capacity: u64, written: u64, count: u64) -> Vec<u8> {
        let mut words = vec![capacity, count];
        for slot in 0..capacity {
            let newest = (0..written).rev().find(|held| held % capacity == slot);
            words.extend(match newest {
                Some(number) => [((number + 1) << 32) | (number + 10), 7],
                None => [0, 0],
            });
        }
        words.iter().flat_map(|word| word.to_le_bytes()).collect()
    }

    fn sites(passage: &Passage) -> Vec<u32> {
        passage.passes.iter().map(|pass| pass.site).collect()
    }

    #[test]
    fn nothing_of_a_table_outlives_its_library() {
        let mut tap = Tap::new("table", Box::new(|_| {}));
        (tap.address, tap.seen) = (Some(8), 40);
        tap.unloaded();
        assert_eq!((tap.address, tap.seen), (None, 0));
    }

    #[test]
    fn a_look_takes_what_arrived_since_the_one_before() {
        let mut passage = Passage::default();
        assert_eq!(since(&table(4, 3, 3), 1, &mut passage), 3);
        assert_eq!(sites(&passage), [11, 12]);
        let first = passage.passes.first().map(|pass| pass.instance);
        assert_eq!((first, passage.dropped), (Some(7), 0));
    }

    #[test]
    fn what_was_written_over_is_counted_and_not_read() {
        let mut passage = Passage::default();
        assert_eq!(since(&table(4, 10, 10), 1, &mut passage), 10);
        assert_eq!(sites(&passage), [16, 17, 18, 19]);
        assert_eq!(passage.dropped, 5);
    }

    #[test]
    fn an_arrival_still_being_written_is_left_for_the_next_look() {
        // The count says three arrived; the third entry is not written yet.
        let held = table(4, 2, 3);
        let mut passage = Passage::default();
        assert_eq!(since(&held, 0, &mut passage), 2);
        assert_eq!(sites(&passage), [10, 11]);
    }
}
