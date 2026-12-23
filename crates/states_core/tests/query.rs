//! Spatial queries with a mock of the engine: what is generated, filtered,
//! scored and picked, what a step may spend, and who owns an answer.

use allocation_counter::measure;
use states_core::query::{
    Asked, Context, Costs, Curve, Failure, Generator, Outcome as Found, Pick, Point, Poll, Probe,
    Profile, Queries, QueryCode, Refusal, Space, TakeError, Unavailable, Verdict, distance, mixed,
    scaled,
};

type Outcome = Result<(), Box<dyn std::error::Error>>;

const RAY: u8 = 1;

/// Walls hide every point left of the origin; the ground moves points up.
#[derive(Default)]
struct Mock {
    rays: u32,
    down: bool,
    foes: Vec<[f64; 3]>,
    served: Vec<u64>,
}

impl Probe for Mock {
    fn serve(&mut self, owner: u64, _: &'static str) {
        if self.served.len() < self.served.capacity() {
            self.served.push(owner);
        }
    }
    fn visible(&mut self, _: u32, _: [f64; 3], to: [f64; 3]) -> Result<bool, Unavailable> {
        self.rays += 1;
        if self.down {
            return Err(Unavailable::Physics);
        }
        Ok(to[0] >= 0.0)
    }
    fn overlaps(&mut self, _: u32, _: [f64; 3], _: f64) -> Result<bool, Unavailable> {
        Ok(false)
    }
    fn project(&mut self, at: [f64; 3]) -> Result<Option<[f64; 3]>, Unavailable> {
        Ok((at[1] <= 0.0).then_some([at[0], at[1] + 1.0, at[2]]))
    }
    fn path_cost(&mut self, from: [f64; 3], to: [f64; 3]) -> Result<Option<f64>, Unavailable> {
        Ok(Some(distance(from, to) * 2.0))
    }
    fn targets(&mut self, found: &mut [[f64; 3]]) -> Result<usize, Unavailable> {
        let mut held = 0;
        for (slot, foe) in found.iter_mut().zip(&self.foes) {
            *slot = *foe;
            held += 1;
        }
        Ok(held)
    }
}

/// Points round the asker, seen by the target, the nearest to it first.
struct Flank {
    space: Space,
    generator: Generator,
    pick: Pick,
    stages: u8,
}

impl Flank {
    const fn ring(pick: Pick) -> Self {
        Self {
            space: Space::Plane,
            generator: Generator::Ring {
                radius: 4.0,
                count: 4,
            },
            pick,
            stages: 2,
        }
    }
}

impl QueryCode for Flank {
    fn name(&self) -> &'static str {
        "Flank"
    }
    fn hash(&self) -> u64 {
        7
    }
    fn space(&self) -> Space {
        self.space
    }
    fn generator(&self) -> Generator {
        self.generator
    }
    fn pick(&self) -> Pick {
        self.pick
    }
    fn stages(&self) -> u8 {
        self.stages
    }
    fn cost(&self, stage: u8, costs: &Costs) -> u32 {
        if stage == 0 { costs.ray } else { costs.point }
    }
    fn step(&self, stage: u8, at: &mut Point, context: &mut Context<'_>) -> Verdict {
        let target = context.asked.target;
        match stage {
            0 => context.seen(target, at.at),
            RAY => {
                let near = 1.0 - scaled(distance(at.at, target), 0.0, 8.0);
                Verdict::Score(1.0, Curve::Linear.value(near))
            }
            _ => Verdict::Keep,
        }
    }
}

static BEST: Flank = Flank::ring(Pick::Best);
static ALL: Flank = Flank::ring(Pick::TopK(8));
static DRAWN: Flank = Flank::ring(Pick::RandomTop(100));

fn profile(slots: u16, budget: u32) -> Profile {
    Profile {
        slots,
        budget,
        costs: Costs::FIXTURE,
    }
}

