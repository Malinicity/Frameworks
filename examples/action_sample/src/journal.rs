//! The hero's journal, used through the engine by name, as a compiled graph
//! uses it: what it offers, keeps back, counts, pays and remembers.

use godot::prelude::*;

fn count(answer: &Variant) -> Option<i64> {
    answer.try_to::<i64>().ok()
}

fn yes(answer: &Variant) -> bool {
    matches!(answer.try_to::<bool>(), Ok(true))
}

fn name(text: &str) -> Variant {
    StringName::from(text).to_variant()
}

const LOCKED: i64 = 0;
const AVAILABLE: i64 = 1;
const ACTIVE: i64 = 2;
const COMPLETED: i64 = 3;
const FAILED: i64 = 4;

/// What the journal does, in order, as receipts (name, holds). The bag is the
/// hero's, which the quests count from and pay into. The levels that follow the world, a tag and
/// an attribute, are changed where they live: in the hero's component, never in the journal.
pub fn journal(journal: Gd<Node>, bag: Gd<Node>, hero: Gd<Node>) -> Vec<(&'static str, bool)> {
    let mut hero = hero.upcast::<Object>();
    let mut journal = journal.upcast::<Object>();
    let mut bag = bag.upcast::<Object>();
    let mut ask = |method: &str, args: &[Variant]| journal.call(method, args);
    let offered = ask("quest_state", &[name("gather_herbs")]);
    let accepted = ask("accept_quest", &[name("gather_herbs")]);
    let early = ask("is_quest_ready", &[name("gather_herbs")]);
    let held = bag.call("add_item", &[name("herb"), 3.to_variant()]);
    let synced = ask("sync_items", &[]);
    let counted = ask("quest_progress", &[name("gather_herbs"), 0.to_variant()]);
    let done = ask("objective_done", &[name("gather_herbs"), 0.to_variant()]);
    let ready = ask("is_quest_ready", &[name("gather_herbs")]);
    let paid = ask("turn_in_quest", &[name("gather_herbs")]);
    let state = ask("quest_state", &[name("gather_herbs")]);
    let potions = bag.call("count_of", &[name("potion")]);
    let cannot = ask("abandon_quest", &[name("gather_herbs")]);
    let locked = ask("quest_state", &[name("blessed_trial")]);
    let early_accept = ask("accept_quest", &[name("blessed_trial")]);
    let refused = ask("set_level", &[name("blessed"), 1.to_variant()]);
    let itself = hero.to_variant();
    let blessed = hero.call(
        "apply_effect_to",
        &[itself, name("Blessing"), 1.0.to_variant()],
    );
    let level = ask("get_level", &[name("blessed")]);
    let unlocked = ask("quest_state", &[name("blessed_trial")]);
    let took = ask("accept_quest", &[name("blessed_trial")]);
    let barred = ask("set_level", &[name("mana"), 60.to_variant()]);
    let mana = hero.call("set_base_attribute", &[name("Mana"), 60.0.to_variant()]);
    let kept = ask("objective_done", &[name("blessed_trial"), 0.to_variant()]);
    // The blessing was only for the journal to read: the hero is left as it was.
    hero.call("remove_effect", &[name("Blessing")]);
    let patrol = ask("accept_quest", &[name("timed_patrol")]);
    let stay = ask("abandon_quest", &[name("timed_patrol")]);
    let hunting = ask("accept_quest", &[name("hunt_wolves")]);
    let fled = ask("hear_event", &[name("flee"), 1.to_variant()]);
    let lost = ask("quest_state", &[name("hunt_wolves")]);
    let failed = ask("count_in_state", &[FAILED.to_variant()]);
    let finished = ask("count_in_state", &[COMPLETED.to_variant()]);
    let open = ask("count_in_state", &[ACTIVE.to_variant()]);
    let record = ask("save_bytes", &[]);
    let wiped = ask(
        "load_bytes",
        &[PackedByteArray::from([9_u8, 9, 9]).to_variant()],
    );
    let restored = ask("load_bytes", std::slice::from_ref(&record));
    let after = ask("quest_state", &[name("hunt_wolves")]);
    vec![
        (
            "journal_offers_a_free_quest",
            count(&offered) == Some(AVAILABLE),
        ),
        ("journal_accepts_it", yes(&accepted) && !yes(&early)),
        (
            "journal_counts_what_the_bag_holds",
            yes(&held) && yes(&synced) && count(&counted) == Some(3) && yes(&done),
        ),
        ("journal_says_it_is_ready", yes(&ready)),
        (
            "journal_pays_the_turn_in",
            yes(&paid) && count(&state) == Some(COMPLETED) && count(&potions) == Some(2),
        ),
        ("journal_cannot_abandon_a_finished_quest", !yes(&cannot)),
        (
            "journal_locks_what_needs_more",
            count(&locked) == Some(LOCKED) && !yes(&early_accept),
        ),
        (
            "journal_unlocks_by_level",
            !yes(&refused)
                && yes(&blessed)
                && count(&level) == Some(1)
                && count(&unlocked) == Some(AVAILABLE),
        ),
        (
            "journal_keeps_a_level_reached",
            yes(&took) && !yes(&barred) && yes(&mana) && yes(&kept),
        ),
        (
            "journal_forbids_abandoning_a_timed_quest",
            yes(&patrol) && !yes(&stay),
        ),
        (
            "journal_fails_on_an_event",
            yes(&hunting)
                && yes(&fled)
                && count(&lost) == Some(FAILED)
                && count(&failed).is_some_and(|n| n >= 1),
        ),
        (
            "journal_counts_quests_by_state",
            count(&finished) == Some(1) && count(&open) == Some(2),
        ),
        ("journal_refuses_a_foreign_record", !yes(&wiped)),
        (
            "journal_restores_its_record",
            yes(&restored)
                && count(&after) == Some(FAILED)
                && record
                    .try_to::<PackedByteArray>()
                    .is_ok_and(|bytes| !bytes.is_empty()),
        ),
    ]
}
