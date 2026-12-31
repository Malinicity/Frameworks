//! The queries a runner's states ask for: admitted when the task opens, taken
//! when the answer comes, and dropped with the state.

use crate::probe::Place;
use crate::queries::Unseen;
use crate::runner::StateTreeRunner;
use crate::show::{self, Mark};
use crate::{fail, queries};
use gas_godot::Tell;
use godot::classes::Node;
use godot::prelude::*;
use states_core::query::{
    Candidate, Failure, Handle, MAX_POINTS, Outcome, Point, Poll, QueryCode, Space, Unavailable,
    distance, request_seed,
};
use states_core::{Sight, StateId};

/// One request waiting for its answer.
pub(crate) struct Seek {
    /// The state and task that wait for it; none when the game asked.
    asker: Option<(StateId, u8)>,
    handle: Handle,
    code: &'static dyn QueryCode,
    /// The variable the best place is written into.
    into: Option<u16>,
    /// What a state that keeps looking writes what it saw into; no look
    /// answers its task.
    sight: Option<Sight>,
}

impl Seek {
    pub(crate) fn by_hand(&self) -> bool {
        self.asker.is_none()
    }

    /// Whether a save would lose its answer. A state that keeps looking looks
    /// again, so it holds no save back.
    pub(crate) fn owed(&self) -> bool {
        self.sight.is_none()
    }
}

/// What a query of this runner last came to; nothing when it could not look.
pub(crate) struct Answer {
    name: &'static str,
    /// The name as `query_answered` hands it over.
    said: GString,
    outcome: Option<Outcome>,
    points: Vec<Point>,
}

/// What `query_answer` says of one outcome.
pub(crate) fn told(outcome: Option<Outcome>) -> &'static str {
    let why = match outcome {
        Some(Outcome::Ranked(_)) => return "ranked",
        Some(Outcome::Empty) => return "empty",
        Some(Outcome::Failed(why)) => why,
        None => return "refused",
    };
    match why {
        Failure::Unavailable(Unavailable::Physics) => "no physics",
        Failure::Unavailable(Unavailable::Navigation) => "no navigation",
        Failure::Unavailable(Unavailable::Targets) => "no targets",
        // A request that waits is never an outcome.
        Failure::Unavailable(Unavailable::NotYet) => "looking",
        Failure::NotFinite => "not a number",
        Failure::TooMany => "too many",
    }
}

impl StateTreeRunner {
    fn number(&self) -> u64 {
        self.base().instance_id().to_i64().unsigned_abs()
    }

    pub(crate) fn seek(&mut self, state: StateId, task: u8, name: &'static str, into: Option<u16>) {
        if let Err(why) = self.look(Some((state, task)), name, into, None) {
            why.tell("a state", name);
            if let Some(into) = into.filter(|into| self.names_actor(*into)) {
                self.keep_actor(into, None);
            }
            self.answer(state, task, false);
            let said = self.keep(name, None, None);
            self.heard.push((said, false));
        }
    }

    /// Look once more for a task that keeps looking. One look of a task is
    /// waited for at a time.
    pub(crate) fn watch(&mut self, state: StateId, task: u8, name: &'static str, sight: Sight) {
        let asker = Some((state, task));
        if self.seeking.iter().any(|seek| seek.asker == asker) {
            return;
        }
        let Err(why) = self.look(asker, name, None, Some(sight)) else {
            return;
        };
        // Nothing to look at is not seeing it, which is an answer.
        let outcome = matches!(why, Unseen::NoTarget(_)).then_some(Outcome::Empty);
        if outcome.is_none() {
            why.tell("a state", name);
            // A full service is asked again when the next look is due.
            if !matches!(why, Unseen::Service) {
                self.answer(state, task, false);
            }
        }
        self.saw(sight, None, None);
        let said = self.keep(name, outcome, None);
        self.heard.push((said, false));
    }

