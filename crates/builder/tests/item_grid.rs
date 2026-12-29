//! The control that shows a bag, in the engine: a widget with two item grids,
//! and a driver that acts on them with the events of a mouse, a keyboard and a
//! gamepad and says what the bags hold afterwards.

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

use builder::{Profile, Store, ViewSize, install};
use compiler::{Generated, Input, SourceFile, compile};
use std::fs;
use std::sync::atomic::AtomicBool;
use support::{Fixture, Made, Outcome, port};
use tables::{Said, add};
use visual::authoring::{Authoring, Refactor};
use visual::graph::{Element, Float, Kind, Literal, Pin, SymbolId};
use visual::semantic::{
    Edges, ITEM_CELL, PartId, WidgetClass, WidgetEdit, WidgetProperty, WidgetSignal,
};

const SETTINGS: &str = "config_version=5\n\n[application]\nconfig/name=\"item_grid\"\nrun/main_scene=\"res://main.tscn\"\n";
const SCENE: &str = "[gd_scene format=3]\n\n\
[node name=\"Driver\" type=\"GridDriver\"]\n\n\
[node name=\"Hero\" type=\"Node\" parent=\".\"]\n\n\
[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Hero\"]\n\n\
[node name=\"Bag\" type=\"ItemBag\" parent=\"Hero\"]\n\n\
[node name=\"Chest\" type=\"Node\" parent=\".\"]\n\n\
[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Chest\"]\n\n\
[node name=\"Bag\" type=\"ItemBag\" parent=\"Chest\"]\n";

/// The left grid has cells of 64 pixels at the corner of the window, the right one cells of
/// 48 pixels at 300 across. Both bags are of four by three cells.
const DRIVER: &str = include_str!("item_grid/driver.rs");
const COSTS: &str = include_str!("item_grid/costs.rs");

fn path(value: &str) -> Literal {
    Literal::Text(value.into())
}

fn whole(value: i64) -> Literal {
    Literal::Integer(value)
}

/// A sword of two cells, a potion that stacks and a gem, in bags of four by three.
fn declare(authoring: &Authoring) -> Made<Authoring> {
    let mut data = authoring.snapshot().map_err(|error| error.message())?;
    let symbols = &mut data.symbols;
    let state = Literal::List {
        of: Element::Integer,
        items: Box::new([]),
    };
    let rows: [(&str, Said); 3] = [
        (
            "sword",
            vec![("Width", whole(2)), ("Icon", path("res://sword.tres"))],
        ),
        ("potion", vec![("MaxStack", whole(5))]),
        ("gem", vec![("Icon", path("res://lost.png"))]),
    ];
    let item = [
        ("Width", whole(1)),
        ("Height", whole(1)),
        ("Mass", whole(0)),
        ("MaxStack", whole(1)),
        ("Slots", whole(0)),
        ("Fills", whole(0)),
        ("State", state),
        ("Icon", path("")),
    ];
    add(symbols, 90_000, "Item", &item, &rows);
    let bag = [
        ("Width", whole(4)),
        ("Height", whole(3)),
        ("MayTurn", Literal::Boolean(true)),
        ("Capacity", whole(0)),
        ("MaxItems", whole(8)),
    ];
    add(symbols, 90_100, "Bag", &bag, &[("bag", vec![])]);
    // A document names each thing once, and `add` names a table as its structure.
    for held in &mut symbols.contents {
        if held.id.number() >= 90_000 {
            held.name = [&*held.name, "Rows"].concat().into();
        }
    }
    data.next_symbol = 10_000_000;
    Ok(Authoring::restore(&data).map_err(|error| error.message())?)
}

fn edit(fixture: &mut Fixture, id: SymbolId, edit: WidgetEdit) -> Made<Option<PartId>> {
    Ok(fixture.commit(&Refactor::EditWidget { id, edit })?.part)
}

/// `Screen`, two item grids, the left one of which calls a function of the graph.
fn screen(fixture: &mut Fixture) -> Outcome {
    let chosen = vec![port("at", whole(0))];
    let chosen = fixture.function("chosen", chosen, Vec::new())?;
    let words = fixture.literal_in(chosen.graph, Literal::Text("GRAPH CHOSE".into()))?;
    let print = fixture.place_in(chosen.graph, Kind::Print)?;
    fixture.connect_in(chosen.graph, (words, Pin::Value), (print, Pin::Message))?;
    fixture.connect_in(chosen.graph, (chosen.entry, Pin::Next), (print, Pin::Enter))?;

    let id = fixture.declare(&Refactor::CreateWidget)?;
    let held = fixture.authoring.symbols().content(id);
    let held = held.and_then(|held| held.widget()).ok_or("no widget")?;
    let root = held.nodes.first().ok_or("no root")?.id;
    fixture.commit(&Refactor::Rename {
        id,
        name: "Screen".into(),
    })?;
    for (name, across) in [("Left", 0.0), ("Right", 300.0)] {
        let made = WidgetEdit::Add {
            parent: root,
            at: None,
            class: WidgetClass::ItemGrid,
        };
        let node = edit(fixture, id, made)?.ok_or("nothing was added")?;
        let called = WidgetEdit::Rename {
            node,
            name: name.into(),
        };
        edit(fixture, id, called)?;
        let across = Float::new(across).ok_or("not finite")?;
        let offsets = Edges {
            left: across,
            right: across,
            ..Edges::default()
        };
        let mut properties = Vec::new();
        if offsets != Edges::default() {
            properties.push(WidgetProperty::Offsets(offsets));
        }
        if name == "Left" {
            properties.push(WidgetProperty::CellSize(Some(64)));
            let handled = Some(chosen.id);
            properties.push(WidgetProperty::Handler(
                WidgetSignal::ItemActivated,
                handled,
            ));
        }
        for property in properties {
            edit(fixture, id, WidgetEdit::Set { node, property })?;
        }
    }
    Ok(())
}

