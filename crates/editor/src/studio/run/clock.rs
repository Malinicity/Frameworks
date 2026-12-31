//! The time of an unattended run. What is asked for is the game's: it counts
//! from its first frame, which is where the steps it is driven with count
//! from, so starting the engine takes none of it, and neither does the time
//! the game is held at a stop.

use std::path::Path;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// The most the engine is given to show its first frame, beyond the time that
/// is asked for.
const STARTUP: Duration = Duration::from_secs(60);

/// Shared by the session, which holds the game, and by what watches its time.
pub(super) struct Clock(Mutex<Held>);

struct Held {
    limit: Duration,
    end: Instant,
    latest: Instant,
    shown: bool,
    /// Since when the game is held.
    since: Option<Instant>,
}

impl Clock {
    /// A game that does not say when it shows its first frame, a release
    /// build, is timed from its start.
    pub(super) fn new(limit: Duration, says: bool) -> Self {
        let startup = if says { STARTUP } else { Duration::ZERO };
        let end = Instant::now() + startup + limit;
        Self(Mutex::new(Held {
            limit,
            end,
            latest: end,
            shown: !says,
            since: None,
        }))
    }

    /// The latest the run may end, whether or not the game shows a frame.
    pub(super) fn latest(&self) -> Instant {
        self.held().latest
    }

    /// The game has stopped: its time stands until it goes on.
    pub(super) fn hold(&self) {
        self.held().since = Some(Instant::now());
    }

    pub(super) fn go_on(&self) {
        let mut held = self.held();
        if let Some(since) = held.since.take() {
            let lasted = since.elapsed();
            held.end += lasted;
            held.latest += lasted;
        }
    }

    /// Whether the time is up, by what the game has printed into `log`.
    pub(super) fn over(&self, log: &Path) -> bool {
        let mut held = self.held();
        if held.since.is_some() {
            return false;
        }
        let now = Instant::now();
        if !held.shown && framed(log) {
            held.shown = true;
            held.end = held.end.min(now + held.limit);
        }
        now >= held.end
    }

    fn held(&self) -> MutexGuard<'_, Held> {
        match self.0.lock() {
            Ok(held) => held,
            Err(poisoned) => poisoned.into_inner(),
        }
    }
}

fn framed(log: &Path) -> bool {
    let line = compiler::CLOCK_LINE.as_bytes();
    std::fs::read(log).is_ok_and(|held| held.windows(line.len()).any(|part| part == line))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_the_game_is_held_is_none_of_its_own() {
        let clock = Clock::new(Duration::from_millis(200), false);
        let log = Path::new("no log");
        clock.hold();
        std::thread::sleep(Duration::from_millis(300));
        assert!(!clock.over(log));
        clock.go_on();
        assert!(!clock.over(log));
    }
}
