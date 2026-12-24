//! What a running Debug build says of the values its frames cannot give, one
//! of every type a graph can hold, and of the instances it ran; and what a
//! frame gives where a state of a tree is entered.

use crate::fixture::{SAY, installed_of, launch_of, lines_with, log, placed, session, within};
use crate::support::{Fixture, Made, Outcome, port};
use compiler::{Generated, Input, Label, Origin, Scalar, compile};
use debugger::{Local, Session, Shown, Stop};
use std::fs;
use std::time::Duration;
use visual::authoring::{Authoring, Refactor};
use visual::catalog::{Availability, Catalog, Owner};
use visual::graph::{
    Builtin, DataType, Element, Float, Key, Kind, Literal, Operation, Parts, Pin, Service, SymbolId,
};
use visual::semantic::{
    Content, Held, Holding, NativeSort, RulePriority, StateTree, TreeRule, TreeTask, TreeValue,
    TreeVariable, TreeWhen,
};

/// The engine class whose objects go with the last that holds them.
fn counted() -> Option<Catalog> {
    let class = |name: &str, lineage: &[&str]| Owner {
        name: name.into(),
        sort: NativeSort::Class,
        holding: Holding::Counted,
        lineage: lineage.iter().map(|held| Box::from(*held)).collect(),
        required: Vec::new(),
        creatable: true,
        availability: Availability::Available,
        help: "".into(),
        members: Vec::new(),
    };
    let owners = Vec::from([class("Object", &[]), class("RefCounted", &["Object"])]);
    Catalog::new("4.8", owners, Vec::new())
}

fn reals(held: &[f64]) -> Parts {
    Parts::Reals(held.iter().filter_map(|held| Float::new(*held)).collect())
}