const fn asked(owner: u64) -> Asked {
    Asked {
        owner,
        origin: [0.0, 0.0, 0.0],
        yaw: 0.0,
        target: [6.0, 0.0, 0.0],
        seed: 1,
    }
}

/// Steps until the answer is ready, and how many it took.
fn wait(
    queries: &mut Queries,
    mock: &mut Mock,
    handle: states_core::query::Handle,
) -> Result<(Found, u32), &'static str> {
    for step in 1..500 {
        queries.advance(mock);
        match queries.poll(handle) {
            Poll::Pending => {}
            Poll::Ready(found) => return Ok((found, step)),
            Poll::Stale => return Err("stale"),
        }
    }
    Err("never ready")
}

#[test]
fn a_ring_is_filtered_scored_and_the_best_comes_first() -> Outcome {
    let mut queries = Queries::new(1, profile(2, 128)).ok_or("profile")?;
    let mut mock = Mock::default();
    let handle = queries.request(&ALL, asked(9)).map_err(|_| "request")?;
    let (found, _) = wait(&mut queries, &mut mock, handle)?;
    // The point on the left is behind a wall.
    assert_eq!(found, Found::Ranked(3));
    let mut out = [Point::default(); 8];
    assert_eq!(queries.take(handle, &mut out), Ok(3));
    let firsts: Vec<_> = out.iter().take(3).map(|held| held.index).collect();
    // East is nearest; north and south tie and keep the order they were made.
    assert_eq!(firsts, [0, 1, 3]);
    assert!((out[0].at[0] - 4.0).abs() < 1e-9);
    assert!(out[1].score < out[0].score);
    assert_eq!(out[1].score.to_bits(), out[2].score.to_bits());
    assert_eq!(queries.take(handle, &mut out), Err(TakeError::Stale));
    assert_eq!(queries.poll(handle), Poll::Stale);
    Ok(())
}

#[test]
fn a_step_spends_its_budget_one_operation_a_visit_and_nobody_starves() -> Outcome {
    // Room for two rays a step and no more: a path costs as much.
    let mut queries = Queries::new(1, profile(4, 64)).ok_or("profile")?;
    let mut mock = Mock::default();
    let first = queries.request(&BEST, asked(1)).map_err(|_| "request")?;
    let second = queries.request(&BEST, asked(2)).map_err(|_| "request")?;
    queries.advance(&mut mock);
    queries.advance(&mut mock);
    let mut steps = 2;
    let done = |queries: &Queries, handle| queries.poll(handle) != Poll::Pending;
    while !done(&queries, first) || !done(&queries, second) {
        queries.advance(&mut mock);
        steps += 1;
        assert!(steps < 200, "a request starved");
    }
    assert_eq!(mock.rays, 8, "four points each, one ray apiece");
    assert!(steps >= 4, "two rays a step at most, took {steps}");
    assert!(Queries::new(1, profile(4, 63)).is_none());
    Ok(())
}

#[test]
fn an_answer_is_kept_until_taken_or_cancelled_and_a_full_service_says_so() -> Outcome {
    let mut queries = Queries::new(1, profile(1, 128)).ok_or("profile")?;
    let mut mock = Mock::default();
    let handle = queries.request(&BEST, asked(1)).map_err(|_| "request")?;
    assert_eq!(queries.request(&BEST, asked(2)), Err(Refusal::Full));
    wait(&mut queries, &mut mock, handle)?;
    for _ in 0..3 {
        queries.advance(&mut mock);
    }
    assert_eq!(queries.poll(handle), Poll::Ready(Found::Ranked(1)));
    let mut none: [Point; 0] = [];
    assert_eq!(queries.take(handle, &mut none), Err(TakeError::Room));
    assert!(queries.cancel(handle));
    assert!(!queries.cancel(handle));
    let next = queries.request(&BEST, asked(1)).map_err(|_| "request")?;
    assert_eq!(
        queries.poll(handle),
        Poll::Stale,
        "the slot has a new owner"
    );
    queries.release(1);
    assert_eq!(queries.poll(next), Poll::Stale);
    Ok(())
}

