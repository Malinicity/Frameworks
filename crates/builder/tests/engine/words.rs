//! Operations over texts and lists, functions over a list, values put
//! together from several and functions as values, as the engine sees them.

use crate::desk::Desk;
use crate::promises::play;
use crate::support::{Fixture, Made, Outcome, port};
use builder::Profile;
use compiler::{Input, compile};
use visual::authoring::{Refactor, Usage};
use visual::graph::{
    Builtin, DataType, Element, Gather, Kind, Literal, Operation, Parts, Pin, Several, SymbolId,
    ValueType,
};
use visual::semantic::{Purity, Receiver};

const TEXT: DataType = DataType::Text;
const LIST: DataType = DataType::List(Element::Integer);

/// For each value that a node of `kind` gives, a function that takes what the
/// node takes and gives that value.
fn expose(fixture: &mut Fixture, class: SymbolId, name: &str, kind: Kind) -> Outcome {
    let contract = fixture
        .authoring
        .symbols()
        .contract(kind, |graph| fixture.authoring.name(graph));
    let contract = contract.as_deref();
    let (takes, gives) = match contract {
        Some(held) => (held.inputs(), held.outputs()),
        None => (kind.inputs(), kind.outputs()),
    };
    let values = |specs: &[visual::graph::PinSpec]| -> Vec<(Pin, DataType)> {
        let data = specs.iter().filter_map(|spec| match spec.ty {
            ValueType::Data(ty) => Some((spec.pin, ty)),
            _ => None,
        });
        data.collect()
    };
    let takes = values(takes);
    for (at, (pin, ty)) in values(gives).into_iter().enumerate() {
        let name = match at {
            0 => String::from(name),
            _ => [name, "_1"].concat(),
        };
        let inputs = takes
            .iter()
            .enumerate()
            .map(|(at, (_, ty))| port(&["a", &at.to_string()].concat(), Literal::default_of(*ty)));
        let out = vec![port("out", Literal::default_of(ty))];
        let mut body = fixture.method(class, &name, inputs.collect(), out)?;
        let graph = body.graph;
        let node = fixture.place_in(graph, kind)?;
        for (at, (wanted, _)) in takes.iter().enumerate() {
            let given = fixture.port_of(body.id, true, at)?;
            fixture.connect_in(graph, (body.entry, given), (node, *wanted))?;
        }
        let ret = fixture.returns(&mut body)?;
        let out = fixture.port_of(body.id, false, 0)?;
        fixture.connect_in(graph, (node, pin), (ret, out))?;
        fixture.connect_in(graph, (body.entry, Pin::Next), (ret, Pin::Enter))?;
    }
    Ok(())
}

/// A pure function `name` that gives what `kind` gives, of what it takes in
/// that order.
fn pure(fixture: &mut Fixture, class: SymbolId, name: &str, kind: Kind) -> Made<SymbolId> {
    expose(fixture, class, name, kind)?;
    let found = fixture
        .authoring
        .symbols()
        .functions
        .last()
        .map(|held| held.id);
    let id = found.ok_or("no function")?;
    let receiver = Receiver::Static;
    fixture.commit(&Refactor::SetReceiver { id, receiver })?;
    let purity = Purity::Pure;
    fixture.commit(&Refactor::SetPurity { id, purity })?;
    Ok(id)
}

