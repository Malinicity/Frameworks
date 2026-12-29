//! A visual graph that pays through `ItemBag.trade`, built, installed and run headless.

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
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod rows;
#[path = "../../compiler/tests/cases/support.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod support;

use author::{Arg, Author};
use game::Game;
use rows::{add, seconds};
use support::Outcome;
use visual::graph::{Element, Literal};
use visual::semantic::Symbols;

const NODES: &str = "[node name=\"Buyer\" type=\"Node\" parent=\".\"]\n\n\
[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Buyer\"]\n\
attribute_sets = Array[String]([\"AttributeRows\"])\n\n\
[node name=\"Bag\" type=\"ItemBag\" parent=\"Buyer\"]\n";
const SAID: &[&str] = &["START", "paid", "not enough", "all spent", "DONE"];

fn declare(symbols: &mut Symbols) {
    let whole = Literal::Integer;
    let state = Literal::List {
        of: Element::Integer,
        items: Box::new([]),
    };
    let item = [
        ("Width", whole(1)),
        ("Height", whole(1)),
        ("Mass", whole(0)),
        ("MaxStack", whole(1)),
        ("Slots", whole(0)),
        ("Fills", whole(0)),
        ("State", state),
    ];
    add(symbols, 90_000, "Item", &item, &[("herb", vec![])]);
    let bag = [
        ("Width", whole(4)),
        ("Height", whole(1)),
        ("MayTurn", Literal::Boolean(false)),
        ("Capacity", whole(0)),
        ("MaxItems", whole(4)),
    ];
    add(symbols, 90_100, "Bag", &bag, &[("backpack", vec![])]);
    let attribute = [("Base", seconds(0.0)), ("Meta", Literal::Boolean(false))];
    let gold = [("Gold", vec![("Base", seconds(100.0))])];
    add(symbols, 90_200, "Attribute", &attribute, &gold);
}

fn body(author: &mut Author<'_>) -> Outcome {
    author.says("START")?;
    let bag = author.find("ItemBag", "Buyer/Bag")?;
    let owner = author.find("AbilitySystemComponent", "Buyer/AbilitySystemComponent")?;
    for (delta, answer, words) in [
        (-30, 0, "paid"),
        (-71, 22, "not enough"),
        (-70, 0, "all spent"),
    ] {
        let args = [Arg::Wire(owner), Arg::Name("Gold"), Arg::Count(delta)];
        let said = author.ask(("ItemBag", "trade"), bag, &args)?;
        author.is(said, Literal::Integer(answer), words)?;
    }
    author.says("DONE")
}

#[test]
fn a_graph_pays_through_the_trade_of_a_bag() -> Outcome {
    let game = Game {
        name: "bag-trade-graph",
        nodes: NODES,
        settings: "",
        files: &[],
    };
    game::says(&game, declare, body, SAID)
}