/// `say` shows one value of each type in `probe`, then `spawn` makes an object
/// that is gone when it returns, then `say` prints.
fn program() -> Made<Generated> {
    let mut fixture = Fixture::new(5)?;
    let (kind, cases) = fixture.enumeration("Kind", &["Small", "Large"])?;
    let large = *cases.get(1).ok_or("no case")?;
    let stats = fixture.declare(&Refactor::CreateStructure)?;
    fixture.commit(&Refactor::Rename {
        id: stats,
        name: "Stats".into(),
    })?;
    let fields = vec![
        port("label", Literal::Text("orc".into())),
        port("level", Literal::Integer(3)),
    ];
    fixture.commit(&Refactor::SetFields { id: stats, fields })?;
    let class = fixture.class("Shell")?;
    let catalog = counted().ok_or("the catalog is not well formed")?;
    let base = catalog.offer_class("RefCounted").ok_or("no RefCounted")?;
    let base = Box::new(base);
    fixture.commit(&Refactor::Extend { class, base })?;
    let greet = fixture.method(class, "greet", vec![], vec![])?;
    print_in(&mut fixture, (greet.graph, greet.entry), "greet")?;

    let inputs = vec![
        port("said", Literal::Text("".into())),
        port(
            "tag",
            Literal::Builtin(Builtin::StringName, Parts::Text("tag".into())),
        ),
        port(
            "at",
            Literal::Builtin(Builtin::Vector3, reals(&[1.0, 2.5, 3.0])),
        ),
        port(
            "tint",
            Literal::Builtin(Builtin::Color, reals(&[1.0, 0.0, 0.5, 1.0])),
        ),
        port(
            "items",
            Literal::List {
                of: Element::Integer,
                items: [1, 2, 3].map(Literal::Integer).into(),
            },
        ),
        port(
            "odds",
            Literal::Map {
                key: Key::Text,
                of: Element::Integer,
                entries: [(Literal::Text("a".into()), Literal::Integer(1))].into(),
            },
        ),
        port(
            "bag",
            Literal::Set {
                of: Key::Integer,
                items: [Literal::Integer(4)].into(),
            },
        ),
        port(
            "size",
            Literal::Case {
                of: kind,
                case: large,
            },
        ),
        port("who", Literal::default_of(DataType::Struct(stats))),
        port("nobody", Literal::Null(class)),
    ];
    let count = port("count", Literal::Integer(0));
    let mut probe = fixture.function("probe", inputs, vec![count])?;
    let said = fixture.port_of(probe.id, true, 0)?;
    // What a statement gives a local is written as well as what a call was
    // given: a variable that is set, and a list grown where it lives.
    let kept = fixture.variable(probe.id, "kept", DataType::Text)?;
    let list = DataType::List(Element::Integer);
    let grown = fixture.variable(probe.id, "grown", list)?;
    let graph = probe.graph;
    let keep = fixture.place_in(graph, Kind::Set(kept))?;
    let get = fixture.place_in(graph, Kind::Get(grown))?;
    let append = fixture.place_in(graph, Kind::Collection(Operation::Append, list))?;
    let one = fixture.literal_in(graph, Literal::Integer(1))?;
    let set = fixture.place_in(graph, Kind::Set(grown))?;
    let print = fixture.place_in(graph, Kind::Print)?;
    let message = fixture.place_in(graph, Kind::Get(kept))?;
    let after = fixture.place_in(graph, Kind::Get(grown))?;
    let length = fixture.place_in(graph, Kind::Collection(Operation::Length, list))?;
    let returns = fixture.returns(&mut probe)?;
    let out = fixture.port_of(probe.id, false, 0)?;
    for (from, to) in [
        ((probe.entry, said), (keep, Pin::Value)),
        ((get, Pin::Value), (append, Pin::Value)),
        ((one, Pin::Value), (append, Pin::Item)),
        ((append, Pin::Result), (set, Pin::Value)),
        ((message, Pin::Value), (print, Pin::Message)),
        ((after, Pin::Value), (length, Pin::Value)),
        ((length, Pin::Result), (returns, out)),
        ((probe.entry, Pin::Next), (keep, Pin::Enter)),
        ((keep, Pin::Next), (set, Pin::Enter)),
        ((set, Pin::Next), (print, Pin::Enter)),
        ((print, Pin::Next), (returns, Pin::Enter)),
    ] {
        fixture.connect_in(graph, from, to)?;
    }

    let spawn = spawning(&mut fixture, class, greet.id)?;
    let text = port("text", Literal::Text("".into()));
    let say = fixture.function("say", vec![text], vec![])?;
    let text = fixture.port_of(say.id, true, 0)?;
    let called = fixture.place_in(say.graph, Kind::Call(probe.id))?;
    fixture.connect_in(say.graph, (say.entry, text), (called, said))?;
    fixture.connect_in(say.graph, (say.entry, Pin::Next), (called, Pin::Enter))?;
    let spawned = fixture.place_in(say.graph, Kind::Call(spawn))?;
    fixture.connect_in(say.graph, (called, Pin::Next), (spawned, Pin::Enter))?;
    let done = fixture.place_in(say.graph, Kind::Print)?;
    let word = fixture.literal_in(say.graph, Literal::Text("done".into()))?;
    fixture.connect_in(say.graph, (word, Pin::Value), (done, Pin::Message))?;
    fixture.connect_in(say.graph, (spawned, Pin::Next), (done, Pin::Enter))?;

    Ok(compile(&Input::capture(&fixture.authoring, |_| None)?)?)
}

fn print_in(
    fixture: &mut Fixture,
    (graph, entry): (visual::document::GraphId, visual::graph::NodeId),
    word: &str,
) -> Outcome {
    let print = fixture.place_in(graph, Kind::Print)?;
    let word = fixture.literal_in(graph, Literal::Text(word.into()))?;
    fixture.connect_in(graph, (word, Pin::Value), (print, Pin::Message))?;
    fixture.connect_in(graph, (entry, Pin::Next), (print, Pin::Enter))?;
    Ok(())
}

fn spawning(fixture: &mut Fixture, class: SymbolId, greet: SymbolId) -> Made<SymbolId> {
    let spawn = fixture.function("spawn", vec![], vec![])?;
    let made = fixture.place_in(spawn.graph, Kind::Service(Service::Create, Some(class)))?;
    let called = fixture.place_in(spawn.graph, Kind::Call(greet))?;
    fixture.connect_in(spawn.graph, (spawn.entry, Pin::Next), (made, Pin::Enter))?;
    fixture.connect_in(spawn.graph, (made, Pin::Next), (called, Pin::Enter))?;
    fixture.connect_in(spawn.graph, (made, Pin::Slot(0)), (called, Pin::Target))?;
    Ok(spawn.id)
}