    /// Write what a look saw: the best place and how far it is from here, or
    /// into an actor variable the actor chosen. False when that variable names
    /// none, which is not seeing it.
    fn saw(
        &mut self,
        mut sight: Sight,
        mut best: Option<([f64; 3], f64)>,
        chosen: Option<i64>,
    ) -> bool {
        let mut named = true;
        if let Some(into) = sight.into.filter(|into| self.names_actor(*into)) {
            sight.into = None;
            named = self.keep_actor(into, chosen);
            best = best.filter(|_| named);
        }
        let kept = self.run.as_mut();
        if !kept.is_some_and(|run| run.memory_mut().see(sight, best)) {
            fail("STATES: what a state saw has no variable to go in.");
        }
        named
    }

    /// The best place and how far it is from the body the query looks from.
    fn measured(&self, code: &'static dyn QueryCode, best: [f64; 3]) -> Option<([f64; 3], f64)> {
        let volume = code.space() == Space::Volume;
        let node = self.base().clone().upcast::<Node>();
        let place = Place {
            actor: Place::body(node, volume)?,
            group: StringName::default(),
            volume,
        };
        let (from, _) = place.facing()?;
        Some((best, distance(from, best)))
    }

    /// A query the game asks, outside any state.
    pub(crate) fn ask(&mut self, name: &str) -> bool {
        if !self.is_running() {
            fail("STATES: a runner looks only while its tree runs.");
            return false;
        }
        let mut asked = self.seeking.iter().filter(|seek| seek.by_hand());
        if asked.any(|seek| seek.code.name() == name) {
            return false;
        }
        let looked = self.look(None, name, None, None);
        if let Err(why) = looked {
            why.tell("the runner", name);
        }
        looked.is_ok()
    }

    pub(crate) fn drop_ask(&mut self, name: &str) -> bool {
        let asked = |seek: &Seek| seek.by_hand() && seek.code.name() == name;
        let Some(at) = self.seeking.iter().position(asked) else {
            return false;
        };
        queries::cancel(self.seeking.remove(at).handle);
        true
    }

