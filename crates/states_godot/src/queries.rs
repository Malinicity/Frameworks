//! The one query service of the game: the requests of every runner, spent once
//! a physics frame with the engine as their probe. It has no clock of its own.

use crate::probe::{Asking, Place, Stage, nearest};
use godot::classes::Engine;
use godot::obj::Singleton;
use states_core::query::{
    Asked, Candidate, Costs, Handle, Point, Poll, Profile, Queries, QueryCode, Space, TakeError,
};
use std::cell::{Cell, RefCell};

/// The work profile of a game. One unit is one microsecond: each cost is the
/// p95 of one charged operation, serving its asker included, rounded up, taking
/// the worst case of that kind in 2D and 3D. The budget is the time target of a
/// step, one millisecond of queries a physics frame at that p95.
/// The slots are capacity, not measured.
///
/// Measured in Godot 4.8 with a release library on an i7-14700F, over 32 by 32
/// cells of ground with 64 obstacles and a group of sixteen, by
/// `what_the_probe_calls_cost`; samples in `artifacts/retest/states/probes`.
/// Longest p95 of each, in microseconds: point 0.8, overlap 2.1, ray 2.6, path
/// with no way 166.6, projection that misses 15.4, targets 11.8. A larger map or
/// group costs more. These are constants: the machine that runs a game never
/// changes them. Publish another from a new measurement.
pub(crate) const PROFILE: Profile = Profile {
    slots: 32,
    budget: 1000,
    costs: Costs {
        point: 1,
        overlap: 3,
        ray: 3,
        path: 167,
        project: 16,
        targets: 12,
    },
};

struct Service {
    queries: Queries,
    /// Where each query of a runner looks from, and at which nodes.
    places: Vec<(u64, &'static str, Place)>,
    asking: Asking,
    stepped: Option<u64>,
    found: Vec<(i64, [f64; 3])>,
}

thread_local! {
    static CODES: Cell<&'static [&'static dyn QueryCode]> = const { Cell::new(&[]) };
    static SERVICE: RefCell<Option<Service>> = const { RefCell::new(None) };
}

pub(crate) fn install(codes: &'static [&'static dyn QueryCode]) {
    CODES.set(codes);
}

pub(crate) fn forget() {
    CODES.set(&[]);
    SERVICE.take();
}

pub(crate) fn find(name: &str) -> Option<&'static dyn QueryCode> {
    CODES.get().iter().find(|code| code.name() == name).copied()
}

fn with<R>(work: impl FnOnce(&mut Service) -> R) -> Option<R> {
    SERVICE.with_borrow_mut(|held| held.as_mut().map(work))
}

/// The service for a request, made by the first one. Nothing else makes it, so a game without
/// queries never has one.
fn made<R>(work: impl FnOnce(&mut Service) -> R) -> Option<R> {
    SERVICE.with_borrow_mut(|held| {
        if held.is_none() {
            *held = Some(Service {
                queries: Queries::new(1, PROFILE)?,
                places: Vec::new(),
                asking: Asking::new(),
                stepped: None,
                found: Vec::new(),
            });
        }
        held.as_mut().map(work)
    })
}

/// Why a query could not look.
#[derive(Clone, Copy)]
pub(crate) enum Unseen {
    Unknown,
    /// No node with a place in the query's space.
    NoBody(Space),
    /// Nothing of the query's target group.
    NoTarget(&'static str),
    Service,
}

impl Unseen {
    pub(crate) fn tell(self, who: &str, name: &str) {
        let why = match self {
            Unseen::Unknown => ["no query has that name", "", ""],
            Unseen::NoBody(Space::Volume) => ["no 3D node is the runner or above it", "", ""],
            Unseen::NoBody(Space::Plane) => ["no 2D node is the runner or above it", "", ""],
            Unseen::NoTarget(group) => ["no node is in its target group \"", group, "\""],
            Unseen::Service => [
                "the query service takes no more requests or cannot place the asker",
                "",
                "",
            ],
        };
        let asked = [who, " could not look for a place: query \"", name, "\": "];
        crate::fail(&["STATES: ", &asked.concat(), &why.concat(), "."].concat());
    }
}

/// Admit a request for `owner`.
pub(crate) fn request(
    owner: u64,
    code: &'static dyn QueryCode,
    place: Place,
    seed: u64,
) -> Result<Handle, Unseen> {
    let admitted = made(|service| {
        let (origin, yaw) = place.facing().ok_or(Unseen::Service)?;
        let target = if place.group.is_empty() {
            origin
        } else {
            nearest(&place, origin, &mut service.found).ok_or(Unseen::NoTarget(code.about()))?
        };
        let asked = Asked {
            owner,
            origin,
            yaw,
            target,
            seed,
        };
        let admitted = service.queries.request(code, asked);
        let handle = admitted.map_err(|_| Unseen::Service)?;
        let name = code.name();
        service
            .places
            .retain(|held| (held.0, held.1) != (owner, name));
        service.places.push((owner, name, place));
        Ok(handle)
    });
    match admitted {
        Some(admitted) => admitted,
        None => Err(Unseen::Service),
    }
}

/// Spend the budget of this physics frame, once however many runners ask.
pub(crate) fn step() {
    let frame = Engine::singleton().get_physics_frames();
    with(|service| {
        if service.stepped == Some(frame) {
            return;
        }
        service.stepped = Some(frame);
        let mut stage = Stage::new(&mut service.asking, &service.places);
        service.queries.advance(&mut stage);
    });
}

pub(crate) fn poll(handle: Handle) -> Poll {
    match with(|service| service.queries.poll(handle)) {
        Some(poll) => poll,
        None => Poll::Stale,
    }
}

/// Every point of an answer not yet taken, for the debug view.
pub(crate) fn candidates(handle: Handle) -> Vec<Candidate> {
    let seen: Option<Vec<Candidate>> = with(|service| service.queries.candidates(handle).collect());
    seen.into_iter().flatten().collect()
}

/// The node, by its instance, the best place of a ready answer is around.
pub(crate) fn chosen(handle: Handle) -> Option<i64> {
    with(|service| service.queries.chosen(handle)).flatten()
}

pub(crate) fn take(handle: Handle, out: &mut [Point]) -> Result<usize, TakeError> {
    match with(|service| service.queries.take(handle, out)) {
        Some(taken) => taken,
        None => Err(TakeError::Stale),
    }
}

pub(crate) fn cancel(handle: Handle) {
    with(|service| service.queries.cancel(handle));
}

/// Drop every request of a runner that stops.
pub(crate) fn release(owner: u64) {
    with(|service| {
        service.queries.release(owner);
        service.places.retain(|held| held.0 != owner);
    });
}

#[cfg(test)]
mod tests {
    use super::{SERVICE, release};

    /// A game without queries never has a service. Building one needs the engine, which is
    /// not here, so this also fails if stopping a runner tries to.
    #[test]
    fn stopping_a_runner_makes_no_service() {
        release(7);
        assert!(SERVICE.with_borrow(Option::is_none));
    }
}
