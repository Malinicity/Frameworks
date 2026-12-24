//! What a session hears of waits and costs, and the step over a wait: it ends
//! where the same continuation goes on, however long that takes.

use super::stepping::{Selection, ends};
use super::{Ev, Session};
use crate::{
    Continuation, Error, Inspecting, InspectionSink, ProfileSink, Stop, WaitKind, WaitSink,
};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// A step over a wait lasts as long as the wait does; a pause still ends it.
const WAITED: Duration = Duration::from_secs(24 * 60 * 60);

/// The wait a step is over: whose it is and when it was armed.
struct Stepped {
    link: Continuation,
    instance: Option<u64>,
    /// The number of the first event that can be that of this arming.
    from: Option<u64>,
}

impl Session {
    /// Make a step over the line of a wait of `links` end at its continuation.
    /// `table` is the name of the game's table of waits, which tells the
    /// continuation the step armed from any other of the same wait.
    pub fn link_waits(&mut self, table: &str, links: Vec<Continuation>) {
        self.watch.waits_at(table);
        self.links = links;
    }

    /// Hand `sink` what waits did, read from the table named `symbol`.
    pub fn follow_waits(&mut self, symbol: &str, sink: WaitSink) {
        self.watch.follow_waits(symbol, sink);
    }

    /// Hand `sink` what each node and function cost, read from the table named
    /// `symbol`, each time it changed.
    pub fn follow_profile(&mut self, symbol: &str, sink: ProfileSink) {
        self.watch.follow_costs(symbol, sink);
    }

    /// Hand `sink` each reading of the ability systems the game writes in the
    /// table named `symbol`, while `asked` says it is shown.
    pub fn follow_inspection(
        &mut self,
        symbol: &str,
        asked: Arc<Inspecting>,
        sink: InspectionSink,
    ) {
        self.watch.follow_inspection(symbol, asked, sink);
    }

    /// Read the tables once more when the game calls the function named
    /// `symbol`, which it does as its library closes: what happened since the
    /// last look would go with it.
    pub fn last_look_at(&mut self, symbol: &str) -> Result<(), Error> {
        self.watch.closes(symbol);
        if self.module.is_some() {
            self.watch_for_close()?;
        }
        Ok(())
    }

    /// Stop the closing library once, to read it.
    pub(super) fn watch_for_close(&mut self) -> Result<(), Error> {
        let Some(address) = self.watch.closing(self.process) else {
            return Ok(());
        };
        self.borrow_trap(address)
    }

    /// When `address` is where the library closes, read it and let it go on.
    pub(super) fn closing(&mut self, address: u64) -> Result<(), Error> {
        if !self.armed(address) || !self.watch.closed(address) {
            return Ok(());
        }
        self.look(true);
        self.return_trap(address)?;
        // Whoever reaches it now runs the instruction the trap stood on.
        self.lifted.insert(address);
        Ok(())
    }

    /// The wait that the line arms.
    pub(super) fn wait_at(&self, file: &str, line: u32) -> Option<Continuation> {
        let here = |held: &&Continuation| held.wait.line == line && ends(file, &held.wait.file);
        self.links.iter().find(here).cloned()
    }

    /// From the line that arms `link`, run to where the continuation it arms
    /// goes on, or to what stops the game first.
    pub(super) fn step_over_wait(
        &mut self,
        link: Continuation,
        selection: &mut Selection<'_>,
    ) -> Result<Stop, Error> {
        let instance = self.instance(link.wait.role);
        let found = self.watch.waits_since(self.process, u64::MAX);
        let from = found.map(|(_, count)| count);
        let resume = self.address_of(&link.resume);
        let address = resume.ok_or_else(|| Error::NotExecutable(link.resume.clone()))?;
        self.borrow_trap(address)?;
        let stepped = Stepped {
            link,
            instance,
            from,
        };
        let outcome = self.run_to_continuation(address, &stepped, selection);
        // Given back however the run ended.
        let released = self.return_trap(address);
        let stop = outcome?;
        released?;
        Ok(stop)
    }

    fn run_to_continuation(
        &mut self,
        address: u64,
        stepped: &Stepped,
        selection: &mut Selection<'_>,
    ) -> Result<Stop, Error> {
        let deadline = Instant::now() + WAITED;
        loop {
            match self.go(false, deadline)? {
                Ev::Hit(hit) => {
                    if let Some(index) = self.asked_at(hit)
                        && !self.skip_hit(hit, selection.only, selection.passed)
                    {
                        return self.breakpoint_stop(hit, index);
                    }
                    if hit == address && self.continues(stepped) {
                        let frame = self.frame()?;
                        return Ok(Stop::Stepped { frame });
                    }
                }
                other => {
                    if let Some(stop) = self.stop_of(other, true)? {
                        return Ok(stop);
                    }
                }
            }
        }
    }

    /// Whether the continuation that is about to run is the one the step
    /// armed. Where the game's table cannot say, the instance does.
    fn continues(&mut self, stepped: &Stepped) -> bool {
        let here = self.instance(stepped.link.resume.role);
        if stepped.instance.is_some() && here != stepped.instance {
            return false;
        }
        let Some(from) = stepped.from else {
            return true;
        };
        let Some((waits, _)) = self.watch.waits_since(self.process, from) else {
            return true;
        };
        let ours = waits.events.iter().filter(|event| {
            event.site == stepped.link.site
                && stepped.instance.is_none_or(|held| held == event.instance)
        });
        let armed = ours.clone().find(|event| event.kind == WaitKind::Armed);
        let resumed = ours.rev().find(|event| event.kind.resumes());
        match (armed, resumed) {
            (Some(armed), Some(resumed)) => waits.dropped > 0 || armed.token == resumed.token,
            // Nothing was armed by the step, so nothing of it goes on.
            _ => waits.dropped > 0,
        }
    }
}