fn reach(debug: &mut Session) -> Made<Shown> {
    let stop = debug.run(Duration::from_secs(90))?;
    if !matches!(stop, Stop::Breakpoint { .. }) {
        return Err("expected a breakpoint".into());
    }
    Ok(debug.shown().ok_or("the game wrote nothing")?)
}

#[test]
fn every_type_is_written_as_text_and_a_freed_instance_is_told() -> Outcome {
    let held = installed_of(program()?, "values", SAY)?;
    let mut debug = session(&held, None)?;
    debug.follow_values(compiler::VALUES_SYMBOL, compiler::PASSED_SYMBOL);
    let prints = lines_with(&held, "support::print(");
    let probed = within(&held, prints.clone(), "pub fn probe_")?;
    let done = within(&held, prints, "pub fn say_")?;
    for point in probed.into_iter().chain(done) {
        debug.add_breakpoint(point)?;
    }

    let shown = reach(&mut debug)?;
    debug.stack()?;
    let Local::Known(frame) = debug.local_of(0, "_shown_frame", 8) else {
        return Err("the activation has no number".into());
    };
    let readable = held.generated.map.readable.iter();
    let probe = readable
        .into_iter()
        .find(|held| held.values.iter().any(|value| value.ty == "Stats"))
        .ok_or("nothing of probe is offered")?;
    let written: Vec<(&str, &str)> = (0..)
        .zip(&probe.values)
        .filter(|(_, value)| value.scalar.is_none())
        .filter_map(|(at, value)| {
            let found = shown.value(frame, at)?;
            Some((value.ty.as_str(), found.text.as_str()))
        })
        .collect();
    let expected = [
        ("String", "\"hello from the graph\""),
        ("StringName", "&\"tag\""),
        ("Vector3", "(1, 2.5, 3)"),
        ("Color", "(1, 0, 0.5, 1)"),
        ("Array[int]", "[1, 2, 3]"),
        ("Dictionary[String, int]", "{\"a\": 1}"),
        ("Set[int]", "{4}"),
        ("Kind", "Kind.Large"),
        ("Stats", "Stats { label: \"orc\", level: 3 }"),
        ("Shell", "null"),
    ];
    for wanted in expected {
        assert!(written.contains(&wanted), "{wanted:?} in {written:?}");
    }
    assert!(shown.steps > 0);
    let variables: Vec<&str> = (0..)
        .zip(&probe.values)
        .filter(|(_, value)| matches!(value.label, Label::Variable(_)))
        .filter_map(|(at, _)| Some(shown.value(frame, at)?.text.as_str()))
        .collect();
    for wanted in ["\"hello from the graph\"", "[1]"] {
        assert!(variables.contains(&wanted), "{wanted} in {variables:?}");
    }

    let shown = reach(&mut debug)?;
    let lived: Vec<(&str, bool)> = shown
        .instances
        .iter()
        .filter_map(|held_one| {
            let class = usize::try_from(held_one.class).ok()?;
            let class = held.generated.map.classes.get(class)?;
            Some((class.name.as_str(), held_one.alive))
        })
        .collect();
    assert_eq!(lived, [("Shell", false)]);
    Ok(())
}

