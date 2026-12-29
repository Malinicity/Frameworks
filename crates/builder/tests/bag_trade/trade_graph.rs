//! The trade as a graph calls it, and what a warmed one asks of the allocator.

use super::{World, check, items, text};
use godot::prelude::*;
use rpg_godot::ItemBag;

/// Trades run before and while the allocator is counted.
const WARMUP: usize = 8;
const MEASURED: usize = 16;

/// The request as a graph wires it.
struct Wired {
    attribute: &'static str,
    delta: i64,
    take: (PackedStringArray, PackedInt64Array),
    give: (PackedStringArray, PackedInt64Array),
    moves: PackedInt64Array,
}

impl Wired {
    fn run(&self, world: &World, others: &VarArray) -> i64 {
        ItemBag::trade(
            world.bag.clone(),
            world.owner.clone(),
            self.attribute.into(),
            self.delta,
            others.clone(),
            PackedInt64Array::new(),
            self.take.0.clone(),
            self.take.1.clone(),
            self.give.0.clone(),
            self.give.1.clone(),
            0,
            self.moves.clone(),
        )
    }
}

fn side(name: &str, count: i64) -> (PackedStringArray, PackedInt64Array) {
    (
        PackedStringArray::from(&[GString::from(name)]),
        PackedInt64Array::from(&[count]),
    )
}

pub(super) fn wired(world: &World) -> Option<()> {
    world.reset(100);
    world.put(&world.stash, "herb", 5);
    world.put(&world.stash, "sword", 1);
    let others: VarArray = [world.stash.to_variant()].into_iter().collect();
    let sword = world.stash.bind().find_item("sword".into());
    let mut asked = Wired {
        attribute: "Gold",
        delta: -3,
        take: side("herb", 5),
        give: side("potion", 1),
        moves: PackedInt64Array::from(&[1, sword, 1, 0]),
    };
    let answer = asked.run(world, &others);
    let saw = [
        answer.to_string(),
        items(&world.bag),
        world.gold().to_string(),
    ]
    .join(" ");
    let either = ["0 [sword@100 potionx1] 97", "0 [potionx1 sword@100] 97"];
    check("by name", either.contains(&saw.as_str()), &saw);
    let before = world.snapshot();
    let mut answers = Vec::new();
    asked.moves = PackedInt64Array::from(&[1, 0, 1]);
    // Three numbers are no moved stack.
    answers.push(asked.run(world, &others));
    asked.moves = PackedInt64Array::new();
    asked.take = side("nothing", 1);
    answers.push(asked.run(world, &others));
    asked.take = side("potion", 0);
    answers.push(asked.run(world, &others));
    asked.take = side("potion", 1);
    asked.attribute = "Silver";
    answers.push(asked.run(world, &others));
    let saw: Vec<String> = answers.iter().map(i64::to_string).collect();
    let saw = saw.join(" ");
    check(
        "by name refused",
        saw == "2 6 5 20" && before == world.snapshot(),
        &saw,
    );
    by_call(world, &others);
    Some(())
}

/// The call as a graph makes it: by name, every list a plain array.
fn by_call(world: &World, others: &VarArray) {
    let list = |values: &[Variant]| values.iter().cloned().collect::<VarArray>().to_variant();
    let call = |others: &VarArray, give: &str| {
        let mut bag = world.bag.clone();
        let args = [
            world.owner.to_variant(),
            "Gold".to_variant(),
            (-2_i64).to_variant(),
            others.to_variant(),
            list(&[]),
            list(&[GString::from("sword").to_variant()]),
            list(&[1_i64.to_variant()]),
            list(&[GString::from(give).to_variant()]),
            list(&[2_i64.to_variant()]),
            0_i64.to_variant(),
            list(&[]),
        ];
        bag.call("trade", &args).try_to::<i64>().ok()
    };
    let gold = world.gold();
    let answer = call(others, "herb");
    let paid = world.gold() == gold - 2 && items(&world.bag).contains("herbx2");
    let saw = [text(answer), items(&world.bag)].join(" ");
    check("by call", answer == Some(0) && paid, &saw);
    let wrong: VarArray = [world.owner.to_variant()].into_iter().collect();
    let before = world.snapshot();
    let answer = call(&wrong, "herb");
    let held = answer == Some(19) && before == world.snapshot();
    check("not a bag", held, &text(answer));
}

/// What the Rust of a warmed trade asks of the allocator, typed and as a graph wires it.
pub(super) fn counted(world: &World) -> Option<()> {
    world.reset(100);
    world.put(&world.bag, "sword", 1);
    let bags = [world.bag.clone(), world.stash.clone()];
    let there = [world.moved(&world.bag, 0, "sword", 1, 1)?];
    let others: VarArray = [world.stash.to_variant()].into_iter().collect();
    let mut asked = Wired {
        attribute: "Gold",
        delta: -1,
        take: side("herb", 1),
        give: side("herb", 1),
        moves: PackedInt64Array::new(),
    };
    world.put(&world.stash, "herb", 1);
    let mut failures = 0;
    let mut typed = 0;
    let mut graph = 0;
    for turn in 0..WARMUP + MEASURED {
        // The sword goes to the stash and comes back by hand, which names it anew.
        let line = [world.moved(&world.bag, 0, "sword", 1, 1)?];
        let before = crate::native::heap::asked().0;
        failures += u32::from(world.run(&bags, &[], &line, -1) != 0);
        let spent = crate::native::heap::asked().0 - before;
        let back = [world.moved(&world.stash, 1, "sword", 1, 0)?];
        let before = crate::native::heap::asked().0;
        failures += u32::from(world.run(&bags, &[], &back, 1) != 0);
        let spent = spent + crate::native::heap::asked().0 - before;
        asked.delta = if turn % 2 == 0 { -1 } else { 1 };
        let before = crate::native::heap::asked().0;
        failures += u32::from(asked.run(world, &others) != 0);
        if turn >= WARMUP {
            typed += spent;
            graph += crate::native::heap::asked().0 - before;
        }
    }
    let saw = [failures.to_string(), typed.to_string(), graph.to_string()].join(" ");
    let kept = there.len() == 1 && saw == "0 0 0";
    check("warmed allocations", kept, &saw);
    Some(())
}
