//! Bags of several definitions in the engine: two bags declared as different rows of the
//! `Bag` table, one enlarged and shrunk while the game runs, then saved and loaded.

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
use tables::{Said, add};
use visual::authoring::Authoring;
use visual::graph::{Element, Literal};

const SETTINGS: &str = "config_version=5\n\n[application]\nconfig/name=\"bag_definitions\"\nrun/main_scene=\"res://main.tscn\"\n";
const SCENE: &str = "[gd_scene format=3]\n\n\
[node name=\"Driver\" type=\"BagDriver\"]\n\n\
[node name=\"Hero\" type=\"Node\" parent=\".\"]\n\n\
[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Hero\"]\n\n\
[node name=\"Bag\" type=\"ItemBag\" parent=\"Hero\"]\n\n\
[node name=\"Chest\" type=\"Node\" parent=\".\"]\n\n\
[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Chest\"]\n\n\
[node name=\"Bag\" type=\"ItemBag\" parent=\"Chest\"]\n\
definition = &\"stash\"\n";
const DRIVER: &str = include_str!("bag_definitions/driver.rs");

fn whole(value: i64) -> Literal {
    Literal::Integer(value)
}

/// A sword of two cells and a potion that stacks, in a backpack, a bigger one and a stash.
fn declare(authoring: &Authoring) -> Made<Authoring> {
    let mut data = authoring.snapshot().map_err(|error| error.message())?;
    let symbols = &mut data.symbols;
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
    let items: [(&str, Said); 2] = [
        ("sword", vec![("Width", whole(2))]),
        ("potion", vec![("MaxStack", whole(5))]),
    ];
    add(symbols, 90_000, "Item", &item, &items);
    let bag = [
        ("Width", whole(3)),
        ("Height", whole(2)),
        ("MayTurn", Literal::Boolean(false)),
        ("Capacity", whole(0)),
        ("MaxItems", whole(4)),
    ];
    let bags: [(&str, Said); 3] = [
        ("backpack", vec![]),
        (
            "big",
            vec![
                ("Width", whole(5)),
                ("Height", whole(4)),
                ("MaxItems", whole(8)),
            ],
        ),
        (
            "stash",
            vec![
                ("Width", whole(6)),
                ("Height", whole(6)),
                ("MaxItems", whole(16)),
            ],
        ),
    ];
    add(symbols, 90_100, "Bag", &bag, &bags);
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
    let fixture = Fixture::new(0xba95)?;
    let authoring = declare(&fixture.authoring)?;
    let input = Input::capture(&authoring, |_| None)?;
    let mut generated = compile(&input)?;
    generated.files.push(SourceFile {
        path: String::from("src/bag_driver.rs"),
        text: String::from(DRIVER),
    });
    let lib = generated.files.iter_mut();
    let lib = { lib }.find(|file| file.path == "src/lib.rs");
    let lib = lib.ok_or("no lib.rs")?;
    lib.text = lib
        .text
        .replace("mod functions;\n", "mod functions;\nmod bag_driver;\n");
    Ok(generated)
}

#[test]
fn bags_of_two_definitions_are_enlarged_saved_and_loaded() -> Outcome {
    let generated = game()?;
    let repository = project::repository();
    let store = Store::open(&repository.join("target/game-store-debug"))?;
    let built = store.build(&generated, Profile::Debug, &AtomicBool::new(false))?;
    let project = repository.join("target/game-project-bag-definitions");
    launch::clear(&project)?;
    install(&built.generation, &project)?;
    fs::write(project.join("project.godot"), SETTINGS)?;
    fs::write(project.join("main.tscn"), SCENE)?;
    let run = project::Running::start(&project, "engine.log", &["--quit-after", "600"])?;
    let said = run.finished()?;
    let errors: Vec<&str> = said.lines().filter(|l| l.starts_with("ERROR:")).collect();
    // A definition nothing has, and a property written with one that cannot hold it all.
    assert_eq!(errors.len(), 2, "{errors:?}\n{said}");
    assert!(said.contains("no bag is defined as nope"), "{said}");
    assert!(
        said.contains("the bag cannot be changed to backpack"),
        "{said}"
    );
    let told: Vec<&str> = said
        .lines()
        .skip_while(|line| !line.starts_with("READS"))
        .filter(|line| {
            !line.starts_with("WARNING:") && !line.starts_with("ERROR:") && !line.starts_with(' ')
        })
        .collect();
    let expected = [
        "READS backpack 3x2 | stash 6x6",
        "UNKNOWN false backpack 3x2 [sword@0,1 potion@2,0] told 2",
        "BIG true big 5x4 [sword@0,1 potion@2,0] told 3",
        "SMALL true backpack 3x2 [sword@0,1 potion@2,0 sword@0,0] told 5",
        "FULL false stash 6x6 5",
        "LOADED true big 5x4 [sword@0,1 potion@2,0 sword@3,3]",
        "DECLARED true backpack 3x2 [sword@0,1 potion@2,0]",
        "PROPERTY big 5x4 5",
        "KEPT big 5x4 5",
        "DONE",
    ];
    assert_eq!(told, expected, "{said}");
    Ok(())
}
