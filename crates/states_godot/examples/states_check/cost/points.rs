//! The work the service charges as a point, spent through the service itself:
//! one operation a step, served by the engine probe as the game's service is. And
//! what dropping or refusing a request costs, which no step charges.

use super::{Case, FLAT, NAME, VOLUME, timed};
use states_core::query::{
    Asked, Context, Costs, Curve, Generator, Handle, Pick, Point, Poll, Profile, Queries,
    QueryCode, Refusal, Space, Verdict, distance, scaled,
};
use states_godot::measure::Probing;

const SLOTS: u16 = 32;
/// Every operation costs one, so a budget is a number of operations.
const EACH: Costs = Costs {
    point: 1,
    overlap: 1,
    ray: 1,
    path: 1,
    project: 1,
    targets: 1,
};

/// Rings of points scored by how far they are: arithmetic only.
struct Scored(Space);

impl QueryCode for Scored {
    fn name(&self) -> &'static str {
        NAME
    }

    fn hash(&self) -> u64 {
        1
    }

    fn space(&self) -> Space {
        self.0
    }

    fn generator(&self) -> Generator {
        Generator::Annulus {
            inner: 1.0,
            outer: 8.0,
            rings: 4,
            per_ring: 64,
        }
    }

    fn pick(&self) -> Pick {
        Pick::TopK(8)
    }

    fn stages(&self) -> u8 {
        1
    }

    fn cost(&self, _: u8, costs: &Costs) -> u32 {
        costs.point
    }

    fn step(&self, _: u8, at: &mut Point, context: &mut Context<'_>) -> Verdict {
        let near = scaled(distance(context.asked.origin, at.at), 0.0, 8.0);
        Verdict::Score(1.0, Curve::Inverse.value(near))
    }
}

static IN_VOLUME: Scored = Scored(Space::Volume);
static ON_PLANE: Scored = Scored(Space::Plane);

const fn asked(owner: u64, yaw: f64) -> Asked {
    Asked {
        owner,
        origin: [1.0, 0.0, 1.0],
        yaw,
        target: [1.0, 0.0, 1.0],
        seed: 7,
    }
}

fn service(budget: u32) -> Option<Queries> {
    Queries::new(
        1,
        Profile {
            slots: SLOTS,
            budget,
            costs: EACH,
        },
    )
}

fn steps(probing: &mut Probing, dim: &str, owner: u64, code: &'static Scored) -> Option<Case> {
    let mut queries = service(1)?;
    let mut handle = queries.request(code, asked(owner, 0.0)).ok()?;
    let mut out = [Point::default(); 8];
    Some(Case::of(&[dim, " point"].concat(), |allocations| {
        let mut held = true;
        if queries.poll(handle) != Poll::Pending {
            held = queries.take(handle, &mut out) == Ok(8);
            match queries.request(code, asked(owner, 0.0)) {
                Ok(next) => handle = next,
                Err(_) => held = false,
            }
        }
        let ((), ns) = timed(allocations, || {
            probing.probe(|probe| queries.advance(probe));
        });
        (held, ns)
    }))
}

/// Fill every slot, and start each request.
fn fill(probing: &mut Probing, queries: &mut Queries, held: &mut Vec<Handle>) {
    held.clear();
    while let Ok(handle) = queries.request(&IN_VOLUME, asked(VOLUME, 0.0)) {
        held.push(handle);
    }
    probing.probe(|probe| queries.advance(probe));
}

fn dropped(probing: &mut Probing) -> Option<[Case; 4]> {
    let mut queries = service(u32::from(SLOTS))?;
    let mut held = Vec::with_capacity(usize::from(SLOTS));
    let cancel = Case::of("cancel one", |allocations| {
        if held.is_empty() {
            fill(probing, &mut queries, &mut held);
        }
        let Some(handle) = held.pop() else {
            return (false, 0);
        };
        timed(allocations, || queries.cancel(handle))
    });
    queries.release(VOLUME);
    let release = Case::of("release thirty-two", |allocations| {
        fill(probing, &mut queries, &mut held);
        let ((), ns) = timed(allocations, || queries.release(VOLUME));
        let gone = held
            .iter()
            .all(|handle| queries.poll(*handle) == Poll::Stale);
        (gone && held.len() == usize::from(SLOTS), ns)
    });
    fill(probing, &mut queries, &mut held);
    let full = Case::of("refused full", |allocations| {
        let (answer, ns) = timed(allocations, || {
            queries.request(&IN_VOLUME, asked(VOLUME, 0.0))
        });
        (answer == Err(Refusal::Full), ns)
    });
    let invalid = Case::of("refused invalid", |allocations| {
        let (answer, ns) = timed(allocations, || {
            queries.request(&IN_VOLUME, asked(VOLUME, f64::NAN))
        });
        (answer == Err(Refusal::Invalid), ns)
    });
    Some([cancel, release, full, invalid])
}

/// Nothing is added for a service that could not be made, and the missing cases
/// fail the run that reads them.
pub(super) fn cases(probing: &mut Probing, cases: &mut Vec<Case>) {
    cases.extend(steps(probing, "3d", VOLUME, &IN_VOLUME));
    cases.extend(steps(probing, "2d", FLAT, &ON_PLANE));
    cases.extend(dropped(probing).into_iter().flatten());
}
