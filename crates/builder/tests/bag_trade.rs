//! Trades over several bags and one balance in the engine, headless: the typed request and
//! the method a graph calls, what a refusal leaves, what listeners read and what a warmed
//! trade asks of the allocator.

#[path = "engine/launch.rs"]
mod launch;
#[path = "graph_members/project.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod project;
#[path = "../../compiler/tests/cases/support.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod support;
#[path = "../../compiler/tests/tables/mod.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod tables;

use builder::{Profile, Store, install};
use compiler::{Generated, Input, SourceFile, compile};
use std::fs;
use std::sync::atomic::AtomicBool;
use support::{Fixture, Made, Outcome};
use tables::{Said, add, seconds, text};
use visual::authoring::Authoring;
use visual::graph::{Element, Literal};

const SETTINGS: &str = "config_version=5\n\n[application]\nconfig/name=\"bag_trade\"\nrun/main_scene=\"res://main.tscn\"\n";
const SCENE: &str = "[gd_scene format=3]\n\n\
[node name=\"Driver\" type=\"TradeDriver\"]\n\n\
[node name=\"Hero\" type=\"Node\" parent=\".\"]\n\n\
[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Hero\"]\n\
attribute_sets = Array[String]([\"AttributeRows\"])\n\n\
[node name=\"Bag\" type=\"ItemBag\" parent=\"Hero\"]\n\n\
[node name=\"Stash\" type=\"ItemBag\" parent=\"Hero\"]\n\
definition = &\"stash\"\n\n\
[node name=\"Merchant\" type=\"Node\" parent=\".\"]\n\n\
[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Merchant\"]\n\n\
[node name=\"Shop\" type=\"ItemBag\" parent=\"Merchant\"]\n\
definition = &\"stash\"\n\n\
[node name=\"Chest\" type=\"Node\" parent=\".\"]\n\n\
[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Chest\"]\n\n\
[node name=\"Bag\" type=\"ItemBag\" parent=\"Chest\"]\n";
/// The module of the game that drives the trades, and its own modules.
const DRIVER: [(&str, &str); 3] = [
    ("src/trade_driver.rs", include_str!("bag_trade/driver.rs")),
    (
        "src/trade_cases.rs",
        include_str!("bag_trade/trade_cases.rs"),
    ),
    (
        "src/trade_graph.rs",
        include_str!("bag_trade/trade_graph.rs"),
    ),
];

fn whole(value: i64) -> Literal {
    Literal::Integer(value)
}

fn no() -> Literal {
    Literal::Boolean(false)
}

fn state(items: &[i64]) -> Literal {
    Literal::List {
        of: Element::Integer,
        items: items.iter().map(|value| whole(*value)).collect(),
    }
}

/// Stacking herbs and potions, a sword with its wear, a bag of four cells and a stash of
/// twelve, and the hero's numbers.
fn declare(authoring: &Authoring) -> Made<Authoring> {
    let mut data = authoring.snapshot().map_err(|error| error.message())?;
    let symbols = &mut data.symbols;
    let item = [
        ("Width", whole(1)),
        ("Height", whole(1)),
        ("Mass", whole(0)),
        ("MaxStack", whole(5)),
        ("Slots", whole(0)),
        ("Fills", whole(0)),
        ("State", state(&[])),
    ];
    let items: [(&str, Said); 3] = [
        ("herb", vec![]),
        ("potion", vec![]),
        (
            "sword",
            vec![
                ("MaxStack", whole(1)),
                ("Slots", whole(1)),
                ("Fills", whole(1)),
                ("State", state(&[100])),
            ],
        ),
    ];
    add(symbols, 90_000, "Item", &item, &items);
    let bag = [
        ("Width", whole(4)),
        ("Height", whole(1)),
        ("MayTurn", no()),
        ("Capacity", whole(0)),
        ("MaxItems", whole(8)),
    ];
    let bags: [(&str, Said); 2] = [
        ("backpack", vec![("MaxItems", whole(4))]),
        (
            "stash",
            vec![
                ("Width", whole(6)),
                ("Height", whole(2)),
                ("MaxItems", whole(16)),
            ],
        ),
    ];
    add(symbols, 90_100, "Bag", &bag, &bags);
    let attribute = [
        ("Base", seconds(0.0)),
        ("Meta", no()),
        ("Clamp", no()),
        ("Min", seconds(0.0)),
        ("Max", seconds(0.0)),
        ("MaxAttribute", text("")),
    ];
    let attributes: [(&str, Said); 4] = [
        ("Gold", vec![("Base", seconds(100.0))]),
        ("Odd", vec![("Base", seconds(0.5))]),
        (
            "Capped",
            vec![
                ("Base", seconds(10.0)),
                ("Clamp", Literal::Boolean(true)),
                ("MaxAttribute", text("Limit")),
            ],
        ),
        ("Limit", vec![("Base", seconds(20.0))]),
    ];
    add(symbols, 90_200, "Attribute", &attribute, &attributes);
    let slot = [("Note", text(""))];
    add(symbols, 90_300, "Slot", &slot, &[("hand", vec![])]);
    // A document names each thing once, and `add` names a table as its structure.
    for held in &mut symbols.contents {
        if held.id.number() >= 90_000 {
            held.name = [&*held.name, "Rows"].concat().into();
        }
    }
    data.next_symbol = 10_000_000;
    Ok(Authoring::restore(&data).map_err(|error| error.message())?)
}

/// The library of the game with the driver in it.
fn game() -> Made<Generated> {
    let fixture = Fixture::new(0x7ade)?;
    let authoring = declare(&fixture.authoring)?;
    let input = Input::capture(&authoring, |_| None)?;
    let mut generated = compile(&input)?;
    generated
        .files
        .extend(DRIVER.map(|(path, text)| SourceFile {
            path: String::from(path),
            text: String::from(text),
        }));
    let lib = generated.files.iter_mut();
    let lib = { lib }.find(|file| file.path == "src/lib.rs");
    let lib = lib.ok_or("no lib.rs")?;
    lib.text = lib
        .text
        .replace("mod functions;\n", "mod functions;\nmod trade_driver;\n");
    Ok(generated)
}

#[test]
fn a_trade_over_several_bags_and_a_balance_is_whole_or_nothing() -> Outcome {
    let generated = game()?;
    let repository = project::repository();
    let store = Store::open(&repository.join("target/game-store-debug"))?;
    let built = store.build(&generated, Profile::Debug, &AtomicBool::new(false))?;
    let project = repository.join("target/game-project-bag-trade");
    launch::clear(&project)?;
    install(&built.generation, &project)?;
    fs::write(project.join("project.godot"), SETTINGS)?;
    fs::write(project.join("main.tscn"), SCENE)?;
    let run = project::Running::start(&project, "engine.log", &["--quit-after", "600"])?;
    let said = run.finished()?;
    let failed: Vec<&str> = said.lines().filter(|l| l.starts_with("FAIL")).collect();
    assert!(failed.is_empty(), "{failed:#?}\n{said}");
    let errors: Vec<&str> = said.lines().filter(|l| l.starts_with("ERROR:")).collect();
    // The one name no item has, asked on purpose.
    let expected = ["ERROR: RPG: no item is named nothing"];
    assert_eq!(errors, expected, "{said}");
    let passed = said.lines().filter(|l| l.starts_with("PASS ")).count();
    assert_eq!(passed, 36, "{said}");
    assert!(said.lines().any(|line| line == "DONE"), "{said}");
    Ok(())
}
