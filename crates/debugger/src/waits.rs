//! What waits did, as a Debug build of the game records it: each wait armed,
//! resumed and ended, with the token that tells one continuation from another
//! and the one whose code armed it. That link is the causality between tasks;
//! none of it is a call stack.

use crate::Breakpoint;

/// The table starts with its capacity and the number of events.
pub(crate) const HEADER: usize = 16;
/// An entry: its number, kind and site, instance, token, cause and time.
pub(crate) const ENTRY: usize = 48;

/// What became of a wait. The numbers are those the generated code writes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WaitKind {
    /// The continuation is held, waiting.
    Armed,
    /// What it waited for came: its continuation runs.
    Resumed,
    /// The signal did not come in time: its continuation runs.
    TimedOut,
    /// What it waited on is gone: its continuation runs.
    Lost,
    /// It was dropped before it could run.
    Cancelled,
    /// Its instance was freed with it still waiting.
    Released,
    /// The wait had no place for it.
    Refused,
    /// The activation of its continuation ended.
    Finished,
    /// The activation of its continuation ended in a fault.
    Failed,
}

impl WaitKind {
    fn of(number: u64) -> Option<Self> {
        const ALL: [WaitKind; 9] = [
            WaitKind::Armed,
            WaitKind::Resumed,
            WaitKind::TimedOut,
            WaitKind::Lost,
            WaitKind::Cancelled,
            WaitKind::Released,
            WaitKind::Refused,
            WaitKind::Finished,
            WaitKind::Failed,
        ];
        usize::try_from(number)
            .ok()
            .and_then(|at| ALL.get(at))
            .copied()
    }

    /// Whether the continuation starts to run at this event.
    pub fn resumes(self) -> bool {
        matches!(self, Self::Resumed | Self::TimedOut | Self::Lost)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WaitEvent {
    /// Its place among all the events of the run.
    pub number: u64,
    pub kind: WaitKind,
    /// The site of the wait node, in the map of the generated code.
    pub site: u32,
    /// The instance it belongs to, 0 for none.
    pub instance: u64,
    /// Which continuation: the same through its whole life.
    pub token: u64,
    /// The token of the continuation whose code armed it; 0 when it was armed
    /// by what the engine or a signal started.
    pub cause: u64,
    /// Nanoseconds since the first event of the run.
    pub at_ns: u64,
}

/// The events since the last look, oldest first.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Waiting {
    pub events: Vec<WaitEvent>,
    /// Events that were written over before they could be handed on.
    pub dropped: u64,
}

/// What takes the events; it leaves them when it cannot take them yet.
pub type WaitSink = Box<dyn FnMut(&mut Waiting) + Send>;

/// A wait of the generated code and where it goes on, as the compiler's map
/// links them: a step over the first ends at the second.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Continuation {
    /// The line that arms the wait.
    pub wait: Breakpoint,
    /// The first line of its continuation.
    pub resume: Breakpoint,
    /// The site of the wait node.
    pub site: u32,
}

/// The little-endian word at `at`.
pub(crate) fn word(table: &[u8], at: usize) -> Option<u64> {
    let bytes = table.get(at..at.checked_add(8)?)?;
    Some(u64::from_le_bytes(bytes.try_into().ok()?))
}

fn event(table: &[u8], at: usize, number: u64) -> Option<WaitEvent> {
    let field = |index: usize| word(table, at + index * 8);
    let what = field(1)?;
    Some(WaitEvent {
        number,
        kind: WaitKind::of(what >> 32)?,
        site: u32::try_from(what & u64::from(u32::MAX)).ok()?,
        instance: field(2)?,
        token: field(3)?,
        cause: field(4)?,
        at_ns: field(5)?,
    })
}

/// Add to `out` the events `table` holds from number `seen` on, and return
/// the number the next look starts at.
pub(crate) fn since(table: &[u8], seen: u64, out: &mut Waiting) -> u64 {
    let (Some(capacity), Some(count)) = (word(table, 0), word(table, 8)) else {
        return seen;
    };
    // A count that went back is that of another game.
    if capacity == 0 || count < seen {
        return count;
    }
    let from = seen.max(count.saturating_sub(capacity));
    out.dropped += from - seen;
    for number in from..count {
        let Ok(slot) = usize::try_from(number % capacity) else {
            return number;
        };
        let at = HEADER + slot * ENTRY;
        match word(table, at) {
            Some(stamp) if stamp == number + 1 => match event(table, at, number) {
                Some(found) => out.events.push(found),
                None => out.dropped += 1,
            },
            // Written over since.
            Some(stamp) if stamp > number + 1 => out.dropped += 1,
            // Not written yet: it is read on a later look.
            _ => return number,
        }
    }
    count
}

#[cfg(test)]
mod tests {
    use super::{WaitKind, Waiting, since};

    /// A table of `capacity` entries after `written` events that says `count`
    /// happened; event `n` is of kind `n % 3`, site 10 + n and token n.
    fn table(capacity: u64, written: u64, count: u64) -> Vec<u8> {
        let mut words = vec![capacity, count];
        for slot in 0..capacity {
            let newest = (0..written).rev().find(|held| held % capacity == slot);
            words.extend(match newest {
                Some(n) => [n + 1, ((n % 3) << 32) | (n + 10), 7, n, n / 2, n * 100],
                None => [0; 6],
            });
        }
        words.iter().flat_map(|word| word.to_le_bytes()).collect()
    }

    #[test]
    fn events_are_read_once_with_all_they_say() {
        let mut out = Waiting::default();
        assert_eq!(since(&table(4, 3, 3), 1, &mut out), 3);
        let read: Vec<_> = out
            .events
            .iter()
            .map(|held| (held.kind, held.site, held.token, held.cause, held.at_ns))
            .collect();
        assert_eq!(
            read,
            [
                (WaitKind::Resumed, 11, 1, 0, 100),
                (WaitKind::TimedOut, 12, 2, 1, 200)
            ]
        );
        assert_eq!(out.dropped, 0);
    }

    #[test]
    fn what_was_written_over_is_counted_and_what_is_not_written_waits() {
        let mut out = Waiting::default();
        assert_eq!(since(&table(4, 10, 10), 0, &mut out), 10);
        assert_eq!((out.events.len(), out.dropped), (4, 6));
        let mut out = Waiting::default();
        assert_eq!(since(&table(4, 2, 3), 0, &mut out), 2);
        assert_eq!((out.events.len(), out.dropped), (2, 0));
    }
}
