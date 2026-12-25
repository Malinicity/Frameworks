//! Reading the tables of waits and costs from a running game. Nothing is
//! stopped or written to read them; the one thing written is how many times
//! the game was let go on after being held.

use crate::inspect::{self, Inspecting, InspectionSink};
use crate::profile::{self, ProfileSink};
use crate::sys;
use crate::waits::{self, WaitSink, Waiting};
use std::io;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The most events kept while the sink cannot take them.
const HELD: usize = 4096;
/// The most events a table of waits can say it holds.
const MOST: u64 = 1 << 16;
const WAITS_PERIOD: Duration = Duration::from_millis(50);
/// The table of costs is large, and is read less often.
const PROFILE_PERIOD: Duration = Duration::from_millis(500);
const INSPECT_PERIOD: Duration = Duration::from_millis(100);

/// A table of the game and where it is, once its library is loaded.
#[derive(Default)]
struct Symbol {
    name: String,
    address: Option<u64>,
}

impl Symbol {
    fn named(name: &str) -> Self {
        Self {
            name: String::from(name),
            address: None,
        }
    }

    fn address(&mut self, process: usize) -> Option<u64> {
        if self.address.is_none() {
            self.address = sys::symbol_address(process, &self.name);
        }
        self.address
    }
}

/// The table of waits as it is now, into `buffer`.
fn read_waits(process: usize, address: u64, buffer: &mut Vec<u8>) -> Option<()> {
    let mut header = [0u8; waits::HEADER];
    sys::read(process, address, &mut header).ok()?;
    let capacity = waits::word(&header, 0).filter(|held| (1..=MOST).contains(held))?;
    let entries = usize::try_from(capacity).ok()?;
    buffer.resize(waits::HEADER + entries * waits::ENTRY, 0);
    sys::read(process, address, buffer).ok()
}

#[derive(Default)]
struct Waits {
    table: Symbol,
    sink: Option<WaitSink>,
    seen: u64,
    /// Events the sink has not taken yet.
    held: Waiting,
    next: Option<Instant>,
}

#[derive(Default)]
struct Costs {
    table: Symbol,
    sink: Option<ProfileSink>,
    /// The probes of the last profile handed on.
    probes: u64,
    next: Option<Instant>,
}

/// The reading of the ability systems, taken while it is asked for.
#[derive(Default)]
struct Inspected {
    table: Symbol,
    asked: Option<Arc<Inspecting>>,
    sink: Option<InspectionSink>,
    /// What the game was last told: whether it is shown, and of which.
    told: (bool, u64),
    /// The writing of the game last handed on.
    seen: u64,
    next: Option<Instant>,
}

#[derive(Default)]
pub(crate) struct Watch {
    waits: Waits,
    costs: Costs,
    inspected: Inspected,
    buffer: Vec<u8>,
    /// What the game calls as its library closes, and whether a trap stands
    /// there.
    closing: Symbol,
    trapped: bool,
    /// How many times the game was let go on after being held.
    stops: u64,
}

/// Whether it is time for another look, or `now` says so.
fn due(next: &mut Option<Instant>, period: Duration, now: bool) -> bool {
    let at = Instant::now();
    if !now && next.is_some_and(|next| at < next) {
        return false;
    }
    *next = Some(at + period);
    true
}

impl Watch {
    pub(crate) fn closes(&mut self, symbol: &str) {
        if self.closing.name != symbol {
            self.closing = Symbol::named(symbol);
        }
    }

    /// Where the library closes, when that is known and no trap is there yet.
    pub(crate) fn closing(&mut self, process: usize) -> Option<u64> {
        if self.trapped || self.closing.name.is_empty() {
            return None;
        }
        let address = self.closing.address(process);
        self.trapped = address.is_some();
        address
    }

    /// Whether `address` is where the library closes; it closes once.
    pub(crate) fn closed(&mut self, address: u64) -> bool {
        let here = self.trapped && self.closing.address == Some(address);
        self.trapped &= !here;
        here
    }

    /// Tell where the table of waits is, for steps that read it.
    pub(crate) fn waits_at(&mut self, symbol: &str) {
        if self.waits.table.name != symbol {
            self.waits.table = Symbol::named(symbol);
        }
    }

    pub(crate) fn follow_waits(&mut self, symbol: &str, sink: WaitSink) {
        self.waits_at(symbol);
        self.waits.sink = Some(sink);
    }

    pub(crate) fn follow_costs(&mut self, symbol: &str, sink: ProfileSink) {
        self.costs.table = Symbol::named(symbol);
        self.costs.sink = Some(sink);
    }

    pub(crate) fn follow_inspection(
        &mut self,
        symbol: &str,
        asked: Arc<Inspecting>,
        sink: InspectionSink,
    ) {
        self.inspected = Inspected {
            table: Symbol::named(symbol),
            asked: Some(asked),
            sink: Some(sink),
            ..Inspected::default()
        };
    }

    /// The game was held and is about to go on: count it in its table of
    /// costs, so that no run that was under way counts the time it was held.
    pub(crate) fn resuming(&mut self, process: usize) -> io::Result<()> {
        if self.costs.sink.is_none() {
            return Ok(());
        }
        let Some(address) = self.costs.table.address(process) else {
            return Ok(());
        };
        self.stops = self.stops.wrapping_add(1);
        let at = address.wrapping_add(profile::STOPS_AT);
        sys::write(process, at, &self.stops.to_le_bytes())
    }

    /// The library is gone, and its tables with it: the next one has its own
    /// addresses, counts from the start and is to be trapped where it closes.
    pub(crate) fn unloaded(&mut self) {
        (self.waits.table.address, self.waits.seen) = (None, 0);
        (self.costs.table.address, self.costs.probes) = (None, 0);
        (self.closing.address, self.trapped) = (None, false);
        let inspected = &mut self.inspected;
        inspected.table.address = None;
        (inspected.told, inspected.seen) = ((false, 0), 0);
    }

