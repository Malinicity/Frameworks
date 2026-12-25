//! A query about a group with as many members as it holds, and with more.

use states_core::query::{
    Asked, Context, Costs, Failure, Generator, MAX_TARGETS, Outcome as Found, Pick, Point, Poll,
    Probe, Profile, Queries, QueryCode, Space, Unavailable, Verdict,
};

type Outcome = Result<(), Box<dyn std::error::Error>>;

/// A group of so many members: what fits is written, all are counted.
struct Crowd(usize);

impl Probe for Crowd {
    fn visible(&mut self, _: u32, _: [f64; 3], _: [f64; 3]) -> Result<bool, Unavailable> {
        Ok(true)
    }
    fn overlaps(&mut self, _: u32, _: [f64; 3], _: f64) -> Result<bool, Unavailable> {
        Ok(false)
    }
    fn project(&mut self, at: [f64; 3]) -> Result<Option<[f64; 3]>, Unavailable> {
        Ok(Some(at))
    }
    fn path_cost(&mut self, _: [f64; 3], _: [f64; 3]) -> Result<Option<f64>, Unavailable> {
        Ok(None)
    }
    fn targets(&mut self, found: &mut [[f64; 3]]) -> Result<usize, Unavailable> {
        for slot in found.iter_mut().take(self.0) {
            *slot = [0.0; 3];
        }
        Ok(self.0)
    }
}

/// Points made as its generator says, all of them kept.
struct Points(Generator);

/// One point beside each member.
static BESIDE: Points = Points(Generator::Around {
    radius: 1.0,
    per_target: 1,
});

/// Points around the asker, whoever is in the group.
static RING: Points = Points(Generator::Ring {
    radius: 1.0,
    count: 4,
});

impl QueryCode for Points {
    fn name(&self) -> &'static str {
        "Points"
    }
    fn hash(&self) -> u64 {
        10
    }
    fn space(&self) -> Space {
        Space::Plane
    }
    fn generator(&self) -> Generator {
        self.0
    }
    fn pick(&self) -> Pick {
        Pick::TopK(256)
    }
    fn stages(&self) -> u8 {
        0
    }
    fn cost(&self, _: u8, costs: &Costs) -> u32 {
        costs.point
    }
    fn step(&self, _: u8, _: &mut Point, _: &mut Context<'_>) -> Verdict {
        Verdict::Keep
    }
}

fn asked_about(code: &'static Points, members: usize) -> Result<Found, &'static str> {
    let profile = Profile {
        slots: 1,
        budget: 128,
        costs: Costs::FIXTURE,
    };
    let mut queries = Queries::new(1, profile).ok_or("profile")?;
    let asked = Asked {
        owner: 1,
        origin: [0.0; 3],
        yaw: 0.0,
        target: [0.0; 3],
        seed: 0,
    };
    let handle = queries.request(code, asked).map_err(|_| "request")?;
    for _ in 0..512 {
        queries.advance(&mut Crowd(members));
        if let Poll::Ready(found) = queries.poll(handle) {
            return Ok(found);
        }
    }
    Err("never ready")
}

#[test]
fn a_group_past_the_limit_is_refused_and_not_cut_short() -> Outcome {
    let all = u16::try_from(MAX_TARGETS)?;
    assert_eq!(asked_about(&BESIDE, MAX_TARGETS)?, Found::Ranked(all));
    let refused = Found::Failed(Failure::TooMany);
    assert_eq!(asked_about(&BESIDE, MAX_TARGETS + 1)?, refused);
    Ok(())
}

#[test]
fn a_query_that_makes_nothing_around_the_members_takes_any_group() -> Outcome {
    assert_eq!(asked_about(&RING, MAX_TARGETS + 1)?, Found::Ranked(4));
    Ok(())
}
