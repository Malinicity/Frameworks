//! The runs of beats that ask nothing of the player: actions, branches and random points.
//! None leads back to itself, since what a branch reads stays the same within
//! a turn, and none queues more than the game takes.

use super::{Act, Beat, ContentError, Dialogue, MAX_QUEUED_ACTIONS, Then};

/// What the runs that start at a beat hold, at most.
#[derive(Clone, Copy, Default)]
struct Run {
    queued: usize,
    trades: bool,
}

#[derive(Clone, Copy)]
enum Mark {
    New,
    Open,
    Done(Run),
}

impl Dialogue {
    pub(super) fn admit_runs(&self) -> Result<(), ContentError> {
        let mut marks = vec![Mark::New; self.beats.len()];
        (0..self.beats.len()).try_for_each(|at| self.run(at, &mut marks).map(drop))
    }

    /// Whether what follows is a line of the dialogue or its end.
    fn leads_to_line(&self, then: Then) -> bool {
        match then {
            Then::End => true,
            Then::Beat(at) => matches!(
                usize::try_from(at).ok().and_then(|at| self.beats.get(at)),
                Some(Beat::Say { .. })
            ),
        }
    }

    /// The runs from `at`; the recursion is no deeper than the beats are many.
    fn run(&self, at: usize, marks: &mut [Mark]) -> Result<Run, ContentError> {
        let (beat, ways) = match self.beats.get(at) {
            Some(beat @ Beat::Do { then, .. }) => (beat, vec![*then]),
            Some(
                beat @ Beat::Branch {
                    then, otherwise, ..
                },
            ) => (beat, vec![*then, *otherwise]),
            Some(beat @ Beat::Random { ways }) => (beat, ways.iter().map(|way| way.1).collect()),
            _ => return Ok(Run::default()),
        };
        let mark = marks.get_mut(at).ok_or(ContentError::Beat)?;
        match *mark {
            Mark::Done(run) => return Ok(run),
            Mark::Open => return Err(ContentError::ActionCycle),
            Mark::New => *mark = Mark::Open,
        }
        let mut run = Run::default();
        for way in ways {
            let Then::Beat(next) = way else { continue };
            let next = usize::try_from(next).map_err(|_| ContentError::Beat)?;
            let after = self.run(next, marks)?;
            run.queued = run.queued.max(after.queued);
            run.trades |= after.trades;
        }
        if let Beat::Do { act, then } = beat {
            // A trade is the only action of its run, and what follows shows it.
            let trade = matches!(act, Act::Trade { .. });
            if run.trades || (trade && !self.leads_to_line(*then)) {
                return Err(ContentError::TradeAlone);
            }
            run.trades = trade;
            let own = matches!(
                act,
                Act::Count(_) | Act::SetNumber { .. } | Act::AddNumber { .. }
            );
            run.queued += usize::from(!own);
        }
        if run.queued > MAX_QUEUED_ACTIONS {
            return Err(ContentError::ActionLimit);
        }
        *marks.get_mut(at).ok_or(ContentError::Beat)? = Mark::Done(run);
        Ok(run)
    }
}
