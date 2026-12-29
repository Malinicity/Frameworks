//! What is bought, sold, crafted, refused and freed.

use super::{Bag, Log, MAX, World, check, code, items, revisions};
use gas_godot::{library, with_world};
use godot::prelude::*;
use rpg_godot::{ItemBag, Trade, TradeLine, trade};
use std::rc::Rc;

pub(super) fn buying(world: &World) -> Option<()> {
    let bags = [world.bag.clone(), world.shop.clone()];
    world.reset(100);
    world.put(&world.shop, "potion", 5);
    world.log.borrow_mut().clear();
    let buy = [world.moved(&world.shop, 1, "potion", 2, 0)?];
    let answer = world.run(&bags, &revisions(&bags), &buy, -5);
    let told = world.told();
    let expected = "gold 100>95[potionx2][potionx3] bag(95) shop(95)";
    check("buy", answer == 0 && told == expected, &told);

    let again = [world.moved(&world.shop, 1, "potion", 1, 0)?];
    world.refuses("funds", 22, &bags, &again, -96);
    let beyond = [world.moved(&world.shop, 1, "potion", 4, 0)?];
    world.refuses("stock", 14, &bags, &beyond, -1);
    let missing = [world.take("herb", 1)?, world.give(0, "potion", 1)?];
    world.refuses("materials missing", 14, &bags, &missing, -1);

    world.reset(100);
    for _ in 0..4 {
        world.put(&world.bag, "sword", 1);
    }
    world.put(&world.shop, "sword", 1);
    let buy = [world.moved(&world.shop, 1, "sword", 1, 0)?];
    world.refuses("full bag", 12, &bags, &buy, -1);
    world.reset(100);
    let deposit_into = [world.bag.clone(), world.stash.clone()];
    for _ in 0..12 {
        world.put(&world.stash, "sword", 1);
    }
    world.put(&world.bag, "sword", 1);
    let deposit = [world.moved(&world.bag, 0, "sword", 1, 1)?];
    world.refuses("full stash", 9, &deposit_into, &deposit, 0);
    // The first line fits on the copies and the second does not.
    let half = [world.give(1, "potion", 1)?, world.give(0, "potion", 20)?];
    world.refuses("half done", 9, &deposit_into, &half, -1);
    Some(())
}

pub(super) fn balances(world: &World) -> Option<()> {
    let bags = [world.bag.clone()];
    world.reset(MAX - 1);
    world.put(&world.bag, "sword", 1);
    let sell = [TradeLine::Move {
        from: 0,
        item: world
            .bag
            .bind()
            .stack_id(world.bag.bind().item_index_at(0))?,
        count: 1,
        into: None,
    }];
    world.refuses("overflow", 23, &bags, &sell, 5);
    let answer = world.run(&bags, &[], &sell, 1);
    let saw = [
        answer.to_string(),
        world.gold().to_string(),
        items(&world.bag),
    ]
    .join(" ");
    check("largest", answer == 0 && world.gold() == MAX, &saw);

    world.reset(1_000_000_000_000);
    let answer = world.run(&bags, &[], &[], -1);
    let told = world.told();
    let right =
        world.gold() == 999_999_999_999 && told.starts_with("gold 1000000000000>999999999999");
    check("one coin of many", answer == 0 && right, &told);

    for (case, name, wanted) in [("not whole", "Odd", 21), ("limited", "Capped", 24)] {
        let attribute = library()?.attribute_id(name)?;
        let before = world.snapshot();
        let answer = code(trade(&Trade {
            owner: &world.owner,
            bags: &bags,
            revisions: &[],
            lines: &[world.give(0, "potion", 1)?],
            price: Some((attribute, 15)),
        }));
        let told = world.told();
        let held = answer == wanted && before == world.snapshot() && told.is_empty();
        check(case, held, &[answer.to_string(), told].join(" "));
    }
    Some(())
}