/// The library of the game with the driver in it.
fn game() -> Made<Generated> {
    let mut fixture = Fixture::new(0x1716)?;
    screen(&mut fixture)?;
    let authoring = declare(&fixture.authoring)?;
    let input = Input::capture(&authoring, |_| None)?;
    let mut generated = compile(&input)?;
    let driven = [("src/grid_driver.rs", DRIVER), ("src/grid_costs.rs", COSTS)];
    for (path, text) in driven {
        generated.files.push(SourceFile {
            path: String::from(path),
            text: String::from(text),
        });
    }
    let lib = generated.files.iter_mut();
    let lib = { lib }.find(|file| file.path == "src/lib.rs");
    let lib = lib.ok_or("no lib.rs")?;
    lib.text = lib.text.replace(
        "mod functions;\n",
        "mod functions;\nmod grid_costs;\nmod grid_driver;\n",
    );
    Ok(generated)
}

#[test]
fn a_bag_is_shown_and_its_items_are_moved_by_mouse_keys_and_gamepad() -> Outcome {
    let generated = game()?;
    let repository = project::repository();
    let store = Store::open(&repository.join("target/game-store-debug"))?;
    let built = store.build(&generated, Profile::Debug, &AtomicBool::new(false))?;
    let project = repository.join("target/game-project-item-grid");
    launch::clear(&project)?;
    install(&built.generation, &project)?;
    fs::write(project.join("project.godot"), SETTINGS)?;
    fs::write(project.join("main.tscn"), SCENE)?;
    let run = project::Running::start(&project, "engine.log", &["--quit-after", "600"])?;
    let said = run.finished()?;
    let errors: Vec<&str> = said.lines().filter(|l| l.starts_with("ERROR:")).collect();
    // The one error is the cell size that is refused.
    assert_eq!(errors.len(), 1, "{errors:?}\n{said}");
    assert!(
        said.contains("the cell of an item grid is from 8 to 512"),
        "{said}"
    );
    let told: Vec<&str> = said
        .lines()
        .skip_while(|line| !line.starts_with("READS"))
        .filter(|line| {
            !line.starts_with("WARNING:") && !line.starts_with("ERROR:") && !line.starts_with(' ')
        })
        .collect();
    // The side the game starts with is the one the tools say.
    let cell = ["CELL ", &ITEM_CELL.to_string()].concat();
    let expected = [
        "READS (4, 3) (2, 1) res://sword.tres [P: (2, 2), S: (124, 60)] [P: (0, 0), S: (0, 0)]",
        "SIZES (256, 192) (192, 144)",
        "MOVED right true",
        "CROSSED gone | 1 1 2 1 false 1",
        "REFUSED left",
        "BLOCKED 1 1 2 1 false 1",
        "MOVED left true",
        "TURNED 0 0 1 2 true 1 | gone",
        "MOVED left true",
        "WITHIN 1 1 1 2 true 1",
        "MOVED left true",
        "MERGED 3 2 1 1 false 2",
        "KEPT true 0 0 1 2 true 1",
        "GRAPH CHOSE",
        "ACTIVATED left",
        "OUTSIDE 0 0 1 2 true 1",
        "LOCKED 0 0 1 2 true 1 | 0 0 1 1 false 1",
        "CURSOR true",
        "CARRIED 0 0 1 2 true 1",
        "MOVED left true",
        "PLACED 1 0 2 1 false 1",
        "CANCELLED 1 0 2 1 false 1",
        "HIDDEN 1 0 2 1 false 1",
        "FOCUS true",
        "MOVED right true",
        "ACROSS gone | 2 1 2 1 false 1",
        "REFUSED right",
        "CHANGED 2 1 2 1 false 1",
        "REFUSED right",
        "OUT 2 1 2 1 false 1",
        "MOVED right true",
        "PAD 2 2 2 1 false 1",
        "ACTIVATED right",
        cell.as_str(),
        "FOCUSED false",
        "FOCUSED true",
        "REFUSED right",
        "LOADED 3 1 1 1 false 1",
        "DRAWN 0 0",
        "MOTION 0",
        "KEYS 0",
        "DRAGGING 0",
        "EMPTY Some(-1)",
        "DONE",
    ];
    assert_eq!(told, expected, "{said}");
    assert!(said.contains("no picture res://lost.png"), "{said}");

    // The preview of the editor lays the grids out as the plain controls they inherit.
    builder::add_development(&project, &[])?;
    fs::write(
        project.join("preview.tscn"),
        "[gd_scene format=3]\n\n[node name=\"Preview\" type=\"FrameworksPreview\"]\n",
    )?;
    let view = ViewSize {
        width: 800,
        height: 600,
    };
    let cancel = AtomicBool::new(false);
    let laid = builder::preview_layout(&launch::godot()?, &project, "Screen", view, &cancel)?;
    for path in ["Left", "Right"] {
        let found = laid.controls.iter().find(|held| held.path == path);
        let class = found.map(|held| held.class.as_str());
        assert_eq!(class, Some("Control"), "{path}");
    }
    Ok(())
}
