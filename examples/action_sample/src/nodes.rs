//! The members of the nodes that nothing else in the sample reaches: the
//! component's own calls and the signals they raise, the cue nodes, the
//! reticles, the overlay, and what the dialogue runner keeps and saves.

use crate::listen::Ears;
use crate::rules::FLASH;
use gas_core::signals::CueParams;
use gas_godot::{
    AbilitySystemComponent, CueArgs, CueEffectSet, CueNotify, GasOverlay, TargetReticle2D,
    TargetReticle3D, bind_cue, pooled_count, with_world,
};
use godot::classes::{Node, PackedScene, SceneTree};
use godot::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

fn yes(answer: &Variant) -> bool {
    matches!(answer.try_to::<bool>(), Ok(true))
}

fn number(answer: &Variant) -> f64 {
    let Ok(held) = answer.try_to::<f64>() else {
        return f64::NAN;
    };
    held
}

fn whole(answer: &Variant) -> i64 {
    let Ok(held) = answer.try_to::<i64>() else {
        return -1;
    };
    held
}

fn name(text: &str) -> Variant {
    StringName::from(text).to_variant()
}

/// One raise of `signal` on `object`, counted.
fn counted(object: &Gd<impl Inherits<Object>>, signal: &str) -> Rc<Cell<u32>> {
    let times = Rc::new(Cell::new(0));
    let held = Rc::clone(&times);
    let call = Callable::from_fn(signal.to_string(), move |_: &[&Variant]| {
        held.set(held.get() + 1);
    });
    object.clone().upcast::<Object>().connect(signal, &call);
    times
}

/// The component called by name, the way a graph calls it, and the signals
/// those calls raise.
pub fn component(hero: Gd<Node>, foe: Gd<Node>, ears: &Ears) -> Vec<(&'static str, bool)> {
    let (mut hero, mut foe) = (hero.upcast::<Object>(), foe.upcast::<Object>());
    let before = |signal: &str| ears.count(signal);
    let (tags, removed, applied) = (
        before("tag_added"),
        before("tag_removed"),
        before("effect_applied_to_target"),
    );
    let set = hero.call("set_base_attribute", &[name("Mana"), 50.0.to_variant()]);
    let mana = hero.call("get_base_attribute", &[name("Mana")]);
    let granted = hero.call("grant_ability", &[name("Mend")]);
    let before = number(&hero.call("get_base_attribute", &[name("Health")]));
    let mended = hero.call("try_activate_ability", &[name("Mend")]);
    let health = hero.call("get_base_attribute", &[name("Health")]);
    hero.call("set_base_attribute", &[name("Mana"), 0.0.to_variant()]);
    let dry = hero.call("try_activate_ability", &[name("Mend")]);
    let at = foe.clone();
    let me = hero.clone();
    let poisoned = hero.call(
        "apply_effect_to",
        &[at.to_variant(), name("Poison"), 1.0.to_variant()],
    );
    let sick = foe.call("has_effect", &[name("Poison")]);
    let marked = foe.call("tag_count", &[name("State.Poisoned")]);
    let cured = foe.call("remove_effect", &[name("Poison")]);
    let clean = foe.call("tag_count", &[name("State.Poisoned")]);
    let blessed = hero.call(
        "apply_effect_to",
        &[me.to_variant(), name("Blessing"), 1.0.to_variant()],
    );
    let blessing = hero.call("has_effect", &[name("Blessing")]);
    let lifted = hero.call("remove_effect", &[name("Blessing")]);
    let cancelled = hero.call("cancel_all_abilities", &[]);
    let dropped = hero.call("remove_ability", &[name("Mend")]);
    let gone = hero.call("try_activate_ability", &[name("Mend")]);
    let cue = hero.call("execute_gameplay_cue", &[name("Cue.Strike.Impact")]);
    vec![
        (
            "component_sets_a_base_attribute",
            yes(&set) && number(&mana) == 50.0,
        ),
        ("component_grants_an_ability_by_name", yes(&granted)),
        ("component_activates_it_and_pays", yes(&mended)),
        (
            "component_ability_healed_the_hero",
            number(&health) == before + 30.0,
        ),
        ("component_refuses_without_mana", !yes(&dry)),
        (
            "component_applies_an_effect_to_another",
            yes(&poisoned) && yes(&sick),
        ),
        (
            "component_counts_the_tag_an_effect_gives",
            whole(&marked) == 1,
        ),
        (
            "component_removes_an_effect_by_name",
            whole(&cured) == 1 && whole(&clean) == 0,
        ),
        (
            "component_blesses_itself_and_lifts_it",
            yes(&blessed) && yes(&blessing) && whole(&lifted) >= 1,
        ),
        (
            "component_cancels_and_drops_an_ability",
            yes(&cancelled) && yes(&dropped) && !yes(&gone),
        ),
        ("component_plays_a_cue_by_tag", yes(&cue)),
        (
            "component_raised_ability_activated",
            ears.count("ability_activated") >= 1,
        ),
        (
            "component_raised_activation_failed_with_its_tag",
            ears.count("ability_activation_failed") >= 1
                && ears.count("ability_activation_failed_with_tag") >= 1,
        ),
        (
            "component_raised_the_tag_signals",
            ears.count("tag_added") > tags && ears.count("tag_removed") > removed,
        ),
        (
            "component_raised_the_family_signals",
            ears.count("tag_count_changed") >= 1
                && ears.count("tag_or_child_count_changed") >= 1
                && ears.count("tag_or_child_presence_changed") >= 1,
        ),
        (
            "component_raised_the_effect_signals",
            ears.count("effect_applied_to_target") > applied
                && ears.count("effect_received") >= 1
                && ears.count("active_effect_added") >= 1
                && ears.count("active_effect_removed") >= 1,
        ),
        (
            "component_raised_executed_and_finished",
            ears.count("gameplay_effect_executed") >= 1
                && ears.count("gameplay_effect_application_finished") >= 1,
        ),
        (
            "component_raised_the_event",
            ears.count("gameplay_event_received") >= 1,
        ),
        (
            "component_raised_when_an_ability_ends",
            ears.count("ability_runtime_ended") >= 1,
        ),
        (
            "component_raised_removal_finished",
            ears.count("gameplay_effect_removal_finished") >= 1,
        ),
        ("component_raised_the_cue", ears.count("cue_executed") >= 1),
    ]
}

