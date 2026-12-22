//! The trade of the smith through the engine (8.7): the herbs spent after the offer is shown, a
//! potion that does not fit and a trade that goes through.

use super::{count, counter, made, make, name, yes};
use godot::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

const FAIR: &str = "A fair trade.";

fn units(bag: &mut Gd<Object>, item: &str) -> Option<i64> {
    count(&bag.call("count_of", &[name(item)]))
}

fn give(bag: &mut Gd<Object>, item: &str, amount: i64) -> bool {
    yes(&bag.call("add_item", &[name(item), amount.to_variant()]))
}

fn take(bag: &mut Gd<Object>, item: &str, amount: i64) -> bool {
    yes(&bag.call("take_items", &[name(item), amount.to_variant()]))
}

/// Opens the smith up to the answers.
fn offer(runner: &mut Gd<Object>) -> bool {
    if yes(&runner.call("is_running", &[])) {
        runner.call("cancel_dialogue", &[]);
    }
    runner.call("start_dialogue", &[name("Smith")]);
    yes(&runner.call("continue_dialogue", &[]))
        && yes(&runner.call("choice_enabled", &[1.to_variant()]))
}

/// What one choice of the trade did: whether it was taken, what the history gained, whether the
/// saved memory moved and whether the line of success was shown.
struct Chosen {
    taken: bool,
    remembered: Option<i64>,
    visited: bool,
    shown: bool,
}

fn choose(runner: &mut Gd<Object>, lines: &Rc<RefCell<Vec<String>>>) -> Chosen {
    let history = count(&runner.call("history_count", &[]));
    let memory = runner.call("save_memory", &[]).try_to::<PackedByteArray>();
    lines.borrow_mut().clear();
    let taken = yes(&runner.call("choose", &[1.to_variant()]));
    let after = count(&runner.call("history_count", &[]));
    let kept = runner.call("save_memory", &[]).try_to::<PackedByteArray>();
    let shown = lines.borrow().iter().any(|line| line == FAIR);
    Chosen {
        taken,
        remembered: after.zip(history).map(|(after, before)| after - before),
        visited: memory.ok() != kept.ok(),
        shown,
    }
}

pub(super) fn trade(owner: Gd<Node>) -> Vec<(&'static str, bool)> {
    made(trade_probe(owner), "smith_can_be_asked")
}

/// A bag and a runner of their own under the hero, so that nothing else is touched.
fn trade_probe(mut owner: Gd<Node>) -> Option<Vec<(&'static str, bool)>> {
    let mut stall = Node::new_alloc();
    owner.add_child(&stall);
    let mut goods = make("ItemBag")?;
    goods.set_name("Goods");
    stall.add_child(&goods);
    let mut ledger = make("QuestJournal")?;
    ledger.set_name("Ledger");
    ledger.set("bag", &NodePath::from("../Goods").to_variant());
    stall.add_child(&ledger);
    let mut seller = make("DialogueRunner")?;
    seller.set("bag", &NodePath::from("../Goods").to_variant());
    seller.set("journal", &NodePath::from("../Ledger").to_variant());
    stall.add_child(&seller);
    let mut runner = seller.upcast::<Object>();
    let mut bag = goods.upcast::<Object>();
    let lines = Rc::new(RefCell::new(Vec::new()));
    let heard = Rc::clone(&lines);
    let listener = Callable::from_fn("hear_line", move |args: &[&Variant]| {
        if let Some(line) = args.get(1) {
            heard.borrow_mut().push(line.to_string());
        }
    });
    runner.connect("line_shown", &listener);
    let (refusals, refused) = counter("hear_refusal");
    runner.connect("action_refused", &refused);
    let (changes, changed) = counter("hear_change");

    // The herbs are spent after the offer is on screen.
    give(&mut bag, "herb", 2);
    let open = offer(&mut runner);
    take(&mut bag, "herb", 2);
    bag.connect("items_changed", &changed);
    let spent = choose(&mut runner, &lines);
    let after_spent = (units(&mut bag, "herb"), units(&mut bag, "potion"));
    let ended = !yes(&runner.call("is_running", &[]));
    let told = (refusals.get(), changes.get());
    bag.disconnect("items_changed", &changed);

    // The potion does not fit: the bag is as heavy as it takes.
    give(&mut bag, "herb", 5);
    give(&mut bag, "ore", 11);
    let open_full = offer(&mut runner);
    bag.connect("items_changed", &changed);
    let full = choose(&mut runner, &lines);
    let after_full = (
        units(&mut bag, "herb"),
        units(&mut bag, "potion"),
        units(&mut bag, "ore"),
    );
    let told_full = (refusals.get(), changes.get());
    bag.disconnect("items_changed", &changed);

    // Two herbs and room: the trade is made once.
    take(&mut bag, "ore", 11);
    take(&mut bag, "herb", 3);
    let open_fair = offer(&mut runner);
    bag.connect("items_changed", &changed);
    let fair = choose(&mut runner, &lines);
    let after_fair = (units(&mut bag, "herb"), units(&mut bag, "potion"));
    let line = runner.call("current_line", &[]).to_string();
    let told_fair = (refusals.get(), changes.get());
    bag.disconnect("items_changed", &changed);
    runner.disconnect("line_shown", &listener);
    runner.disconnect("action_refused", &refused);
    stall.free();
    Some(vec![
        (
            "a_trade_whose_material_is_gone_takes_and_gives_nothing",
            open && !spent.taken && after_spent == (Some(0), Some(0)) && ended && told == (1, 0),
        ),
        (
            "a_trade_that_does_not_fit_takes_and_gives_nothing",
            open_full
                && !full.taken
                && after_full == (Some(5), Some(0), Some(11))
                && told_full == (2, 0),
        ),
        (
            "a_refused_trade_shows_and_records_no_success",
            !spent.shown && !spent.visited && !full.shown && !full.visited,
        ),
        (
            "a_trade_takes_two_and_gives_one_once",
            open_fair && fair.taken && after_fair == (Some(0), Some(1)) && told_fair == (2, 1),
        ),
        (
            "a_made_trade_is_shown_and_recorded",
            fair.shown
                && fair.visited
                && line == FAIR
                && full.remembered.map(|held| held + 1) == fair.remembered,
        ),
    ])
}
