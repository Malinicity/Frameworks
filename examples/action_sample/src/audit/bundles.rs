//! Several items exchanged at once through the engine: all of them or none, told once. The codes
//! are those of `ItemBag::exchange_bundle`. A name the content does not declare is reported as an
//! error, so it is not asked here, where an error fails the run.

use super::{count, counter, made, make, name, yes};
use godot::prelude::*;
use std::cell::Cell;
use std::rc::Rc;

const SUCCESS: i64 = 0;
const NOT_READY: i64 = 1;
const MISMATCHED: i64 = 2;
const EMPTY: i64 = 3;
const TOO_MANY: i64 = 4;
const BAD_COUNT: i64 = 5;
const TOO_HEAVY: i64 = 11;
const NOT_ENOUGH: i64 = 14;

type Lines<'a> = &'a [(&'a str, i64)];

fn side(lines: Lines<'_>) -> [Variant; 2] {
    let mut names = PackedStringArray::new();
    let mut counts = PackedInt64Array::new();
    for (item, amount) in lines {
        names.push(*item);
        counts.push(*amount);
    }
    [names.to_variant(), counts.to_variant()]
}

fn ask(bag: &mut Gd<Object>, method: &str, take: Lines<'_>, give: Lines<'_>) -> Option<i64> {
    let ([take, taken], [give, given]) = (side(take), side(give));
    count(&bag.call(method, &[take, taken, give, given]))
}

fn preview(bag: &mut Gd<Object>, take: Lines<'_>, give: Lines<'_>) -> Option<i64> {
    ask(bag, "can_exchange_bundle", take, give)
}

fn exchange(bag: &mut Gd<Object>, take: Lines<'_>, give: Lines<'_>) -> Option<i64> {
    ask(bag, "exchange_bundle", take, give)
}

fn units(bag: &mut Gd<Object>, item: &str) -> i64 {
    count(&bag.call("count_of", &[name(item)])).map_or(-1, i64::from)
}

fn give(bag: &mut Gd<Object>, item: &str, amount: i64) -> bool {
    yes(&bag.call("add_item", &[name(item), amount.to_variant()]))
}

fn record(bag: &mut Gd<Object>) -> Option<PackedByteArray> {
    bag.call("save_bytes", &[]).try_to::<PackedByteArray>().ok()
}

pub(super) fn bundles(owner: Gd<Node>) -> Vec<(&'static str, bool)> {
    made(bundles_probe(owner), "bundles_can_be_asked")
}

/// A bag of its own under the hero, so that nothing else is touched.
fn bundles_probe(mut owner: Gd<Node>) -> Option<Vec<(&'static str, bool)>> {
    let mut stall = Node::new_alloc();
    owner.add_child(&stall);
    let mut goods = make("ItemBag")?;
    stall.add_child(&goods);
    let mut bag = goods.clone().upcast::<Object>();
    give(&mut bag, "herb", 5);
    give(&mut bag, "ore", 2);
    give(&mut bag, "potion", 1);
    let (changes, changed) = counter("hear_bundle");
    bag.connect("items_changed", &changed);
    let mut receipts = refusals(&mut bag, &changes);
    receipts.extend(commits(&mut bag, &changes));
    receipts.extend(listened(&mut bag, &changed));
    goods = make("ItemBag")?;
    let mut idle = goods.clone().upcast::<Object>();
    receipts.push((
        "a_bag_that_is_not_ready_answers_so",
        preview(&mut idle, &[("herb", 1)], &[]) == Some(NOT_READY),
    ));
    goods.free();
    stall.free();
    Some(receipts)
}

/// What is refused: the bag keeps every byte and nobody is told. It starts with five herbs, two
/// ores and a potion.
fn refusals(bag: &mut Gd<Object>, changes: &Cell<u32>) -> Vec<(&'static str, bool)> {
    const TAKE: Lines<'static> = &[("herb", 3), ("ore", 2), ("potion", 1)];
    const GIVE: Lines<'static> = &[("sword", 1), ("staff", 1)];
    let before = record(bag);
    let twice = [preview(bag, TAKE, GIVE), preview(bag, TAKE, GIVE)];
    let previewed = record(bag) == before && changes.get() == 0;
    let done = exchange(bag, TAKE, GIVE);
    let traded = (
        units(bag, "herb"),
        units(bag, "ore"),
        units(bag, "potion"),
        units(bag, "sword"),
        units(bag, "staff"),
    );
    let told = changes.get();
    let kept = record(bag);
    let lacking = exchange(bag, &[("herb", 2), ("ore", 1)], &[("potion", 1)]);
    let heavy = exchange(bag, &[("herb", 1)], &[("ore", 1), ("sword", 1)]);
    let uneven = count(&{
        let ([names, _], [_, counts]) = (side(&[("herb", 1), ("ore", 1)]), side(&[("herb", 1)]));
        let [give, given] = side(&[]);
        bag.call("exchange_bundle", &[names, counts, give, given])
    });
    let wrong: Vec<Option<i64>> = [0, -1, i64::from(u32::MAX) + 1]
        .into_iter()
        .map(|amount| exchange(bag, &[("herb", amount)], &[]))
        .collect();
    let empty = exchange(bag, &[], &[]);
    let long = [("herb", 1); 65];
    let many = exchange(bag, &long, &[]);
    let untouched = record(bag) == kept && changes.get() == told;
    vec![
        (
            "a_bundle_is_previewed_without_a_change",
            twice == [Some(SUCCESS), Some(SUCCESS)] && previewed,
        ),
        (
            "a_bundle_takes_and_gives_whole_and_tells_once",
            done == Some(SUCCESS) && traded == (2, 0, 0, 1, 1) && told == 1,
        ),
        (
            "a_bundle_short_of_one_material_is_refused",
            lacking == Some(NOT_ENOUGH),
        ),
        (
            "a_bundle_whose_second_product_is_too_heavy_is_refused",
            heavy == Some(TOO_HEAVY),
        ),
        (
            "names_without_their_counts_are_refused",
            uneven == Some(MISMATCHED),
        ),
        (
            "a_count_the_core_cannot_hold_is_refused",
            wrong.iter().all(|status| *status == Some(BAD_COUNT)),
        ),
        ("an_empty_bundle_is_refused", empty == Some(EMPTY)),
        (
            "a_bundle_of_too_many_lines_is_refused",
            many == Some(TOO_MANY),
        ),
        ("what_is_refused_changes_and_tells_nothing", untouched),
    ]
}

/// What goes through: one side alone, lines of the same item, room made by what is taken and a
/// preview that no longer holds. It starts with two herbs, a sword and a staff.
fn commits(bag: &mut Gd<Object>, changes: &Cell<u32>) -> Vec<(&'static str, bool)> {
    let told = changes.get();
    let out = exchange(bag, &[("herb", 1)], &[]);
    let back = exchange(bag, &[], &[("herb", 1)]);
    let alone = out == Some(SUCCESS) && back == Some(SUCCESS) && changes.get() == told + 2;
    let both = exchange(bag, &[("herb", 1), ("herb", 1)], &[]);
    let emptied = units(bag, "herb");
    exchange(bag, &[], &[("herb", 1), ("herb", 1)]);
    let kept = record(bag);
    let short = exchange(bag, &[("herb", 2), ("herb", 1)], &[]);
    let summed =
        both == Some(SUCCESS) && emptied == 0 && short == Some(NOT_ENOUGH) && record(bag) == kept;
    // Six thousand of mass is all the bag takes: what leaves makes room for what arrives.
    let filled = exchange(bag, &[], &[("ore", 1), ("herb", 3)]);
    let room = exchange(bag, &[("sword", 1)], &[("ore", 7)]);
    let freed = filled == Some(SUCCESS)
        && room == Some(SUCCESS)
        && (units(bag, "ore"), units(bag, "sword"), units(bag, "herb")) == (8, 0, 5);
    let fits = preview(bag, &[("herb", 5)], &[("potion", 1)]);
    bag.call("take_items", &[name("herb"), 1.to_variant()]);
    let kept = record(bag);
    let late = exchange(bag, &[("herb", 5)], &[("potion", 1)]);
    let rechecked = fits == Some(SUCCESS) && late == Some(NOT_ENOUGH) && record(bag) == kept;
    vec![
        ("one_side_of_a_bundle_may_be_empty", alone),
        ("lines_of_one_item_are_taken_together", summed),
        ("what_a_bundle_takes_makes_room_for_what_it_gives", freed),
        ("a_commit_checks_again_what_was_previewed", rechecked),
    ]
}

/// A listener of the change reads the bag whole, with no borrow held.
fn listened(bag: &mut Gd<Object>, counted: &Callable) -> Vec<(&'static str, bool)> {
    bag.disconnect("items_changed", counted);
    let seen = Rc::new(Cell::new((-1_i64, -1_i64)));
    let heard = Rc::clone(&seen);
    let mut read = bag.clone();
    let listener = Callable::from_fn("read_bundle", move |_| {
        heard.set((units(&mut read, "herb"), units(&mut read, "potion")));
    });
    bag.connect("items_changed", &listener);
    let done = exchange(bag, &[("herb", 4)], &[("potion", 2)]);
    bag.disconnect("items_changed", &listener);
    vec![(
        "a_listener_of_a_bundle_reads_it_whole",
        done == Some(SUCCESS) && seen.get() == (0, 2),
    )]
}
