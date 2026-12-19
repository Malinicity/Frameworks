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

const PLAY: &str = r#"extends SceneTree

func ints(items) -> Array[int]:
	var all: Array[int] = []
	all.assign(items)
	return all

func words(items) -> Array[String]:
	var all: Array[String] = []
	all.assign(items)
	return all

func _initialize():
	var w = Words.new()
	print("SIZE ", w.length_text("añ☃"), " ", w.find_text("añ☃ñ", "☃"), w.find_text_1("añ", "z"))
	print("CASE ", w.upper_text("añ"), w.lower_text("ÑB"), "[", w.trim_text(" a b "), "]")
	print("PART ", w.slice_text("añ☃b", 1, 3), "|", w.slice_text("abc", -4, 99), "|", w.slice_text("abc", 2, 1), "|")
	print("SPLIT ", w.split_text("a,b,,c", ","), w.split_text("añ", ""), w.join_texts(words(["a", "b"]), "-"))
	print("SWAP ", w.substitute_text("a-b-a", "a", "xa"), " ", w.substitute_text("ab", "", "z"))
	print("PAD ", w.pad_start_text("7", 3, "0"), w.pad_end_text("ñ", 4, ".-"), w.pad_start_text("long", 2, "0"))
	print("ENDS ", w.starts_with_text("abc", "ab"), w.ends_with_text("abc", "ab"), w.contains_text("abc", "bc"))
	print("FILL ", w.fill_text("{0} of {1} {2} {x} {", words(["{1}", "b"])), "|", w.format_two("{1}{0}", "a", "b"))
	print("WHOLE ", w.to_integer_text(" -12 "), w.to_integer_text_1("12a"), w.to_integer_text_1("99999999999999999999"))
	print("REAL ", w.to_float_text("1e3"), w.to_float_text_1("inf"), w.to_float_text_1("NaN"))
	print("SHOW ", w.show_float(1.0) == str(1.0), w.show_bool(true), w.show_vector(Vector2(1, 2)) == str(Vector2(1, 2)), w.show_whole(-3))
	print("NAME ", w.to_name_text("jump") == &"jump", " ", w.to_path_text("../A") == ^"../A")
	var list = ints([3, 1, 2, 1])
	print("LIST ", w.sort_list(list), w.reverse_list(list), w.slice_list(list, 1, 3), w.find_list(list, 2), w.find_list_1(list, 9))
	print("ENDS ", w.first_list(list), w.last_list(list), w.first_list_1(ints([])), w.first_list(ints([])))
	print("BOTH ", w.concatenate_list(list, ints([9])), " ", list)
	var mixed = w.shuffle_list(ints(range(20)), 7)
	print("MIXED ", mixed == w.shuffle_list(ints(range(20)), 7), mixed != ints(range(20)), w.sort_list(mixed) == ints(range(20)))
	print("MAKE ", w.make_three(4, 5, 6))
	print("MAP ", w.map(list, 10), w.map(ints([]), 10))
	print("FILTER ", w.filter(list, 1), " ", w.any(list, 2), w.any(list, 3), w.all(list, 0), w.all(list, 1), w.all(ints([]), 1))
	print("REDUCE ", w.reduce(list, 100))
	print("SORT ", w.sort(words(["ccc", "a", "bb", "b", "dd"])))
	print("BROKEN ", w.broken(ints([1, 0, 2])))
	var callable: Callable = w.bound()
	print("CALL ", callable.is_valid(), callable.get_method(), callable.call(20))
	w.free()
	print("GONE ", callable.is_valid())
	quit()
"#;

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
        "MIXED truetruetrue",
        "MAKE [4, 5, 6]",
        "MAP [30, 10, 20, 10][]",
        "FILTER [3, 2] truefalsetruefalsetrue",
        "REDUCE 93",
        "SORT [\"a\", \"b\", \"bb\", \"dd\", \"ccc\"]",
        "BROKEN []",
        "CALL truehalved10",
        "GONE false",
    ];
    play(&generated, "words", (PLAY, &lines))
}

const SAY: &str = r#"extends SceneTree
func _initialize():
	var l = Labels.new()
	l.say_fixed()
	print("FIXED ", l.editor_description == "a \"quoted\" \\ line\nnext", " ", l.get_meta("held"))
	l.say_given("from outside")
	print("GIVEN ", l.editor_description)
	print("BOTH ", l.say_both(), " ", l.editor_description)
	print("KEPT ", l.say_kept(), " ", l.editor_description)
	l.say_fixed()
	l.say_fixed()
	print("AGAIN ", l.editor_description.ends_with("next"), " ", l.say_there())
	l.free()
	quit()
"#;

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
        let printed = desk.run_of(&made, "game-project-texts", SAY, &[], profile)?;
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
