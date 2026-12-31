//! A state that keeps looking: what each look saw is in the variables its
//! conditions read, on the physics clock, in a world with a wall.

use crate::check;
use crate::drive::{listen, refusal};
use godot::classes::Node;
use godot::prelude::*;
use states_godot::StateTreeRunner;

/// Half a second of physics frames, two looks of the tree's four a second.
const HALF: u8 = 30;

async fn frames(root: &Gd<Node>, count: u8) {
    let tree = root.get_tree();
    for _ in 0..count {
        tree.signals().physics_frame().to_future().await;
    }
}

fn number(runner: &Gd<StateTreeRunner>, name: &str) -> f64 {
    runner.bind().number_variable(name.into())
}

fn leaf(runner: &Gd<StateTreeRunner>) -> String {
    runner.bind().active_state().to_string()
}

pub(crate) async fn drive(root: Gd<Node>) {
    let mut runner = root.get_node_as::<StateTreeRunner>("Hero/Runner");
    let mut foe = root.get_node_as::<Node>("Foe");
    let answered = listen(&mut runner, "query_answered");
    let count = || answered.borrow().len();
    let mut held = check("a_watcher_starts", runner.bind_mut().start());

    frames(&root, HALF).await;
    let far = number(&runner, "distance");
    held &= check("it_sees_what_it_looks_for", number(&runner, "seen") == 1.0);
    held &= check("and_how_far_it_is", far > 2.0 && far < 20.0);
    let spot = runner.bind().place_variable("spot".into());
    held &= check("and_where", spot.length() > 2.0);
    held &= check("it_waits_out_of_reach", leaf(&runner) == "Waiting");

    let looks = count();
    frames(&root, HALF).await;
    held &= check("it_looks_again_and_again", count() >= looks + 2);

    let saved = runner.bind().save_state();
    held &= check(
        "a_watch_holds_no_save_back",
        !saved.is_empty() && refusal(&runner).is_empty(),
    );

    foe.remove_from_group("foes");
    frames(&root, HALF).await;
    let unseen = number(&runner, "unseen");
    let lost = number(&runner, "seen") == 0.0 && number(&runner, "distance") > 1e300;
    held &= check("what_is_gone_is_not_seen", lost);
    frames(&root, HALF).await;
    let longer = number(&runner, "unseen");
    held &= check("and_for_longer_each_time", longer > unseen + 0.4);
    let kept = runner.bind().place_variable("spot".into()).length() > 2.0;
    held &= check("the_last_place_stays", kept);

    foe.add_to_group("foes");
    let widened = runner.bind_mut().set_number_variable("reach".into(), 100.0);
    frames(&root, HALF).await;
    let struck = leaf(&runner) == "Strike" && number(&runner, "unseen") < 0.5;
    held &= check("within_reach_it_strikes", widened && struck);

    let restored = runner.bind_mut().restore_state(saved);
    let looks = count();
    frames(&root, HALF).await;
    held &= check(
        "a_restored_watch_keeps_looking",
        restored && count() > looks && leaf(&runner) == "Waiting",
    );

    runner.bind_mut().stop();
    let looks = count();
    frames(&root, HALF).await;
    held &= check("a_stopped_watch_looks_no_more", count() == looks);
    check("states_passed", held);
}
