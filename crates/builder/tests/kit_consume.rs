//! An item consumed by an ability, in the engine: the ability runs and a unit goes; when the
//! ability cannot be activated the item stays.

#[path = "kit_game/author.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod author;
#[path = "kit_game/game.rs"]
mod game;
#[path = "engine/launch.rs"]
mod launch;
#[path = "graph_members/project.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod project;
#[path = "../../compiler/tests/tables/mod.rs"]
mod rows;
#[path = "../../compiler/tests/cases/support.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod support;
#[path = "kit_game/tables.rs"]
mod tables;

use author::{Arg, Author};
use rows::{add, seconds, text};
use support::Outcome;
use tables::whole;
use visual::semantic::Symbols;

/// A scroll whose ability heals for five points of mana.
fn declare(symbols: &mut Symbols) {
    tables::items(
        symbols,
        &[("scroll", vec![])],
        &[
            "Item",
            "Source",
            "Requires",
            "Tag",
            "Ability",
            "Effect",
            "Consume",
            "ConsumeAbility",
        ],
        &[(
            "recall",
            vec![("Item", text("scroll")), ("ConsumeAbility", text("Recall"))],
        )],
    );
    tables::attributes(symbols, &[("Health", 10.0), ("Mana", 7.0)]);
    tables::effects(symbols, &[("Heal", vec![])]);
    add(
        symbols,
        90_600,
        "Change",
        &[
            ("Effect", text("")),
            ("Attribute", text("")),
            ("Operation", whole(0)),
            ("Amount", seconds(0.0)),
        ],
        &[(
            "heals",
            vec![
                ("Effect", text("Heal")),
                ("Attribute", text("Health")),
                ("Amount", seconds(5.0)),
            ],
        )],
    );
    add(
        symbols,
        90_700,
        "Ability",
        &[
            ("Effect", text("")),
            ("Target", whole(0)),
            ("Cost", text("")),
            ("CostAmount", seconds(0.0)),
            ("Cooldown", seconds(0.0)),
            ("CooldownTag", text("")),
            ("Cue", text("")),
        ],
        &[(
            "Recall",
            vec![
                ("Effect", text("Heal")),
                ("Cost", text("Mana")),
                ("CostAmount", seconds(5.0)),
            ],
        )],
    );
}

fn body(author: &mut Author<'_>) -> Outcome {
    author.says("START")?;
    let bag = author.find("ItemBag", "Hero/Bag")?;
    let hero = author.find("AbilitySystemComponent", "Hero/AbilitySystemComponent")?;
    let added = [Arg::Name("scroll"), Arg::Count(3)];
    author.run(("ItemBag", "add_item"), bag, &added)?;
    let scroll = [Arg::Name("scroll")];
    // Seven points of mana pay for one use, not for a second.
    for (used, words) in [(true, "used"), (false, "refused")] {
        let index = author.ask(("ItemBag", "find_item"), bag, &scroll)?;
        let done = author.ask(("ItemBag", "consume_item"), bag, &[Arg::Wire(index)])?;
        if used {
            author.truth(done, words)?;
        } else {
            author.falsehood(done, words)?;
        }
        let left = author.ask(("ItemBag", "count_of"), bag, &scroll)?;
        author.is(left, whole(2), "two left")?;
        for (name, value, words) in [("Health", 15.0, "healed once"), ("Mana", 2.0, "paid once")] {
            let attribute = [Arg::Name(name)];
            let held = author.ask(
                ("AbilitySystemComponent", "get_attribute"),
                hero,
                &attribute,
            )?;
            author.is(held, seconds(value), words)?;
        }
    }
    author.says("DONE")
}

#[test]
fn an_item_is_consumed_by_its_ability_only_when_it_can_be_activated() -> Outcome {
    game::says(
        "kit-consume",
        declare,
        body,
        &[
            "START",
            "used",
            "two left",
            "healed once",
            "paid once",
            "refused",
            "two left",
            "healed once",
            "paid once",
            "DONE",
        ],
    )
}