/// Listens to every cue node the game makes from now on, keeping what each of its plays
/// marked, in order.
fn marks_of(tree: &Gd<SceneTree>) -> (Rc<RefCell<Vec<String>>>, Callable) {
    let marks: Rc<RefCell<Vec<String>>> = Rc::default();
    let held = Rc::clone(&marks);
    let listener = Callable::from_fn("hear_cue_node", move |args: &[&Variant]| {
        let Some(Ok(cue)) = args.first().map(|node| node.try_to::<Gd<CueNotify>>()) else {
            return;
        };
        let held = Rc::clone(&held);
        let hear = Callable::from_fn("hear_mark", move |args: &[&Variant]| {
            if let Some(mark) = args.first() {
                held.borrow_mut().push(mark.stringify().to_string());
            }
        });
        cue.upcast::<Object>().connect("haptics_requested", &hear);
    });
    tree.clone()
        .upcast::<Object>()
        .connect("node_added", &listener);
    (marks, listener)
}

/// A cue of the game told by the world to a scene of the game, once and as a lasting one. Each
/// entry plays a set that leaves its own mark; `while_active` plays none. A graph replaces a
/// hook with a method on the child `CueHooks`, which `builder/tests/cue_hooks.rs` runs.
pub fn produced(hero: Gd<Node>) -> Vec<(&'static str, bool)> {
    let tree = hero.get_tree();
    let mut notify = CueNotify::new_alloc();
    for (slot, mark) in [
        ("burst", "burst"),
        ("on_application", "applied"),
        ("looping", "looping"),
        ("on_removal", "removed"),
    ] {
        let mut set = CueEffectSet::new_gd();
        set.set("haptics", &name(mark));
        notify.set(slot, &set.to_variant());
    }
    let mut scene = PackedScene::new_gd();
    let packed = scene.pack(&notify);
    notify.free();
    let bound = packed == godot::global::Error::OK && bind_cue(FLASH, &scene);
    let (marks, listener) = marks_of(&tree);
    let taken = || std::mem::take(&mut *marks.borrow_mut()).join(" ");
    let entity = hero
        .clone()
        .try_cast::<AbilitySystemComponent>()
        .ok()
        .and_then(|component| component.bind().entity());
    let mut object = hero.upcast::<Object>();
    let played = yes(&object.call("execute_gameplay_cue", &[name(FLASH)]));
    let once = taken();
    let free_before = pooled_count(FLASH);
    let handle = entity.and_then(|entity| {
        let added = with_world(|world| {
            let tag = world.table().find(FLASH)?;
            world.add_cue(entity, CueParams::new(tag))
        });
        added.ok().flatten().map(|handle| (entity, handle))
    });
    let started = taken();
    let removed = handle.is_some_and(|(entity, handle)| {
        with_world(|world| world.remove_cue(entity, handle)).is_ok_and(|done| done)
    });
    let ended = taken();
    tree.upcast::<Object>().disconnect("node_added", &listener);
    vec![
        (
            "cue_told_once_plays_only_its_burst",
            bound && played && once == "burst",
        ),
        (
            "lasting_cue_starts_with_its_two_sets",
            started == "applied looping",
        ),
        (
            "lasting_cue_ends_with_its_removal_set",
            removed && ended == "removed",
        ),
        (
            "lasting_cue_node_goes_back_to_the_pool",
            pooled_count(FLASH) == free_before + 1,
        ),
    ]
}