pub(super) fn crafting(world: &World) -> Option<()> {
    let bags = [world.bag.clone(), world.stash.clone()];
    world.reset(100);
    world.put(&world.bag, "herb", 2);
    world.put(&world.stash, "herb", 4);
    world.log.borrow_mut().clear();
    let craft = [world.take("herb", 5)?, world.give(0, "potion", 1)?];
    let answer = world.run(&bags, &[], &craft, 0);
    let saw = [
        answer.to_string(),
        items(&world.bag),
        items(&world.stash),
        world.told(),
    ]
    .join(" ");
    let expected = "0 [potionx1] [herbx1] bag(100) stash(100)";
    check("spread materials", saw == expected, &saw);

    world.reset(100);
    for _ in 0..3 {
        world.put(&world.bag, "sword", 1);
    }
    world.put(&world.bag, "herb", 5);
    let forge = [world.give(0, "sword", 1)?, world.take("herb", 5)?];
    let answer = world.run(&bags, &[], &forge, -1);
    let saw = [answer.to_string(), items(&world.bag)].join(" ");
    let expected = "0 [sword@100 sword@100 sword@100 sword@100]";
    check("room after consuming", saw == expected, &saw);

    world.reset(100);
    world.put(&world.bag, "sword", 1);
    let index = world.bag.bind().item_index_at(0);
    let worn = ItemBag::set_item_state(world.bag.clone(), index, 0, 7);
    world.put(&world.stash, "sword", 1);
    let deposit = [world.moved(&world.bag, 0, "sword", 1, 1)?];
    let answer = world.run(&bags, &[], &deposit, 0);
    let saw = [answer.to_string(), items(&world.bag), items(&world.stash)].join(" ");
    // The order of a bag is that of its arena.
    let either = ["0 [] [sword@100 sword@7]", "0 [] [sword@7 sword@100]"];
    check("state kept", worn && either.contains(&saw.as_str()), &saw);

    let twice = [world.bag.clone(), world.stash.clone(), world.bag.clone()];
    world.reset(100);
    world.put(&world.bag, "herb", 2);
    world.put(&world.stash, "herb", 1);
    let four = [world.take("herb", 4)?];
    world.refuses("same bag twice", 14, &twice, &four, -1);
    let within = [world.moved(&world.bag, 0, "herb", 1, 2)?];
    world.refuses("into itself", 19, &twice, &within, -1);
    let three = [world.take("herb", 3)?];
    let answer = world.run(&twice, &revisions(&twice), &three, -1);
    let saw = [answer.to_string(), items(&world.bag), items(&world.stash)].join(" ");
    check("counted once", saw == "0 [] []", &saw);
    Some(())
}

pub(super) fn reentering(world: &World) -> Option<()> {
    let bags = [world.bag.clone(), world.shop.clone()];
    world.reset(100);
    world.put(&world.shop, "potion", 5);
    let buy = [world.moved(&world.shop, 1, "potion", 1, 0)?];
    let asked = revisions(&bags);
    let answer = world.run(&bags, &asked, &buy, -5);
    let before = world.snapshot();
    world.log.borrow_mut().clear();
    let again = world.run(&bags, &asked, &buy, -5);
    let held = answer == 0 && again == 16 && before == world.snapshot() && world.told().is_empty();
    check("repeated call", held, &again.to_string());

    let answers: Log = Log::default();
    let asked = revisions(&bags);
    let buy = [world.moved(&world.shop, 1, "potion", 1, 0)?];
    let (seen, inside, kept) = (world.clone(), bags.clone(), Rc::clone(&answers));
    let stale = asked.clone();
    let line = buy;
    let during_gold = Callable::from_fn("trade_in_gold", move |_| {
        kept.borrow_mut()
            .push(seen.run(&inside, &stale, &line, -5).to_string());
    });
    let mut owner = world.owner.clone();
    owner.connect("attribute_changed", &during_gold);
    let (seen, inside, kept) = (world.clone(), bags.clone(), Rc::clone(&answers));
    let during_items = Callable::from_fn("trade_in_items", move |_| {
        kept.borrow_mut()
            .push(seen.run(&inside, &asked, &line, -5).to_string());
    });
    let mut bag = world.bag.clone();
    bag.connect("items_changed", &during_items);
    let answer = world.run(&bags, &[], &line, -5);
    owner.disconnect("attribute_changed", &during_gold);
    bag.disconnect("items_changed", &during_items);
    let saw = [
        answer.to_string(),
        answers.borrow().join(" "),
        world.gold().to_string(),
    ]
    .join(" ");
    check("reentry while told", saw == "0 16 16 90", &saw);

    // With no revisions asked, a listener's trade is a new one over what was committed.
    let buy = [world.moved(&world.shop, 1, "potion", 1, 0)?];
    answers.borrow_mut().clear();
    let (seen, inside, kept) = (world.clone(), bags.clone(), Rc::clone(&answers));
    let line = buy;
    let once = Callable::from_fn("trade_again", move |_| {
        if kept.borrow().is_empty() {
            kept.borrow_mut().push(String::from("in"));
            let answer = seen.run(&inside, &[], &line, -5);
            kept.borrow_mut().push(answer.to_string());
        }
    });
    bag.connect("items_changed", &once);
    let answer = world.run(&bags, &[], &line, -5);
    bag.disconnect("items_changed", &once);
    let saw = [
        answer.to_string(),
        answers.borrow().join(" "),
        world.gold().to_string(),
    ]
    .join(" ");
    check("new trade while told", saw == "0 in 0 80", &saw);

    // Inside work on the world every bag is lent before the refusal.
    let buy = [world.moved(&world.shop, 1, "potion", 1, 0)?];
    let before = world.snapshot();
    world.log.borrow_mut().clear();
    let answer = with_world(|_| world.run(&bags, &[], &buy, -5)).ok()?;
    let held = answer == 17 && before == world.snapshot() && world.told().is_empty();
    let writes = ItemBag::add_item(world.bag.clone(), "herb".into(), 1)
        && ItemBag::add_item(world.shop.clone(), "herb".into(), 1);
    check("world at work", held && writes, &answer.to_string());
    Some(())
}