/// A tree of a flag, a whole and a number: `Root` enters `Set`, which writes
/// the three and leaves for `Read`.
fn lever() -> Made<(Generated, Vec<u32>)> {
    const EMPTY: &str = "frameworks-document 12\ncatalog core 1\n\
        document f62d2b40c0af875c2a246bfc84632dc1\ngraphs next=1\nsymbols next=1\n\
        graph 0 \"Event Graph\"\ncounters nodes=0 edges=0 frames=0\nlayout\nend graph\n\
        end document\n";
    let number = |held| Float::new(held).ok_or("not a number");
    let mut tree = StateTree::new();
    for (name, start) in [
        ("open", TreeValue::Flag(true)),
        ("count", TreeValue::Whole(7)),
        ("level", TreeValue::Number(number(2.5)?)),
    ] {
        tree.variables.push(TreeVariable {
            id: 0,
            name: name.into(),
            start,
        });
    }
    let set = tree.add_child(0).ok_or("no state")?;
    let read = tree.add_child(0).ok_or("no state")?;
    let state = tree.states.get_mut(set).ok_or("no state")?;
    for (variable, add, value) in [(0, false, 0.0), (1, true, 5.0), (2, false, -1.25)] {
        state.tasks.push(TreeTask::Write {
            variable,
            add,
            value: number(value)?,
        });
    }
    state.rules.push(TreeRule {
        id: 0,
        when: TreeWhen::Succeeded,
        to: u16::try_from(read)?,
        priority: RulePriority::Normal,
        reselect: false,
    });
    assert!(tree.number(), "the tree could not be numbered");
    let variables = tree.variables.iter().map(|held| held.id).collect();
    let mut data = visual::document::decode(EMPTY).map_err(|_| "it does not decode")?;
    data.symbols.contents.push(Content {
        id: SymbolId::new(data.next_symbol),
        name: "Lever".into(),
        what: Held::StateTree(tree),
    });
    data.next_symbol += 1;
    let authoring = Authoring::restore(&data).map_err(|_| "it does not restore")?;
    let input = Input::capture(&authoring, |_| None)?;
    Ok((compile(&input)?, variables))
}

#[test]
fn the_variables_of_a_tree_are_read_where_a_state_is_entered() -> Outcome {
    let (generated, variables) = lever()?;
    let held = installed_of(generated, "tree_values", SAY)?;
    // The tree is run by a node of a scene, not by the loop of the consumers.
    fs::write(
        held.project.join("project.godot"),
        "config_version=5\n\n[application]\nrun/main_scene=\"res://run.tscn\"\n",
    )?;
    fs::write(
        held.project.join("run.tscn"),
        "[gd_scene format=3]\n\n[node name=\"Run\" type=\"Node\"]\n\n\
         [node name=\"Tree\" type=\"StateTreeRunner\" parent=\".\"]\ntree_name = \"Lever\"\n",
    )?;
    let mut launch = launch_of(&held, None)?;
    launch
        .arguments
        .extend(["--quit-after".into(), "60".into()]);
    let mut debug = Session::launch(&launch)?;
    let map = &held.generated.map;
    let mut entries = Vec::new();
    for position in held.generated.positions() {
        let Some(Origin::State { state, .. }) = map.sites.get(position.site) else {
            continue;
        };
        let readable = map
            .readable
            .iter()
            .find(|held| held.stops.contains_key(&position.site))
            .ok_or("nothing is offered at a state")?;
        // Each variable by the local and the size the editor reads it with.
        let mut locals = Vec::new();
        for identity in &variables {
            let label = Label::Variable(SymbolId::new(*identity));
            let value = readable
                .values
                .iter()
                .find(|value| value.label == label)
                .ok_or("a variable is not offered")?;
            let size = match value.scalar.ok_or("not a scalar")? {
                Scalar::Boolean => 1,
                Scalar::Integer | Scalar::Float => 8,
            };
            locals.push((value.local.clone(), size));
        }
        let line = position.line;
        debug.add_breakpoint(placed(&held, position))?;
        entries.push((*state, line, locals));
    }
    assert_eq!(entries.len(), 3, "{entries:?}");

    let words = |flag: u64, whole: u64, number: f64| {
        [flag, whole, number.to_bits()].map(Local::Known).to_vec()
    };
    let declared = words(1, 7, 2.5);
    let written = words(0, 12, -1.25);
    for (entered, wanted) in [(0, &declared), (1, &declared), (2, &written)] {
        let stop = debug.run(Duration::from_secs(90))?;
        let Stop::Breakpoint { frame, .. } = &stop else {
            return Err("expected a breakpoint".into());
        };
        let (state, _, locals) = entries
            .iter()
            .find(|(_, line, _)| frame.line == Some(*line))
            .ok_or("stopped at no state")?;
        assert_eq!(*state, entered, "{frame:?}");
        debug.stack()?;
        let found: Vec<Local> = locals
            .iter()
            .map(|(local, size)| debug.local_of(0, local, *size))
            .collect();
        assert_eq!(&found, wanted, "state {entered}, locals {locals:?}");
    }
    assert_eq!(debug.run(Duration::from_secs(90))?, Stop::Exited(0));
    let seen = log(&held.project)?;
    assert!(!seen.contains("ERROR"), "{seen}");
    Ok(())
}