#[test]
fn no_point_is_not_a_failure_and_a_missing_world_is_one() -> Outcome {
    let mut queries = Queries::new(1, profile(2, 128)).ok_or("profile")?;
    let mut mock = Mock::default();
    let mut west = asked(1);
    west.origin = [-20.0, 0.0, 0.0];
    let handle = queries.request(&BEST, west).map_err(|_| "request")?;
    assert_eq!(wait(&mut queries, &mut mock, handle)?.0, Found::Empty);
    mock.down = true;
    let handle = queries.request(&BEST, asked(1)).map_err(|_| "request")?;
    let failed = Found::Failed(Failure::Unavailable(Unavailable::Physics));
    assert_eq!(wait(&mut queries, &mut mock, handle)?.0, failed);
    let mut lost = asked(1);
    lost.target[0] = f64::NAN;
    assert_eq!(queries.request(&BEST, lost), Err(Refusal::Invalid));
    let many = Box::leak(Box::new(Flank {
        generator: Generator::Ring {
            radius: 1.0,
            count: 300,
        },
        ..Flank::ring(Pick::Best)
    }));
    assert_eq!(queries.request(many, asked(1)), Err(Refusal::Invalid));
    let none = Box::leak(Box::new(Flank::ring(Pick::TopK(0))));
    assert_eq!(queries.request(none, asked(1)), Err(Refusal::Invalid));
    Ok(())
}

#[test]
fn a_drawn_answer_is_the_same_for_the_same_inputs() -> Outcome {
    let run = |seed| -> Result<(u16, u32), Box<dyn std::error::Error>> {
        let mut queries = Queries::new(1, profile(1, 64)).ok_or("profile")?;
        let mut mock = Mock::default();
        let mut ask = asked(1);
        ask.seed = seed;
        let handle = queries.request(&DRAWN, ask).map_err(|_| "request")?;
        let (_, steps) = wait(&mut queries, &mut mock, handle)?;
        let mut out = [Point::default(); 1];
        queries.take(handle, &mut out).map_err(|_| "take")?;
        Ok((out[0].index, steps))
    };
    assert_eq!(run(5)?, run(5)?);
    let mut picked = std::collections::BTreeSet::new();
    for seed in 0..32 {
        picked.insert(run(seed)?.0);
    }
    assert!(picked.len() > 1, "the seed changes nothing");
    assert_eq!(mixed(0, 0), 0xe220_a839_7b1d_cdaf);
    assert_eq!(mixed(0, 1), 0x6e78_9e6a_a1b9_65f4);
    Ok(())
}

/// The ground first, then what depends on where the point landed.
struct Ground;

impl QueryCode for Ground {
    fn name(&self) -> &'static str {
        "Ground"
    }
    fn hash(&self) -> u64 {
        8
    }
    fn space(&self) -> Space {
        Space::Volume
    }
    fn generator(&self) -> Generator {
        Generator::Around {
            radius: 1.0,
            per_target: 4,
        }
    }
    fn pick(&self) -> Pick {
        Pick::TopK(16)
    }
    fn stages(&self) -> u8 {
        2
    }
    fn cost(&self, stage: u8, costs: &Costs) -> u32 {
        if stage == 0 {
            costs.project
        } else {
            costs.point
        }
    }
    fn step(&self, stage: u8, at: &mut Point, context: &mut Context<'_>) -> Verdict {
        match stage {
            0 => context.projected(at),
            // Only a projected point stands above the floor.
            _ if at.at[1] > 0.5 => Verdict::Keep,
            _ => Verdict::Drop,
        }
    }
}