fn texts(fixture: &mut Fixture, class: SymbolId) -> Outcome {
    let named = [
        (Operation::Length, "length"),
        (Operation::Contains, "contains"),
        (Operation::Find, "find"),
        (Operation::Slice, "slice"),
        (Operation::Split, "split"),
        (Operation::Substitute, "substitute"),
        (Operation::Upper, "upper"),
        (Operation::Lower, "lower"),
        (Operation::Trim, "trim"),
        (Operation::PadStart, "pad_start"),
        (Operation::PadEnd, "pad_end"),
        (Operation::StartsWith, "starts_with"),
        (Operation::EndsWith, "ends_with"),
        (Operation::Fill, "fill"),
        (Operation::ToInteger, "to_integer"),
        (Operation::ToFloat, "to_float"),
        (Operation::ToName, "to_name"),
        (Operation::ToPath, "to_path"),
    ];
    for (operation, name) in named {
        let name = [name, "_text"].concat();
        expose(fixture, class, &name, Kind::Collection(operation, TEXT))?;
    }
    let shown = [
        (DataType::Float, "show_float"),
        (DataType::Boolean, "show_bool"),
        (DataType::Integer, "show_whole"),
        (DataType::Builtin(Builtin::Vector2), "show_vector"),
    ];
    for (ty, name) in shown {
        expose(fixture, class, name, Kind::Collection(Operation::Show, ty))?;
    }
    let join = Kind::Collection(Operation::Join, DataType::List(Element::Text));
    expose(fixture, class, "join_texts", join)?;
    expose(
        fixture,
        class,
        "format_two",
        Kind::Several(Several::Text(2)),
    )
}

fn lists(fixture: &mut Fixture, class: SymbolId) -> Outcome {
    let named = [
        (Operation::First, "first"),
        (Operation::Last, "last"),
        (Operation::Find, "find"),
        (Operation::Reverse, "reverse"),
        (Operation::Slice, "slice"),
        (Operation::Concatenate, "concatenate"),
        (Operation::Sort, "sort"),
        (Operation::Shuffle, "shuffle"),
    ];
    for (operation, name) in named {
        let name = [name, "_list"].concat();
        expose(fixture, class, &name, Kind::Collection(operation, LIST))?;
    }
    let three = Kind::Several(Several::List(Element::Integer, 3));
    expose(fixture, class, "make_three", three)
}

