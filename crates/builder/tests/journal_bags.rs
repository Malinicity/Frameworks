//! A journal that counts and takes items from several bags, in the engine: the
//! bag and a stash. A graph says a line for each thing it finds as expected.

#[path = "journal_game/author.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod author;
#[path = "journal_game/game.rs"]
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
#[path = "journal_game/tables.rs"]
mod tables;

use author::{Arg, Author, Value};
use game::Game;
use rows::{add, text};
use support::Outcome;
use tables::whole;
use visual::semantic::Symbols;

/// The stash is listed twice and the bag is listed again: each bag counts once.
const NODES: &str = "[node name=\"Stash\" type=\"ItemBag\" parent=\"Hero\"]\n\n\
[node name=\"Journal\" type=\"QuestJournal\" parent=\"Hero\"]\n\
bag = NodePath(\"../Bag\")\n\
extra_bags = Array[NodePath]([NodePath(\"../Stash\"), NodePath(\"../Bag\"), NodePath(\"../Stash\")])\n";
const SAID: &[&str] = &[
    "START",
    "level counts both bags",
    "ready",
    // The relics cannot fit, so neither bag loses a herb.
    "refused",
    "bag kept",
    "stash kept",
    "PAID",
    "bag emptied",
    "stash gave the rest",
    "gem in the bag",
    "no gem in the stash",
    "not ready",
    "ready from the stash",
    "SAVED",
    "loaded",
    "counted again",
    "stash gone",
    "DONE",
];

/// Three quests ask for five herbs; `hoard` pays relics that never fit.
fn declare(symbols: &mut Symbols) {
    tables::items(symbols);
    let paying = |name| (name, vec![("Reward", text(name))]);
    add(
        symbols,
        90_200,
        "Quest",
        &tables::quest_columns(),
        &[paying("gather"), paying("hoard"), paying("more")],
    );
    let asked = |quest| {
        vec![
            ("Quest", text(quest)),
            ("Name", text("herbs")),
            ("Goal", whole(1)),
            ("Target", whole(5)),
        ]
    };
    add(
        symbols,
        90_300,
        "Objective",
        &tables::objective_columns(),
        &[
            ("a", asked("gather")),
            ("b", asked("hoard")),
            ("c", asked("more")),
        ],
    );
    tables::herbs(symbols);
    let reward = |give, count| {
        vec![
            ("Take", text("herb")),
            ("TakeCount", whole(5)),
            ("Give", text(give)),
            ("GiveCount", whole(count)),
        ]
    };
    add(
        symbols,
        90_500,
        "Reward",
        &[
            ("Take", text("")),
            ("TakeCount", whole(1)),
            ("Give", text("")),
            ("GiveCount", whole(1)),
            ("Effect", text("")),
            ("Ability", text("")),
            ("Event", text("")),
            ("Source", text("")),
        ],
        &[
            ("gather", reward("gem", 1)),
            ("hoard", reward("relic", 5)),
            ("more", reward("gem", 1)),
        ],
    );
}

fn holds(
    author: &mut Author<'_>,
    bag: Value,
    item: &'static str,
    count: i64,
    words: &str,
) -> Outcome {
    let held = author.ask(("ItemBag", "count_of"), bag, &[Arg::Name(item)])?;
    author.is(held, whole(count), words)
}

fn level(author: &mut Author<'_>, journal: Value, count: i64, words: &str) -> Outcome {
    let herbs = [Arg::Name("herbs")];
    let held = author.ask(("QuestJournal", "get_level"), journal, &herbs)?;
    author.is(held, whole(count), words)
}

fn add_herbs(author: &mut Author<'_>, bag: Value, count: i64) -> Outcome {
    let args = [Arg::Name("herb"), Arg::Count(count)];
    author.run(("ItemBag", "add_item"), bag, &args)
}

fn body(author: &mut Author<'_>) -> Outcome {
    author.says("START")?;
    let bag = author.find("ItemBag", "Hero/Bag")?;
    let stash = author.find("ItemBag", "Hero/Stash")?;
    let journal = author.find("QuestJournal", "Hero/Journal")?;
    let class = "QuestJournal";
    for quest in ["gather", "hoard"] {
        author.run((class, "accept_quest"), journal, &[Arg::Name(quest)])?;
    }
    add_herbs(author, bag, 2)?;
    add_herbs(author, stash, 4)?;
    level(author, journal, 6, "level counts both bags")?;
    let gather = [Arg::Name("gather")];
    let ready = author.ask((class, "is_quest_ready"), journal, &gather)?;
    author.when(ready, true, "ready")?;
    let hoard = [Arg::Name("hoard")];
    let paid = author.ask((class, "turn_in_quest"), journal, &hoard)?;
    author.when(paid, false, "refused")?;
    holds(author, bag, "herb", 2, "bag kept")?;
    holds(author, stash, "herb", 4, "stash kept")?;
    let paid = author.ask((class, "turn_in_quest"), journal, &gather)?;
    author.when(paid, true, "PAID")?;
    holds(author, bag, "herb", 0, "bag emptied")?;
    holds(author, stash, "herb", 1, "stash gave the rest")?;
    holds(author, bag, "gem", 1, "gem in the bag")?;
    holds(author, stash, "gem", 0, "no gem in the stash")?;
    let more = [Arg::Name("more")];
    author.run((class, "accept_quest"), journal, &more)?;
    let ready = author.ask((class, "is_quest_ready"), journal, &more)?;
    author.when(ready, false, "not ready")?;
    add_herbs(author, stash, 4)?;
    let ready = author.ask((class, "is_quest_ready"), journal, &more)?;
    author.when(ready, true, "ready from the stash")?;
    let saved = author.ask((class, "save_bytes"), journal, &[])?;
    author.says("SAVED")?;
    let taken = [Arg::Name("herb"), Arg::Count(2)];
    author.run(("ItemBag", "take_items"), stash, &taken)?;
    let loaded = author.ask((class, "load_bytes"), journal, &[Arg::Wire(saved)])?;
    author.when(loaded, true, "loaded")?;
    level(author, journal, 3, "counted again")?;
    let hero = author.find("Node", "Hero")?;
    author.run(("Node", "remove_child"), hero, &[Arg::Wire(stash)])?;
    author.run((class, "sync_items"), journal, &[])?;
    level(author, journal, 0, "stash gone")?;
    author.says("DONE")
}

#[test]
fn a_quest_counts_every_bag_and_takes_from_them_whole_or_not_at_all() -> Outcome {
    let game = Game {
        name: "journal-bags",
        nodes: NODES,
        settings: "",
        files: &[],
    };
    game::says(&game, declare, body, SAID)
}