    /// The events the game holds from number `from` on, with those that are
    /// already written over counted as dropped.
    pub(crate) fn waits_since(&mut self, process: usize, from: u64) -> Option<(Waiting, u64)> {
        let address = self.waits.table.address(process)?;
        read_waits(process, address, &mut self.buffer)?;
        let mut found = Waiting::default();
        let next = waits::since(&self.buffer, from, &mut found);
        Some((found, next))
    }

    /// Hand on what changed since the last look.
    pub(crate) fn look(&mut self, process: usize, now: bool) {
        if self.waits.sink.is_some() && due(&mut self.waits.next, WAITS_PERIOD, now) {
            self.look_at_waits(process);
        }
        if self.costs.sink.is_some() && due(&mut self.costs.next, PROFILE_PERIOD, now) {
            self.look_at_costs(process);
        }
        if self.inspected.sink.is_some() && due(&mut self.inspected.next, INSPECT_PERIOD, now) {
            self.look_at_abilities(process);
        }
    }

    /// Tell the game what is asked when that changed, and take what it wrote.
    fn look_at_abilities(&mut self, process: usize) {
        let inspected = &mut self.inspected;
        let Some(asked) = inspected.asked.as_ref().map(|asked| asked.asked()) else {
            return;
        };
        // A game that was never asked is left alone.
        if !asked.0 && !inspected.told.0 {
            return;
        }
        let Some(address) = inspected.table.address(process) else {
            return;
        };
        if asked != inspected.told {
            // The instance first: the game looks at it once it is told to.
            let instance = sys::write(process, address.wrapping_add(8), &asked.1.to_le_bytes());
            let shown = u64::from(asked.0).to_le_bytes();
            if instance.is_err() || sys::write(process, address, &shown).is_err() {
                return;
            }
            inspected.told = asked;
        }
        if !asked.0 {
            return;
        }
        let mut header = [0u8; inspect::HEADER];
        if sys::read(process, address, &mut header).is_err() {
            return;
        }
        let Some((sequence, length)) = inspect::written(&header) else {
            return;
        };
        if sequence == inspected.seen {
            return;
        }
        self.buffer.resize(length, 0);
        let text = address.wrapping_add(inspect::HEADER as u64);
        let mut after = [0u8; inspect::HEADER];
        if sys::read(process, text, &mut self.buffer).is_err()
            || sys::read(process, address, &mut after).is_err()
            // Written again meanwhile: the next look takes it whole.
            || inspect::written(&after) != Some((sequence, length))
        {
            return;
        }
        if let Some(found) = inspect::decode(&header, &self.buffer)
            && let Some(sink) = &mut inspected.sink
        {
            inspected.seen = sequence;
            sink(found);
        }
    }

    fn look_at_waits(&mut self, process: usize) {
        let Some((found, next)) = self.waits_since(process, self.waits.seen) else {
            return;
        };
        let waits = &mut self.waits;
        waits.seen = next;
        waits.held.events.extend(found.events);
        waits.held.dropped += found.dropped;
        let over = waits.held.events.len().saturating_sub(HELD);
        waits.held.events.drain(..over);
        waits.held.dropped += over as u64;
        if let Some(sink) = &mut waits.sink
            && !(waits.held.events.is_empty() && waits.held.dropped == 0)
        {
            sink(&mut waits.held);
        }
    }

    fn look_at_costs(&mut self, process: usize) {
        let Some(address) = self.costs.table.address(process) else {
            return;
        };
        let mut header = [0u8; profile::HEADER];
        if sys::read(process, address, &mut header).is_err() {
            return;
        }
        let probes = waits::word(&header, 40);
        let Some(probes) = probes.filter(|probes| *probes != self.costs.probes) else {
            return;
        };
        let Some(length) = profile::length(&header) else {
            return;
        };
        self.buffer.resize(length, 0);
        if sys::read(process, address, &mut self.buffer).is_err() {
            return;
        }
        if let Some(found) = profile::decode(&self.buffer)
            && let Some(sink) = &mut self.costs.sink
        {
            self.costs.probes = probes;
            sink(found);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Watch;
    use std::sync::atomic::{AtomicU64, Ordering};

    #[test]
    fn nothing_found_in_a_library_outlives_it() {
        let mut watch = Watch::default();
        watch.closes("closing");
        watch.waits.table.address = Some(8);
        watch.costs.table.address = Some(16);
        watch.closing.address = Some(24);
        (watch.waits.seen, watch.costs.probes, watch.trapped) = (40, 7, true);
        watch.unloaded();
        let found = [
            watch.waits.table.address,
            watch.costs.table.address,
            watch.closing.address,
        ];
        assert_eq!(found, [None; 3]);
        assert_eq!((watch.waits.seen, watch.costs.probes), (0, 0));
        assert!(!watch.trapped);
    }

    #[test]
    fn going_on_after_a_hold_is_counted_in_the_table_of_costs() -> std::io::Result<()> {
        let table = [const { AtomicU64::new(0) }; 8];
        let mut watch = Watch::default();
        watch.follow_costs("table", Box::new(|_| {}));
        watch.costs.table.address = Some(table.as_ptr() as u64);
        // The pseudo handle of this process.
        watch.resuming(usize::MAX)?;
        watch.resuming(usize::MAX)?;
        let held: Vec<u64> = table.iter().map(|at| at.load(Ordering::Relaxed)).collect();
        assert_eq!(held, [0, 0, 0, 0, 0, 0, 0, 2]);
        Ok(())
    }
}
