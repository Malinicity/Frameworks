//! A worn item whose effect reads its state numbers, in the engine: raising a number raises
//! what wearing it gives, and a saved bag brings back the number it was saved with.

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

use author::{Arg, Author, Value};
use rows::{add, seconds, text};
use support::Outcome;
use tables::{numbers, whole};
use visual::semantic::Symbols;

/// A sword of an upgrade level and a flat bonus: three attack for each level and the bonus
/// as it is. The amounts of the changes stand only for a caller that brings no number.
fn declare(symbols: &mut Symbols) {
    tables::items(
        symbols,
        &[(
            "sword",
            vec![
                ("Slots", whole(1)),
                ("Fills", whole(1)),
                ("State", numbers(&[1, 4])),
            ],
        )],
        &[
            "Item",
            "Source",
            "Requires",
            "Tag",
            "Ability",
            "Effect",
            "Consume",
            "StateTags",
        ],
        &[(
            "edge",
            vec![
                ("Item", text("sword")),
                ("Effect", text("Edge")),
                ("StateTags", text("Upgrade.Level, Upgrade.Bonus")),
            ],
        )],
    );
    tables::attributes(symbols, &[("Attack", 10.0)]);
    add(
        symbols,
        90_420,
        "Tag",
        &[("Note", text(""))],
        &[("Upgrade.Level", vec![]), ("Upgrade.Bonus", vec![])],
    );
    tables::effects(symbols, &[("Edge", vec![("Policy", whole(2))])]);
    let change = |caller, coefficient| {
        vec![
            ("Effect", text("Edge")),
            ("Attribute", text("Attack")),
            ("Amount", seconds(100.0)),
            ("Coefficient", seconds(coefficient)),
            ("Caller", text(caller)),
        ]
    };
    add(
        symbols,
        90_600,
        "Change",
        &[
            ("Effect", text("")),
            ("Attribute", text("")),
            ("Operation", whole(0)),
            ("Amount", seconds(0.0)),
            ("SourceAttribute", text("")),
            ("Coefficient", seconds(1.0)),
            ("Caller", text("")),
        ],
        &[
            ("per_level", change("Upgrade.Level", 3.0)),
            ("bonus", change("Upgrade.Bonus", 1.0)),
        ],
    );
}

struct Hero {
    bag: Value,
    component: Value,
}

impl Hero {
    fn attacks(&self, author: &mut Author<'_>, attack: f64, words: &str) -> Outcome {
        let name = [Arg::Name("Attack")];
        let method = ("AbilitySystemComponent", "get_attribute");
        let held = author.ask(method, self.component, &name)?;
        author.is(held, seconds(attack), words)
    }

    fn sword(&self, author: &mut Author<'_>) -> support::Made<Value> {
        author.ask(("ItemBag", "find_item"), self.bag, &[Arg::Name("sword")])
    }

    fn wear(&self, author: &mut Author<'_>, words: &str) -> Outcome {
        let index = self.sword(author)?;
        let args = [Arg::Wire(index), Arg::Names("hand")];
        let worn = author.ask(("ItemBag", "equip_item"), self.bag, &args)?;
        author.truth(worn, words)
    }

    fn take_off(&self, author: &mut Author<'_>) -> Outcome {
        let hand = [Arg::Name("hand")];
        let off = author.ask(("ItemBag", "unequip_slot"), self.bag, &hand)?;
        author.truth(off, "off")
    }

    fn set_level(&self, author: &mut Author<'_>, level: i64) -> Outcome {
        let index = self.sword(author)?;
        let args = [Arg::Wire(index), Arg::Count(0), Arg::Count(level)];
        let set = author.ask(("ItemBag", "set_item_state"), self.bag, &args)?;
        author.truth(set, "set")
    }
}

fn body(author: &mut Author<'_>) -> Outcome {
    author.says("START")?;
    let hero = Hero {
        bag: author.find("ItemBag", "Hero/Bag")?,
        component: author.find("AbilitySystemComponent", "Hero/AbilitySystemComponent")?,
    };
    let added = [Arg::Name("sword"), Arg::Count(1)];
    author.run(("ItemBag", "add_item"), hero.bag, &added)?;
    hero.wear(author, "worn")?;
    hero.attacks(author, 17.0, "level one")?;
    hero.take_off(author)?;
    hero.attacks(author, 10.0, "bare")?;
    hero.set_level(author, 3)?;
    hero.wear(author, "worn")?;
    hero.attacks(author, 23.0, "level three")?;
    let saved = author.ask(("ItemBag", "save_bytes"), hero.bag, &[])?;
    hero.take_off(author)?;
    hero.set_level(author, 0)?;
    hero.wear(author, "worn")?;
    hero.attacks(author, 14.0, "level zero")?;
    let loaded = author.ask(("ItemBag", "load_bytes"), hero.bag, &[Arg::Wire(saved)])?;
    author.truth(loaded, "loaded")?;
    hero.attacks(author, 23.0, "level three")?;
    author.says("DONE")
}

#[test]
fn a_worn_item_gives_what_its_state_numbers_say() -> Outcome {
    game::says(
        "kit-state",
        declare,
        body,
        &[
            "START",
            "worn",
            "level one",
            "off",
            "bare",
            "set",
            "worn",
            "level three",
            "off",
            "set",
            "worn",
            "level zero",
            "loaded",
            "level three",
            "DONE",
        ],
    )
}
