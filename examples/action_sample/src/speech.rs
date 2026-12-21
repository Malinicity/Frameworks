//! The smith of the document, spoken to through the engine by name, as a
//! compiled graph speaks to any conversation.

use godot::prelude::*;

fn said(line: &Variant, text: &str) -> bool {
    line.try_to::<GString>().is_ok_and(|line| line == text)
}

/// Whether the line on screen holds one mark: a pause of half a second after 15 characters.
fn paused(marks: &Variant) -> bool {
    let Ok(marks) = marks.try_to::<Array<VarDictionary>>() else {
        return false;
    };
    let Some(mark) = marks.get(0) else {
        return false;
    };
    let said = |key: &str| mark.get(key).map(|held| held.to_string());
    marks.len() == 1
        && said("at").as_deref() == Some("15")
        && said("kind").as_deref() == Some("pause")
        && said("value").as_deref() == Some("0.5")
}

fn yes(answer: &Variant) -> bool {
    matches!(answer.try_to::<bool>(), Ok(true))
}

/// What the smith says and offers, in order, as receipts (name, holds).
pub fn smith(runner: Gd<Node>) -> Vec<(&'static str, bool)> {
    let mut runner = runner.upcast::<Object>();
    let started = runner.call("start_dialogue", &[StringName::from("Smith").to_variant()]);
    let welcome = runner.call("current_line", &[]);
    let menu = runner.call("continue_dialogue", &[]);
    let count = runner.call("choice_count", &[]);
    let open = runner.call("choice_enabled", &[0.to_variant()]);
    let trade = runner.call("choice_text", &[1.to_variant()]);
    let short = runner.call("choice_enabled", &[1.to_variant()]);
    let refused = runner.call("choose", &[1.to_variant()]);
    let still = runner.call("choice_count", &[]);
    let chose = runner.call("choose", &[2.to_variant()]);
    let wolves = runner.call("current_line", &[]);
    let over = runner.call("continue_dialogue", &[]);
    let running = runner.call("is_running", &[]);
    let again = runner.call("start_dialogue", &[StringName::from("Smith").to_variant()]);
    runner.call("cancel_dialogue", &[]);
    let cancelled = runner.call("is_running", &[]);
    vec![
        ("talk_started", yes(&started)),
        (
            "talk_welcome_is_the_documents",
            said(&welcome, "Welcome to the forge."),
        ),
        ("talk_menu_shown", yes(&menu)),
        (
            "talk_offers_the_five_answers",
            matches!(count.try_to::<i64>(), Ok(5)),
        ),
        ("talk_keeps_free_answers_open", yes(&open)),
        ("talk_names_the_trade", said(&trade, "You need two herbs.")),
        ("talk_grays_what_cannot_be_taken", !yes(&short)),
        ("talk_refuses_a_grayed_answer", !yes(&refused)),
        (
            "talk_keeps_the_menu_after_a_refusal",
            matches!(still.try_to::<i64>(), Ok(5)),
        ),
        ("talk_choice_taken", yes(&chose)),
        (
            "talk_follows_the_link",
            said(&wolves, "Wolves hunt at night."),
        ),
        ("talk_goes_on", yes(&over)),
        ("talk_ends", !yes(&running)),
        ("talk_restarts", yes(&again)),
        ("talk_can_be_cancelled", !yes(&cancelled)),
    ]
}

/// The greeter asks a name and counts the visits for good: a second
/// conversation, with another name, still knows the first happened.
pub fn greeter(runner: Gd<Node>) -> Vec<(&'static str, bool)> {
    let mut runner = runner.upcast::<Object>();
    let name = || StringName::from("Greeter").to_variant();
    let started = runner.call("start_dialogue", &[name()]);
    let asked = runner.call("current_line", &[]);
    let waits = runner.call("continue_dialogue", &[]);
    let typed = runner.call("submit_text", &[GString::from("Ada").to_variant()]);
    let pausing = runner.call("current_line", &[]);
    let resumed = runner.call("continue_dialogue", &[]);
    let first = runner.call("current_line", &[]);
    let marks = runner.call("line_cues", &[]);
    runner.call("continue_dialogue", &[]);
    let called = runner.call("current_line", &[]);
    let leaves = runner.call("continue_dialogue", &[]);
    let held = runner.call("continue_dialogue", &[]);
    let other = runner.call("hear_event", &[8_i64.to_variant()]);
    let still = runner.call("is_running", &[]);
    let heard = runner.call("hear_event", &[7_i64.to_variant()]);
    let over = runner.call("is_running", &[]);
    runner.call("start_dialogue", &[name()]);
    runner.call("continue_dialogue", &[]);
    runner.call("submit_text", &[GString::from("Bo").to_variant()]);
    runner.call("continue_dialogue", &[]);
    let second = runner.call("current_line", &[]);
    runner.call("cancel_dialogue", &[]);
    vec![
        ("greeter_started", yes(&started)),
        ("greeter_asks_a_name", said(&asked, "What is your name?")),
        ("greeter_waits_for_the_name", yes(&waits)),
        ("greeter_takes_the_name", yes(&typed)),
        ("greeter_pauses_before_the_line", said(&pausing, "")),
        ("greeter_goes_on_after_the_wait", yes(&resumed)),
        (
            "greeter_shows_name_and_first_visit",
            said(&first, "Well met, Ada. Visit 1."),
        ),
        ("greeter_line_asks_for_a_pause", paused(&marks)),
        (
            "greeter_calls_another_dialogue",
            said(&called, "Safe travels."),
        ),
        (
            "greeter_waits_for_the_event_only",
            !yes(&held) && !yes(&other) && yes(&still),
        ),
        ("greeter_hears_the_event", yes(&leaves) && yes(&heard)),
        ("greeter_ends", !yes(&over)),
        (
            "greeter_remembers_the_visits_for_good",
            said(&second, "Well met, Bo. Visit 2."),
        ),
    ]
}
