//! A query that draws among its places repeats its draw from the same seed and
//! ordinal, and no other seed is bound to.

use crate::check;
use godot::classes::Node;
use godot::prelude::*;
use states_core::query::{Context, Costs, Generator, Pick, Point, QueryCode, Space, Verdict};
use states_godot::StateTreeRunner;

/// One of many places around the asker, drawn.
pub(crate) struct Draw;

impl QueryCode for Draw {
    fn name(&self) -> &'static str {
        "Draw"
    }

    fn hash(&self) -> u64 {
        1
    }

    fn space(&self) -> Space {
        Space::Volume
    }

    fn generator(&self) -> Generator {
        Generator::Ring {
            radius: 2.0,
            count: 64,
        }
    }

    fn pick(&self) -> Pick {
        Pick::RandomTop(100)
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

async fn draw(runner: &mut Gd<StateTreeRunner>) -> PackedVector3Array {
    let answered = runner.signals().query_answered().to_future();
    runner.bind_mut().request_query("Draw".into());
    answered.await;
    runner.bind().query_points("Draw".into())
}

fn start(runner: &mut Gd<StateTreeRunner>, seed: i64) -> bool {
    runner.bind_mut().stop();
    runner.set("seed", &seed.to_variant());
    runner.bind_mut().start()
}

pub(crate) async fn drive(root: Gd<Node>) {
    let mut runner = root.get_node_as::<StateTreeRunner>("Hero/Runner");
    let started = start(&mut runner, 7);
    let saved = runner.bind().save_state();
    let first = draw(&mut runner).await;
    let restored = runner.bind_mut().restore_state(saved.clone());
    let again = draw(&mut runner).await;
    let mut held = check(
        "a_restored_run_draws_the_same_place",
        started && restored && first.len() == 1 && first == again,
    );
    let restarted = start(&mut runner, 7);
    let anew = draw(&mut runner).await;
    held &= check("the_same_seed_repeats_a_run", restarted && anew == first);
    let restarted = start(&mut runner, 8);
    let other = draw(&mut runner).await;
    held &= check("another_seed_draws_another", restarted && other != first);
    let restarted = start(&mut runner, 0);
    let placed = draw(&mut runner).await;
    let again = start(&mut runner, 0);
    let repeated = draw(&mut runner).await;
    held &= check(
        "no_seed_repeats_where_the_node_stays",
        restarted && again && repeated == placed,
    );
    runner.set_name("Other");
    let moved = start(&mut runner, 0);
    let apart = draw(&mut runner).await;
    held &= check("and_draws_apart_elsewhere", moved && apart != placed);
    let restored = runner.bind_mut().restore_state(saved);
    let kept = draw(&mut runner).await;
    held &= check("a_record_keeps_its_own_seed", restored && kept == first);
    check("states_passed", held);
}