pub(super) fn leaving(world: &World, root: &Gd<Node>) -> Option<()> {
    world.reset(100);
    world.put(&world.bag, "herb", 1);
    let line = [world.moved(&world.bag, 0, "herb", 1, 1)?];
    let unready: Bag = ItemBag::new_alloc();
    let (bag, stash) = (world.bag.clone(), world.stash.clone());
    for (case, at) in [
        ("unready first", 0),
        ("unready middle", 1),
        ("unready last", 2),
    ] {
        let mut bags = vec![bag.clone(), stash.clone()];
        bags.insert(at, unready.clone());
        world.refuses(case, 1, &bags, &line, -1);
    }
    let writes = ItemBag::add_item(bag.clone(), "herb".into(), 1)
        && ItemBag::add_item(stash.clone(), "herb".into(), 1);
    check("loans ended", writes, "after refused reservations");
    unready.free();

    // Asked to be freed while its trade is told: the trade is over, and the next refused.
    world.reset(100);
    world.put(&world.bag, "herb", 2);
    let line = [world.moved(&world.bag, 0, "herb", 1, 1)?];
    let bags = [bag.clone(), stash.clone()];
    let mut doomed = stash.clone();
    let queue = Callable::from_fn("queue_stash", move |_| doomed.queue_free());
    let mut owner = world.owner.clone();
    owner.connect("attribute_changed", &queue);
    world.log.borrow_mut().clear();
    let answer = world.run(&bags, &[], &line, -1);
    owner.disconnect("attribute_changed", &queue);
    let told = world.told();
    let right = told == "gold 100>99[herbx1][] bag(99) stash(99)";
    check("queued while told", answer == 0 && right, &told);
    world.refuses("queued bag", 18, &bags, &line, -1);

    let chest: Bag = root.get_node_as("Chest/Bag");
    let line = [world.give(1, "potion", 1)?];
    let bags = [bag.clone(), chest.clone()];
    let doomed = chest.clone();
    let release = Callable::from_fn("free_chest", move |_| doomed.clone().free());
    owner.connect("attribute_changed", &release);
    let answer = world.run(&bags, &[], &line, -1);
    owner.disconnect("attribute_changed", &release);
    check("freed while told", answer == 0, &answer.to_string());

    let hero = root.get_node_as::<Node>("Hero");
    let line = [world.give(0, "potion", 1)?];
    let before = [items(&bag), world.gold().to_string()].join(" ");
    hero.clone().queue_free();
    let answer = world.run(std::slice::from_ref(&bag), &[], &line, -1);
    let after = [items(&bag), world.gold().to_string()].join(" ");
    check(
        "queued owner",
        answer == 18 && before == after,
        &answer.to_string(),
    );
    Some(())
}

/// What a slot wears is answered while the bag is lent as it was before.
pub(super) fn worn(world: &World) -> Option<()> {
    world.reset(100);
    world.put(&world.bag, "sword", 1);
    let sword = world.bag.bind().find_item("sword".into());
    let hand = PackedStringArray::from(&[GString::from("hand")]);
    let on = ItemBag::equip_item(world.bag.clone(), sword, hand);
    let asked = |bag: &Bag| {
        let held = bag.bind();
        let worn = held.is_slot_worn("hand".into()).to_string();
        let name = held.worn_item_name("hand".into()).to_string();
        [worn, name].join(":")
    };
    let answers = Log::default();
    let (bag, kept) = (world.bag.clone(), Rc::clone(&answers));
    let during = Callable::from_fn("asked_at_work", move |_| {
        kept.borrow_mut().push(asked(&bag));
    });
    let mut owner = world.owner.clone();
    owner.connect("attribute_changed", &during);
    let answer = world.run(std::slice::from_ref(&world.bag), &[], &[], -1);
    owner.disconnect("attribute_changed", &during);
    let at_rest = asked(&world.bag);
    let off = ItemBag::unequip_slot(world.bag.clone(), "hand".into());
    let saw = [
        on.to_string(),
        answer.to_string(),
        answers.borrow().join(" "),
        at_rest,
        off.to_string(),
        asked(&world.bag),
    ]
    .join(" ");
    let held = saw == "true 0 true:sword true:sword true false:";
    check("worn item by slot", held, &saw);
    Some(())
}