#[test]
fn texts_lists_and_functions_over_them_give_what_they_say() -> Outcome {
    let mut fixture = Fixture::new(0x3a7)?;
    let class = fixture.class("Words")?;
    texts(&mut fixture, class)?;
    lists(&mut fixture, class)?;
    let work = &mut fixture;
    let times = pure(work, class, "times", Kind::MultiplyInteger)?;
    let above = Kind::Relate(visual::graph::Relation::Greater, DataType::Integer);
    let above = pure(work, class, "above", above)?;
    let less = pure(work, class, "less", Kind::SubtractInteger)?;
    let size = pure(
        work,
        class,
        "size",
        Kind::Collection(Operation::Length, TEXT),
    )?;
    let gathered = [
        ("map", Gather::Map, times),
        ("filter", Gather::Filter, above),
        ("any", Gather::Any, above),
        ("all", Gather::All, above),
        ("reduce", Gather::Reduce, less),
        ("sort", Gather::Sort, size),
    ];
    for (name, gather, function) in gathered {
        expose(work, class, name, Kind::Gather(gather, function))?;
    }
    // Ten over each item: the one that is zero faults.
    let mut under = work.method(
        class,
        "under",
        vec![port("item", Literal::Integer(0))],
        vec![port("out", Literal::Integer(0))],
    )?;
    let graph = under.graph;
    let node = work.place_in(graph, Kind::DivideInteger)?;
    let ten = work.literal_in(graph, Literal::Integer(10))?;
    let item = work.port_of(under.id, true, 0)?;
    work.connect_in(graph, (ten, Pin::Value), (node, Pin::Left))?;
    work.connect_in(graph, (under.entry, item), (node, Pin::Right))?;
    let ret = work.returns(&mut under)?;
    let out = work.port_of(under.id, false, 0)?;
    work.connect_in(graph, (node, Pin::Result), (ret, out))?;
    work.connect_in(graph, (under.entry, Pin::Next), (ret, Pin::Enter))?;
    let id = under.id;
    let receiver = Receiver::Static;
    work.commit(&Refactor::SetReceiver { id, receiver })?;
    let purity = Purity::Pure;
    work.commit(&Refactor::SetPurity { id, purity })?;
    expose(work, class, "broken", Kind::Gather(Gather::Map, id))?;

    let instance = work.method(
        class,
        "halved",
        vec![port("item", Literal::Integer(0))],
        vec![port("out", Literal::Integer(0))],
    )?;
    let mut halved = instance;
    let graph = halved.graph;
    let node = work.place_in(graph, Kind::DivideInteger)?;
    let two = work.literal_in(graph, Literal::Integer(2))?;
    let item = work.port_of(halved.id, true, 0)?;
    work.connect_in(graph, (halved.entry, item), (node, Pin::Left))?;
    work.connect_in(graph, (two, Pin::Value), (node, Pin::Right))?;
    let ret = work.returns(&mut halved)?;
    let out = work.port_of(halved.id, false, 0)?;
    work.connect_in(graph, (node, Pin::Result), (ret, out))?;
    work.connect_in(graph, (halved.entry, Pin::Next), (ret, Pin::Enter))?;
    let callable = Literal::default_of(DataType::Builtin(Builtin::Callable));
    let mut bound = work.method(class, "bound", vec![], vec![port("out", callable)])?;
    let graph = bound.graph;
    let node = work.place_in(graph, Kind::Reference(halved.id))?;
    let ret = work.returns(&mut bound)?;
    let out = work.port_of(bound.id, false, 0)?;
    work.connect_in(graph, (node, Pin::Result), (ret, out))?;
    work.connect_in(graph, (bound.entry, Pin::Next), (ret, Pin::Enter))?;

    let input = Input::capture(&fixture.authoring, |_| None)?;
    let generated = compile(&input.against(None))?;
    let lines = [
        "SIZE 3 2false",
        "CASE AÑñb[a b]",
        "PART ñ☃|abc||",
        "SPLIT [\"a\", \"b\", \"\", \"c\"][\"a\", \"ñ\"]a-b",
        "SWAP xa-b-xa ab",
        "PAD 007ñ.-.long",
        "ENDS truefalsetrue",
        "FILL {1} of b {2} {x} {|ba",
        "WHOLE -12falsefalse",
        "REAL 1000.0falsefalse",
        "SHOW truetruetrue-3",
        "NAME true true",
        "LIST [1, 1, 2, 3][1, 2, 1, 3][1, 2]2false",
        "ENDS 31false0",
        "BOTH [3, 1, 2, 1, 9] [3, 1, 2, 1]",
        "MIXED truetruetruetrue",
        "MAKE [4, 5, 6]",
        "MAP [30, 10, 20, 10][]",
        "FILTER [3, 2] truefalsetruefalsetrue",
        "REDUCE 93",
        "SORT [\"a\", \"b\", \"bb\", \"dd\", \"ccc\"]",
        "BROKEN []",
        "CALL truehalved10",
        "GONE false",
    ];
    play(&generated, "words", ("words", &lines))
}

