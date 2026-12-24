//! Reading the tables of waits and costs from a running game. Nothing is
//! stopped or written to read them.

use crate::profile::{self, ProfileSink};
use crate::sys;
use crate::waits::{self, WaitSink, Waiting};
use std::time::{Duration, Instant};

/// The most events kept while the sink cannot take them.
const HELD: usize = 4096;
/// The most events a table of waits can say it holds.
const MOST: u64 = 1 << 16;
const WAITS_PERIOD: Duration = Duration::from_millis(50);
/// The table of costs is large, and is read less often.
const PROFILE_PERIOD: Duration = Duration::from_millis(500);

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

#[derive(Default)]
pub(crate) struct Watch {
    waits: Waits,
    costs: Costs,
    buffer: Vec<u8>,
    /// What the game calls as its library closes, and whether a trap stands
    /// there.
    closing: Symbol,
    trapped: bool,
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
