//! A restored task that waits for a dialogue rebinds to that dialogue only, and
//! a restore that leaves such a task ends the talk it started.

use crate::drive::{listen, tick};
use crate::{active, check};
use godot::prelude::*;
use rpg_godot::DialogueRunner;
use states_godot::StateTreeRunner;

/// From `Greet`, its dialogue running, to the end of the run.
pub(super) async fn rebind(
    runner: &mut Gd<StateTreeRunner>,
    dialogue: &mut Gd<DialogueRunner>,
    shut: PackedByteArray,
) -> bool {
    let ended = listen(runner, "task_ended");
    let session = dialogue.bind().save_session();
    let saved = runner.bind().save_state();
    runner.bind_mut().stop();
    let loaded = dialogue.bind_mut().load_session(session);
    let restored = runner.bind_mut().restore_state(saved.clone());
    tick(runner, 2).await;
    let waits = loaded && restored && active(runner) == "Greet" && dialogue.bind().is_running();
    let mut held = check("a_restored_talk_waits_for_its_dialogue", waits);
    dialogue.bind_mut().continue_dialogue();
    tick(runner, 1).await;
    held &= check(
        "the_end_of_a_talk_is_heard",
        ended
            .borrow()
            .first()
            .is_some_and(|said| said == "Greet true"),
    );
    tick(runner, 1).await;
    held &= check("the_rebound_talk_moves_on", active(runner) == "Pay");
    // Another conversation is not the one that was saved.
    runner.bind_mut().stop();
    let other = dialogue.bind_mut().start_dialogue("Gossip".into());
    let restored = runner.bind_mut().restore_state(saved.clone());
    tick(runner, 2).await;
    let gave_up = other && restored && active(runner) == "Shut";
    held &= check("another_dialogue_is_not_the_saved_one", gave_up);
    runner.bind_mut().stop();
    held &= check("and_is_left_running", dialogue.bind().is_running());
    held & replaced(runner, dialogue, saved, shut).await
}

/// Restores over a path that talks, its dialogue running.
async fn replaced(
    runner: &mut Gd<StateTreeRunner>,
    dialogue: &mut Gd<DialogueRunner>,
    greet: PackedByteArray,
    shut: PackedByteArray,
) -> bool {
    dialogue.bind_mut().cancel_dialogue();
    let started = runner.bind_mut().start();
    let refused = !runner.bind_mut().restore_state(PackedByteArray::new());
    let kept = active(runner) == "Greet" && dialogue.bind().is_running();
    let mut held = check(
        "a_refused_restore_keeps_the_talk",
        started && refused && kept,
    );
    let restored = runner.bind_mut().restore_state(greet);
    let kept = active(runner) == "Greet" && dialogue.bind().is_running();
    held &= check("a_restore_onto_the_same_talk_keeps_it", restored && kept);
    let restored = runner.bind_mut().restore_state(shut.clone());
    let left = active(runner) == "Shut" && !dialogue.bind().is_running();
    held &= check("a_restore_ends_the_talk_it_leaves", restored && left);
    // The game puts its own conversation in place of the state's.
    runner.bind_mut().stop();
    let started = runner.bind_mut().start();
    dialogue.bind_mut().cancel_dialogue();
    let other = dialogue.bind_mut().start_dialogue("Gossip".into());
    let restored = runner.bind_mut().restore_state(shut);
    let kept = dialogue.bind().is_running();
    held & check(
        "a_restore_ends_no_other_talk",
        started && other && restored && kept,
    )
}