/// A text of the source reaches the engine as the one it keeps; any other
/// text is made for each use.
#[test]
fn a_constant_text_is_given_to_the_engine_once_made() -> Outcome {
    let mut desk = Desk::new(0x7e87)?;
    let class = desk.class("Labels", "Node")?;
    let long = || Literal::Text("a \"quoted\" \\ line\nnext".into());
    let text = |held: &str| Literal::Text(held.into());

    let mut body = desk.fixture.method(class, "say_fixed", vec![], vec![])?;
    let graph = body.graph;
    let said = desk.uses(graph, ("Node", "editor_description"), Usage::Set)?;
    desk.fixed(graph, long(), said, 0)?;
    let meta = desk.uses(graph, ("Object", "set_meta"), Usage::Call)?;
    desk.fixed(
        graph,
        Literal::Builtin(Builtin::StringName, Parts::Text("held".into())),
        meta,
        0,
    )?;
    desk.fixed(graph, text("held text"), meta, 1)?;
    let ret = desk.fixture.returns(&mut body)?;
    desk.chain(graph, &[body.entry, said, meta, ret])?;

    let takes = vec![port("held", text(""))];
    let mut body = desk.fixture.method(class, "say_given", takes, vec![])?;
    let graph = body.graph;
    let said = desk.uses(graph, ("Node", "editor_description"), Usage::Set)?;
    let held = desk.pin(graph, body.entry, true, 0)?;
    desk.give(graph, held, said, 0)?;
    let ret = desk.fixture.returns(&mut body)?;
    desk.chain(graph, &[body.entry, said, ret])?;

    // One value that the engine and the program both read.
    let gives = vec![port("held", text(""))];
    let mut body = desk.fixture.method(class, "say_both", vec![], gives)?;
    let graph = body.graph;
    let value = desk.value(graph, text("both ways"))?;
    let said = desk.uses(graph, ("Node", "editor_description"), Usage::Set)?;
    desk.give(graph, value, said, 0)?;
    let ret = desk.fixture.returns(&mut body)?;
    desk.give(graph, value, ret, 0)?;
    desk.chain(graph, &[body.entry, said, ret])?;

    let gives = vec![port("held", text(""))];
    let mut body = desk.fixture.method(class, "say_kept", vec![], gives)?;
    let kept = desk.fixture.variable(body.id, "word", DataType::Text)?;
    let graph = body.graph;
    let write = desk.put(graph, Kind::Set(kept))?;
    let value = desk.value(graph, text("held in a variable"))?;
    desk.wire(graph, value, (write, Pin::Value))?;
    let read = desk.put(graph, Kind::Get(kept))?;
    let said = desk.uses(graph, ("Node", "editor_description"), Usage::Set)?;
    desk.give(graph, (read, Pin::Value), said, 0)?;
    let ret = desk.fixture.returns(&mut body)?;
    desk.give(graph, (read, Pin::Value), ret, 0)?;
    desk.chain(graph, &[body.entry, write, said, ret])?;

    let gives = vec![port("there", Literal::Boolean(false))];
    let mut body = desk.fixture.method(class, "say_there", vec![], gives)?;
    let graph = body.graph;
    let exists = desk.uses(graph, ("ResourceLoader", "exists"), Usage::Call)?;
    desk.fixed(graph, text("res://none.tres"), exists, 0)?;
    let ret = desk.fixture.returns(&mut body)?;
    let found = desk.pin(graph, exists, true, 0)?;
    desk.give(graph, found, ret, 0)?;
    desk.chain(graph, &[body.entry, exists, ret])?;

    let made = desk.made()?;
    let source: String = made.files.iter().map(|file| file.text.as_str()).collect();
    for (part, times) in [
        (r#"support::gstring("a \"quoted\" \\ line\nnext")"#, 1),
        (r#"support::gstring("held text").to_variant()"#, 1),
        (r#"support::gstring("both ways")"#, 1),
        (r#"support::gstring("res://none.tres")"#, 1),
        ("support::gstring(\"held in a variable\")", 0),
        // Not built where only the engine reads it.
        (r#"String::from("held text")"#, 0),
        (r#"String::from("res://none.tres")"#, 0),
        (r#"String::from("both ways")"#, 1),
    ] {
        assert_eq!(source.matches(part).count(), times, "{part}\n{source}");
    }
    for profile in [Profile::Debug, Profile::Release] {
        let printed = desk.run_of(&made, "game-project-texts", "labels", &[], profile)?;
        for line in [
            "FIXED true held text",
            "GIVEN from outside",
            "BOTH both ways both ways",
            "KEPT held in a variable held in a variable",
            "AGAIN true false",
        ] {
            assert!(printed.contains(line), "{line}\n{printed}");
        }
    }
    Ok(())
}
