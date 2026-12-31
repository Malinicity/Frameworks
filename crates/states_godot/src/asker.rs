//! A query asked by a node of its own, with no state tree, as `RunEQSQuery`
//! asks one for any querier. It looks from the body of the node or of the
//! nearest one above it, and tells when it has answered.

use crate::probe::Place;
use crate::queries::{self, Unseen};
use crate::seek::told;
use gas_godot::{Tell, freeing};
use godot::classes::{INode, Node};
use godot::prelude::*;
use states_core::identity_of;
use states_core::query::{Handle, MAX_POINTS, Point, Poll, Space, request_seed};
use std::cell::Cell;

thread_local! {
    /// The one-off asks of the game so far, so that each draws its own.
    static ASKS: Cell<u64> = const { Cell::new(0) };
}

#[derive(GodotClass)]
#[class(init, base=Node)]
pub struct QueryRunner {
    base: Base<Node>,
    /// The name of the query in the document.
    #[export]
    query_name: GString,
    /// The seed its draws start from: the same seed and inputs repeat a run.
    /// With 0 it comes from where the node is in the scene.
    #[export]
    seed: i64,
    /// Free the node once it has answered.
    #[export]
    one_shot: bool,
    /// Requests admitted so far, which numbers their draws.
    asked: u64,
    waiting: Option<Handle>,
    /// What `answer` says.
    said: &'static str,
    points: Vec<Point>,
    #[init(val = StringName::from("finished"))]
    finished_name: StringName,
}

#[godot_api]
impl QueryRunner {
    /// The query answered; `points` has the places it found.
    #[signal]
    pub fn finished(found: bool);

    /// Ask the query now. False when it is being asked already, or cannot
    /// look, which is said. The answer comes on a later physics frame.
    #[func]
    pub fn run(&mut self) -> bool {
        if self.waiting.is_some() {
            return false;
        }
        let name = self.query_name.to_string();
        self.points.clear();
        match self.admit(&name) {
            Ok(handle) => {
                self.waiting = Some(handle);
                self.said = "looking";
                true
            }
            Err(why) => {
                why.tell("the query runner", &name);
                self.said = "refused";
                false
            }
        }
    }

    /// Drop a query that has not answered.
    #[func]
    pub fn cancel(&mut self) -> bool {
        let Some(handle) = self.waiting.take() else {
            return false;
        };
        queries::cancel(handle);
        self.said = "";
        true
    }

    /// Whether an answer is still to come.
    #[func]
    pub fn is_running(&self) -> bool {
        self.waiting.is_some()
    }

    /// "looking", then "ranked", "empty" or why it failed; empty if not asked.
    #[func]
    pub fn answer(&self) -> GString {
        GString::from(self.said)
    }

    /// The places the last answer found, best first; in a flat world their
    /// third number is zero.
    #[func]
    pub fn points(&self) -> PackedVector3Array {
        let points = self.points.iter();
        points
            .map(|point| {
                let [x, y, z] = point.at;
                Vector3::new(x as f32, y as f32, z as f32)
            })
            .collect()
    }
}

impl QueryRunner {
    /// Ask `query` from the body of `querier` or of a node above it, through a
    /// child of it that goes once it has answered: connect to its `finished`
    /// signal and read its `points` there. With a `seed` of 0 the draws start
    /// from where the querier is, and each ask draws its own. None when it
    /// could not look, which is said.
    pub fn ask(querier: &Gd<Node>, query: &str, seed: i64) -> Option<Gd<Self>> {
        let mut runner = Self::new_alloc();
        let ordinal = ASKS.get().wrapping_add(1);
        ASKS.set(ordinal);
        {
            let from = || identity_of(&querier.get_path().to_string()).cast_signed();
            let mut held = runner.bind_mut();
            held.query_name = GString::from(query);
            held.one_shot = true;
            held.seed = if seed == 0 { from() } else { seed };
            held.asked = ordinal;
        }
        querier.clone().add_child(&runner);
        let asked = runner.bind_mut().run();
        if !asked {
            runner.queue_free();
        }
        asked.then_some(runner)
    }

    /// The last answer with the score of each place, best first.
    #[must_use]
    pub fn found(&self) -> &[Point] {
        &self.points
    }

    fn number(&self) -> u64 {
        self.base().instance_id().to_i64().unsigned_abs()
    }

    fn admit(&mut self, name: &str) -> Result<Handle, Unseen> {
        let code = queries::find(name).ok_or(Unseen::Unknown)?;
        let volume = code.space() == Space::Volume;
        let node = self.base().clone().upcast::<Node>();
        let body = Place::body(node, volume).ok_or(Unseen::NoBody(code.space()))?;
        let place = Place {
            actor: body,
            group: StringName::from(code.about()),
            volume,
        };
        let from = match self.seed.cast_unsigned() {
            0 => identity_of(&self.base().get_path().to_string()),
            seed => seed,
        };
        let ordinal = self.asked.saturating_add(1);
        let seed = request_seed(from, identity_of(code.name()), u64::MAX, ordinal);
        let handle = queries::request(self.number(), code, place, seed)?;
        self.asked = ordinal;
        Ok(handle)
    }

    /// Spend the frame's budget and tell the answer once it is ready.
    fn finish(&mut self) {
        let Some(handle) = self.waiting else {
            return;
        };
        queries::step();
        let outcome = match queries::poll(handle) {
            Poll::Pending => return,
            Poll::Ready(outcome) => Some(outcome),
            Poll::Stale => None,
        };
        self.waiting = None;
        let mut out = [Point::default(); MAX_POINTS];
        let taken = queries::take(handle, &mut out).ok();
        self.points.clear();
        if let Some(points) = taken.and_then(|count| out.get(..count)) {
            self.points.extend_from_slice(points);
        }
        self.said = told(outcome);
        let found = !self.points.is_empty();
        let name = self.finished_name.clone();
        self.tell(name, |_| [found.to_variant()]);
        // Whoever heard it may have asked again.
        if self.one_shot && self.waiting.is_none() {
            self.base_mut().queue_free();
        }
    }
}

#[godot_api]
impl INode for QueryRunner {
    fn ready(&mut self) {
        freeing::guard(&mut self.base_mut());
    }

    fn physics_process(&mut self, _delta: f64) {
        self.finish();
    }

    fn exit_tree(&mut self) {
        self.waiting = None;
        queries::release(self.number());
    }
}
