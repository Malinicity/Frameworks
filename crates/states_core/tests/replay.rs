//! What makes a run repeatable: the seed of each request, the record around a
//! saved tree, and a query that waits for a world that is not there yet.

use states_core::query::{
    Asked, Context, Costs, Generator, Outcome, Pick, Point, Poll, Probe, Profile, Queries,
    QueryCode, Replay, SealError, Space, Unavailable, Verdict, request_seed, seal, unseal,
};

type Outcome2 = Result<(), Box<dyn std::error::Error>>;

const PROFILE: Profile = Profile {
    slots: 2,
    budget: 100,
    costs: Costs::FIXTURE,
};

#[test]
fn a_request_seed_folds_seed_tree_task_and_ordinal() {
    let base = request_seed(1, 2, 3, 4);
    assert_eq!(base, request_seed(1, 2, 3, 4));
    for other in [
        request_seed(9, 2, 3, 4),
        request_seed(1, 9, 3, 4),
        request_seed(1, 2, 9, 4),
        request_seed(1, 2, 3, 9),
        request_seed(1, 3, 2, 4),
    ] {
        assert_ne!(base, other);
    }
}

#[test]
fn a_sealed_record_keeps_its_seed_and_ordinal() -> Outcome2 {
    let replay = Replay {
        seed: 7,
        requests: 3,
    };
    let sealed = seal(b"tree", replay, PROFILE)?;
    let (read, record) = unseal(&sealed, PROFILE, 4)?;
    assert_eq!((read, record), (replay, &b"tree"[..]));
    Ok(())
}

#[test]
fn another_budget_profile_is_incompatible_and_damage_is_not() -> Outcome2 {
    let mut sealed = seal(b"tree", Replay::default(), PROFILE)?;
    let mut dearer = PROFILE;
    dearer.costs.ray += 1;
    let mut slower = PROFILE;
    slower.budget += 1;
    for other in [dearer, slower] {
        assert_eq!(unseal(&sealed, other, 4), Err(SealError::Incompatible));
    }
    if let Some(last) = sealed.last_mut() {
        *last ^= 1;
    }
    let damaged = unseal(&sealed, PROFILE, 4);
    assert!(matches!(damaged, Err(SealError::Record(_))));
    Ok(())
}

/// A world whose map is made on the third asking.
struct Late(u8);

impl Probe for Late {
    fn visible(&mut self, _: u32, _: [f64; 3], _: [f64; 3]) -> Result<bool, Unavailable> {
        Ok(true)
    }
    fn overlaps(&mut self, _: u32, _: [f64; 3], _: f64) -> Result<bool, Unavailable> {
        Ok(false)
    }
    fn project(&mut self, at: [f64; 3]) -> Result<Option<[f64; 3]>, Unavailable> {
        if self.0 < 2 {
            self.0 += 1;
            return Err(Unavailable::NotYet);
        }
        Ok(Some(at))
    }
    fn path_cost(&mut self, _: [f64; 3], _: [f64; 3]) -> Result<Option<f64>, Unavailable> {
        Ok(None)
    }
    fn targets(&mut self, _: &mut [[f64; 3]]) -> Result<usize, Unavailable> {
        Ok(0)
    }
}

struct Stands;

impl QueryCode for Stands {
    fn name(&self) -> &'static str {
        "Stands"
    }
    fn hash(&self) -> u64 {
        1
    }
    fn space(&self) -> Space {
        Space::Plane
    }
    fn generator(&self) -> Generator {
        Generator::Ring {
            radius: 1.0,
            count: 2,
        }
    }
    fn pick(&self) -> Pick {
        Pick::TopK(2)
    }
    fn stages(&self) -> u8 {
        1
    }
    fn cost(&self, _: u8, costs: &Costs) -> u32 {
        costs.project
    }
    fn step(&self, _: u8, point: &mut Point, context: &mut Context<'_>) -> Verdict {
        context.projected(point)
    }
}

#[test]
fn a_query_waits_for_a_map_that_is_not_made_yet() -> Outcome2 {
    let mut queries = Queries::new(1, PROFILE).ok_or("no service")?;
    let asked = Asked {
        owner: 1,
        origin: [0.0; 3],
        yaw: 0.0,
        target: [0.0; 3],
        seed: 0,
    };
    let handle = queries
        .request(&Stands, asked)
        .map_err(|_| "not admitted")?;
    let mut world = Late(0);
    queries.advance(&mut world);
    assert_eq!(queries.poll(handle), Poll::Pending);
    // One asking a step: the wait does not spend the budget over and over.
    assert_eq!(world.0, 1);
    queries.advance(&mut world);
    assert_eq!(queries.poll(handle), Poll::Pending);
    queries.advance(&mut world);
    assert_eq!(queries.poll(handle), Poll::Ready(Outcome::Ranked(2)));
    Ok(())
}