/// A cue node played and finished, a reticle drawn again, the overlay asked
/// for a list: nodes made here and freed here.
pub fn presentation(ears: &Ears) -> Vec<(&'static str, bool)> {
    let mut notify = CueNotify::new_alloc();
    notify.set("auto_destroy", &false.to_variant());
    notify.set("gameplay_cue_tag", &name("Cue.Strike.Impact"));
    let mut shake = CueEffectSet::new_gd();
    shake.set("camera_shake", &name("shake"));
    shake.set("haptics", &name("rumble"));
    notify.set("burst", &shake.to_variant());
    let (finished, shaken, buzzed) = (
        counted(&notify, "cue_finished"),
        counted(&notify, "camera_shake_requested"),
        counted(&notify, "haptics_requested"),
    );
    for signal in [
        "cue_finished",
        "camera_shake_requested",
        "haptics_requested",
    ] {
        ears.follow(&notify.clone().upcast(), signal);
    }
    let mut args = CueArgs::new_gd();
    args.set("cue_tag", &name("Cue.Strike.Impact"));
    let mut cue = notify.clone().upcast::<Object>();
    cue.call("execute_cue", &[args.to_variant()]);
    cue.call("finish_cue", &[]);
    cue.call("begin_persistent", &[args.to_variant()]);
    cue.call("end_persistent", &[args.to_variant()]);
    let played = finished.get();
    let shaken_before = shaken.get();
    {
        let mut hooks = notify.bind_mut();
        hooks.executed(args.clone());
        hooks.play_cue(args.clone());
        hooks.on_active(args.clone());
        hooks.while_active(args.clone());
        hooks.on_removed(args.clone());
    }
    for playback in 0..=8_i64 {
        cue.call("auto_destroy_elapsed", &[playback.to_variant()]);
    }
    let timed = finished.get() - played;
    let flat = TargetReticle2D::new_alloc();
    let solid = TargetReticle3D::new_alloc();
    let (drawn_flat, drawn_solid) = (counted(&flat, "redrawn"), counted(&solid, "redrawn"));
    ears.follow(&flat.clone().upcast(), "redrawn");
    ears.follow(&solid.clone().upcast(), "redrawn");
    for reticle in [
        flat.clone().upcast::<Object>(),
        solid.clone().upcast::<Object>(),
    ] {
        let mut reticle = reticle;
        reticle.call("set_valid", &[false.to_variant()]);
        reticle.call("face_source", &[true.to_variant()]);
        reticle.call("set_radius", &[2.5.to_variant()]);
    }
    let overlay = GasOverlay::new_alloc();
    let listed = overlay
        .clone()
        .upcast::<Object>()
        .call("run_command", &[GString::from("gas.list").to_variant()]);
    let said = listed
        .try_to::<GString>()
        .is_ok_and(|line| !line.is_empty());
    let report = vec![
        ("cue_node_finishes_after_playing", played == 2),
        ("cue_timer_ends_only_its_own_playback", timed == 1),
        ("cue_hooks_play_their_sets", shaken.get() > shaken_before),
        ("cue_node_asks_for_a_camera_shake", shaken.get() >= 1),
        ("cue_node_asks_for_haptics", buzzed.get() >= 1),
        (
            "reticles_redraw_on_each_change",
            drawn_flat.get() == 3 && drawn_solid.get() == 3,
        ),
        ("overlay_answers_a_console_line", said),
    ];
    notify.free();
    flat.free();
    solid.free();
    overlay.free();
    report
}