#[test]
fn points_ring_their_targets_on_the_ground_plane_and_move_before_later_tests() -> Outcome {
    let mut queries = Queries::new(1, profile(1, 128)).ok_or("profile")?;
    let mut mock = Mock {
        foes: vec![[0.0, 0.0, 0.0], [10.0, 0.0, 0.0]],
        ..Mock::default()
    };
    let handle = queries.request(&Ground, asked(1)).map_err(|_| "request")?;
    assert_eq!(wait(&mut queries, &mut mock, handle)?.0, Found::Ranked(8));
    let mut out = [Point::default(); 8];
    queries.take(handle, &mut out).map_err(|_| "take")?;
    // In a volume the ring lies on X and Z, and Y is up.
    let flat = out.iter().all(|held| (held.at[1] - 1.0).abs() < 1e-9);
    assert!(flat);
    assert!(out.iter().any(|held| held.at[2].abs() > 0.5));
    assert!(out.iter().any(|held| held.at[0] > 8.0));
    Ok(())
}

#[test]
fn a_projection_and_a_target_lookup_are_paid_at_their_own_cost() -> Outcome {
    let costs = Costs {
        project: 40,
        targets: 5,
        path: 1,
        ..Costs::FIXTURE
    };
    let held = |budget| Profile {
        slots: 1,
        budget,
        costs,
    };
    assert!(Queries::new(1, held(39)).is_none());
    let mut queries = Queries::new(1, held(40)).ok_or("profile")?;
    let mut mock = Mock {
        foes: vec![[0.0, 0.0, 0.0], [10.0, 0.0, 0.0]],
        ..Mock::default()
    };
    let handle = queries.request(&Ground, asked(1)).map_err(|_| "request")?;
    // The first step looks for the foes and makes the points, each projection
    // then spends a step, and what is judged after the last one takes one more.
    assert_eq!(wait(&mut queries, &mut mock, handle)?.1, 10);
    Ok(())
}

#[test]
fn warmed_steps_do_not_allocate() -> Outcome {
    let mut queries = Queries::new(1, profile(4, 128)).ok_or("profile")?;
    let mut mock = Mock::default();
    let mut out = [Point::default(); 8];
    let mut held = true;
    let mut round = |queries: &mut Queries, mock: &mut Mock| {
        let Ok(handle) = queries.request(&ALL, asked(1)) else {
            held = false;
            return;
        };
        while queries.poll(handle) == Poll::Pending {
            queries.advance(mock);
        }
        held &= queries.take(handle, &mut out).is_ok();
    };
    round(&mut queries, &mut mock);
    let used = measure(|| round(&mut queries, &mut mock));
    assert!(held);
    assert_eq!(used.count_total, 0);
    Ok(())
}

#[test]
fn the_probe_is_told_who_each_step_is_for_and_an_idle_service_starts_over() -> Outcome {
    // One operation a step.
    let mut queries = Queries::new(1, profile(2, 64)).ok_or("profile")?;
    let mut mock = Mock {
        served: Vec::with_capacity(64),
        ..Mock::default()
    };
    let first = queries.request(&BEST, asked(1)).map_err(|_| "request")?;
    wait(&mut queries, &mut mock, first)?;
    let mut out = [Point::default(); 8];
    queries.take(first, &mut out).map_err(|_| "take")?;
    // The next step has nothing to do and the turn goes back to the first slot.
    queries.advance(&mut mock);
    mock.served = Vec::with_capacity(64);
    let second = queries.request(&BEST, asked(2)).map_err(|_| "request")?;
    let third = queries.request(&BEST, asked(3)).map_err(|_| "request")?;
    queries.advance(&mut mock);
    assert_eq!(mock.served.first(), Some(&2), "{:?}", mock.served);
    wait(&mut queries, &mut mock, third)?;
    wait(&mut queries, &mut mock, second)?;
    assert!(mock.served.contains(&3));
    Ok(())
}