    /// Where the query of this name is: "looking", how it ended, or empty.
    pub(crate) fn answer_of(&self, name: &str) -> &'static str {
        if self.seeking.iter().any(|seek| seek.code.name() == name) {
            return "looking";
        }
        let kept = self.found.iter().find(|held| held.name == name);
        kept.map_or("", |held| told(held.outcome))
    }

    fn look(
        &mut self,
        asker: Option<(StateId, u8)>,
        name: &str,
        into: Option<u16>,
        sight: Option<Sight>,
    ) -> Result<(), Unseen> {
        let code = queries::find(name).ok_or(Unseen::Unknown)?;
        let handle = self.admit(code, asker)?;
        self.seeking.push(Seek {
            asker,
            handle,
            code,
            into,
            sight,
        });
        Ok(())
    }

    fn admit(
        &mut self,
        code: &'static dyn QueryCode,
        asker: Option<(StateId, u8)>,
    ) -> Result<Handle, Unseen> {
        let volume = code.space() == Space::Volume;
        let node = self.base().clone().upcast::<Node>();
        let body = Place::body(node, volume).ok_or(Unseen::NoBody(code.space()))?;
        let place = Place {
            actor: body,
            group: StringName::from(code.about()),
            volume,
        };
        let task = asker.map_or(u64::MAX, |(state, task)| {
            u64::from(state.0) << 8 | u64::from(task)
        });
        let ordinal = self.replay.requests.saturating_add(1);
        let seed = request_seed(self.replay.seed, self.tree_id, task, ordinal);
        let handle = queries::request(self.number(), code, place, seed)?;
        self.replay.requests = ordinal;
        Ok(handle)
    }

    /// Spend the frame's budget and give the tree the answers that are ready.
    pub(crate) fn finish_seeks(&mut self) {
        if self.seeking.is_empty() {
            return;
        }
        queries::step();
        let mut out = [Point::default(); MAX_POINTS];
        let mut at = 0;
        while let Some(seek) = self.seeking.get(at) {
            let (handle, asker, code, into) = (seek.handle, seek.asker, seek.code, seek.into);
            let sight = seek.sight;
            let outcome = match queries::poll(handle) {
                Poll::Pending => {
                    at += 1;
                    continue;
                }
                Poll::Ready(outcome) => Some(outcome),
                Poll::Stale => None,
            };
            self.seeking.remove(at);
            let name = code.name();
            let seen = (self.show_queries && show::possible()).then(|| queries::candidates(handle));
            let chosen = queries::chosen(handle);
            let taken = queries::take(handle, &mut out);
            let points = taken.ok().and_then(|count| out.get(..count));
            let mut found = points.is_some_and(|points| !points.is_empty());
            if let Some(seen) = seen {
                let volume = code.space() == Space::Volume;
                self.show_places(seen, code, points, volume);
            }
            let said = self.keep(name, outcome, points);
            let best = points.and_then(<[Point]>::first);
            if let Some(sight) = sight {
                let best = best.and_then(|best| self.measured(code, best.at));
                found &= self.saw(sight, best, chosen);
            } else {
                if let Some(into) = into.filter(|into| self.names_actor(*into)) {
                    found &= self.keep_actor(into, chosen);
                } else if let Some((into, best)) = into.zip(best) {
                    self.keep_place(into, best.at);
                }
                if let Some((state, task)) = asker {
                    self.answer(state, task, found);
                }
            }
            self.heard.push((said, found));
        }
    }

    /// Keeps what the query of `name` came to, and answers its name as it is told.
    fn keep(
        &mut self,
        name: &'static str,
        outcome: Option<Outcome>,
        points: Option<&[Point]>,
    ) -> GString {
        if !self.found.iter().any(|held| held.name == name) {
            self.found.push(Answer {
                name,
                said: GString::from(name),
                outcome,
                points: Vec::with_capacity(MAX_POINTS),
            });
        }
        let Some(held) = self.found.iter_mut().find(|held| held.name == name) else {
            return GString::new();
        };
        held.outcome = outcome;
        held.points.clear();
        if let Some(points) = points {
            held.points.extend_from_slice(points);
        }
        held.said.clone()
    }

    fn show_places(
        &mut self,
        seen: Vec<Candidate>,
        code: &'static dyn QueryCode,
        kept: Option<&[Point]>,
        volume: bool,
    ) {
        let picked =
            |index: u16| kept.is_some_and(|kept| kept.iter().any(|held| held.index == index));
        let marks: Vec<Mark> = seen
            .into_iter()
            .map(|candidate| Mark {
                candidate,
                dropped: candidate.dropped.map_or("", |stage| code.label(stage)),
                picked: picked(candidate.point.index),
            })
            .collect();
        self.hide_queries();
        let holder = show::draw(&marks, volume);
        self.base_mut().add_child(&holder);
        self.shown = Some(holder);
    }

    pub(crate) fn hide_queries(&mut self) {
        if let Some(mut holder) = self.shown.take()
            && holder.is_instance_valid()
        {
            holder.queue_free();
        }
    }

    /// A state that was left takes its requests with it.
    pub(crate) fn cancel_seeks_left(&mut self) {
        let run = self.run.as_ref();
        self.seeking.retain(|seek| {
            let owed = seek.asker.is_none_or(|asker| {
                run.is_some_and(|run| {
                    let mut pending = run.memory().pending();
                    pending.any(|(state, task, _)| (state, task) == asker)
                })
            });
            if !owed {
                queries::cancel(seek.handle);
            }
            owed
        });
    }

    pub(crate) fn drop_seeks(&mut self) {
        self.seeking.clear();
        self.heard.clear();
        queries::release(self.number());
    }

    /// The places the last answer of a query found, best first.
    pub(crate) fn places(&self, name: &str) -> PackedVector3Array {
        let kept = self.found.iter().find(|held| held.name == name);
        let points = kept.into_iter().flat_map(|held| &held.points);
        points
            .map(|point| {
                let [x, y, z] = point.at;
                Vector3::new(x as f32, y as f32, z as f32)
            })
            .collect()
    }

    pub(crate) fn say_answered(&mut self) {
        let turn = self.turn;
        let mut heard = std::mem::take(&mut self.heard);
        for (name, found) in heard.drain(..) {
            // A listener stopped or replaced the run the rest belong to.
            if self.turn != turn {
                break;
            }
            self.tell(self.signals_named.query_answered.clone(), |_| {
                [name.to_variant(), found.to_variant()]
            });
        }
        // Keep the room for the next ones.
        if self.heard.is_empty() {
            self.heard = heard;
        }
    }
}