/// What the dialogue runner keeps for a session and for good, saved and
/// loaded back, and what it knows of the conversation that ran.
pub fn memory(talk: Gd<Node>, bag: Gd<Node>) -> Vec<(&'static str, bool)> {
    let (mut talk, mut bag) = (talk.upcast::<Object>(), bag.upcast::<Object>());
    talk.call("start_dialogue", &[name("Greeter")]);
    let own = talk.call("set_session_int", &[7.to_variant(), 7.to_variant()]);
    let own_held = talk.call("get_session_int", &[7.to_variant()]);
    let saved = talk.call("set_saved_int", &[0.to_variant(), 9.to_variant()]);
    let for_good = talk.call("get_saved_int", &[0.to_variant()]);
    let memory = talk.call("save_memory", &[]);
    let session = talk.call("save_session", &[]);
    talk.call("set_saved_int", &[0.to_variant(), 1.to_variant()]);
    talk.call("set_session_int", &[7.to_variant(), 1.to_variant()]);
    let loaded = talk.call("load_memory", std::slice::from_ref(&memory));
    let resumed = talk.call("load_session", std::slice::from_ref(&session));
    let back = talk.call("get_saved_int", &[0.to_variant()]);
    let own_back = talk.call("get_session_int", &[7.to_variant()]);
    talk.call("cancel_dialogue", &[]);
    let visited =
        (0..24).any(|state| yes(&talk.call("has_visited", &[name("Smith"), state.to_variant()])));
    let never = talk.call("has_visited", &[name("Smith"), 999.to_variant()]);
    let history = talk.call("history_count", &[]);
    talk.call("start_dialogue", &[name("Smith")]);
    let speaker = talk.call("current_speaker", &[]);
    talk.call("cancel_dialogue", &[]);
    let nobody = talk.call("current_speaker", &[]);
    let total = bag.call("item_total", &[]);
    let kinds: i64 = ["herb", "ore", "potion", "sword", "staff"]
        .into_iter()
        .map(|key| whole(&bag.call("count_of", &[name(key)])))
        .sum();
    vec![
        (
            "memory_keeps_a_session_number",
            yes(&own) && whole(&own_held) == 7 && whole(&own_back) == 7,
        ),
        (
            "memory_keeps_a_number_for_good",
            yes(&saved) && whole(&for_good) == 9,
        ),
        (
            "memory_saves_bytes",
            !memory
                .try_to::<PackedByteArray>()
                .is_ok_and(|bytes| bytes.is_empty()),
        ),
        (
            "memory_loads_what_was_saved",
            yes(&loaded) && yes(&resumed) && whole(&back) == 9,
        ),
        ("memory_knows_a_visited_state", visited && !yes(&never)),
        ("memory_counts_the_history", whole(&history) > 0),
        (
            "runner_names_the_speaker_of_the_line",
            whole(&speaker) == 1 && whole(&nobody) == -1,
        ),
        (
            "bag_totals_its_items",
            whole(&total) >= 1 && kinds >= whole(&total),
        ),
    ]
}

/// An answer whose action the system refuses: the smith heals through an
/// ability the hero no longer has.
pub fn refusal(talk: Gd<Node>, hero: Gd<Node>, ears: &Ears) -> Vec<(&'static str, bool)> {
    let (mut talk, mut hero) = (talk.upcast::<Object>(), hero.upcast::<Object>());
    let (menus, refused) = (ears.count("choices_shown"), ears.count("action_refused"));
    hero.call("set_base_attribute", &[name("Mana"), 50.0.to_variant()]);
    talk.call("start_dialogue", &[name("Smith")]);
    talk.call("continue_dialogue", &[]);
    let open = talk.call("choice_enabled", &[2.to_variant()]);
    if yes(&open) {
        talk.call("choose", &[2.to_variant()]);
    }
    talk.call("cancel_dialogue", &[]);
    vec![
        (
            "talk_raised_choices_shown",
            ears.count("choices_shown") > menus,
        ),
        (
            "talk_raised_action_refused",
            ears.count("action_refused") > refused,
        ),
    ]
}