#[test]
fn every_candidate_says_what_dropped_it_until_the_answer_is_taken() -> Outcome {
    let mut queries = Queries::new(1, profile(1, 128)).ok_or("profile")?;
    let mut mock = Mock::default();
    let handle = queries.request(&ALL, asked(1)).map_err(|_| "request")?;
    wait(&mut queries, &mut mock, handle)?;
    let seen: Vec<(u16, Option<u8>)> = queries
        .candidates(handle)
        .map(|held| (held.point.index, held.dropped))
        .collect();
    // The point on the left is behind a wall, which the first test finds.
    assert_eq!(seen, [(0, None), (1, None), (2, Some(0)), (3, None)]);
    let mut out = [Point::default(); 8];
    queries.take(handle, &mut out).map_err(|_| "take")?;
    assert_eq!(queries.candidates(handle).count(), 0);
    Ok(())
}

/// Points kept as they were made, to see where a generator puts them.
struct Made(Generator);

impl QueryCode for Made {
    fn name(&self) -> &'static str {
        "Made"
    }
    fn hash(&self) -> u64 {
        9
    }
    fn space(&self) -> Space {
        Space::Plane
    }
    fn generator(&self) -> Generator {
        self.0
    }
    fn pick(&self) -> Pick {
        Pick::TopK(64)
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

fn made(code: &'static Made) -> Result<Vec<(f64, f64)>, &'static str> {
    let mut queries = Queries::new(1, profile(1, 128)).ok_or("profile")?;
    let mut mock = Mock::default();
    let handle = queries.request(code, asked(1)).map_err(|_| "request")?;
    wait(&mut queries, &mut mock, handle)?;
    let mut out = [Point::default(); 64];
    let count = queries.take(handle, &mut out).map_err(|_| "take")?;
    let hundredth = |value: f64| (value * 100.0).round() / 100.0;
    let points = out.iter().take(count);
    Ok(points
        .map(|held| (hundredth(held.at[0]), hundredth(held.at[1])))
        .collect())
}

#[test]
fn an_annulus_a_grid_and_a_cone_put_their_points_where_they_say() -> Outcome {
    static ANNULUS: Made = Made(Generator::Annulus {
        inner: 1.0,
        outer: 3.0,
        rings: 2,
        per_ring: 2,
    });
    static GRID: Made = Made(Generator::Grid {
        spacing: 2.0,
        half: 1,
    });
    static CONE: Made = Made(Generator::Cone {
        radius: 2.0,
        half_angle: std::f64::consts::FRAC_PI_2,
        rings: 2,
        per_ring: 3,
    });
    // The asker is where the helper puts it, facing along X.
    let at = asked(1).origin;
    let from = |x: f64, y: f64| (at[0] + x, at[1] + y);
    let ahead = [from(1.0, 0.0), from(-1.0, 0.0)];
    let farther = [from(3.0, 0.0), from(-3.0, 0.0)];
    assert_eq!(made(&ANNULUS)?, [ahead, farther].concat());
    let rows = [-2.0, 0.0, 2.0];
    let square: Vec<(f64, f64)> = rows
        .iter()
        .flat_map(|y| rows.iter().map(|x| from(*x, *y)))
        .collect();
    assert_eq!(made(&GRID)?, square);
    let near = [from(0.0, -1.0), from(1.0, 0.0), from(0.0, 1.0)];
    let far = [from(0.0, -2.0), from(2.0, 0.0), from(0.0, 2.0)];
    assert_eq!(made(&CONE)?, [near, far].concat());
    Ok(())
}

#[test]
fn every_curve_shapes_a_value_its_own_way() {
    let shaped = |curve: Curve| curve.value(0.5);
    let all = [
        Curve::Linear,
        Curve::Inverse,
        Curve::Square,
        Curve::Constant,
    ];
    assert_eq!(all.map(shaped), [0.5, 0.5, 0.25, 1.0]);
    assert_eq!(Curve::Inverse.value(0.25), 0.75);
}
