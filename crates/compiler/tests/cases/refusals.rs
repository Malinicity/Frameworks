//! What the compiler refuses, and says so: nothing is dropped silently.

use super::support::{Fixture, Made, Outcome, port};
use compiler::{Input, Origin, Reason, compile};
use visual::authoring::{Authoring, Refactor};
use visual::document::{DocumentData, GraphId};
use visual::graph::{DataType, Edit, Float, GraphError, Kind, Literal, NodeId, Pin, Service};
use visual::semantic::{Access, Exported, Scope};

/// The identifier the compiler refuses `fixture` with.
fn refused(fixture: &Fixture) -> Made<(String, Option<Origin>)> {
    let input = Input::capture(&fixture.authoring, |_| None);
    let told = match input {
        Ok(input) => compile(&input).err().ok_or("it compiled")?,
        Err(told) => told,
    };
    let refusal = told.all().first().ok_or("nothing was said")?.clone();
    let id = match refusal.reason {
        Reason::Finding(code) => String::from(code.id()),
        other => String::from(other.id()),
    };
    Ok((id, refusal.origin))
}

fn float() -> visual::authoring::PortDraft {
    port("value", Literal::Float(Float::default()))
}

/// A function with one float result fed by `kind`, a node with no input.
fn fed_by(kind: Kind) -> Made<(Fixture, NodeId)> {
    let mut fixture = Fixture::new(3)?;
    let mut f = fixture.function("read", vec![], vec![float()])?;
    let ret = fixture.returns(&mut f)?;
    let out = fixture.port_of(f.id, false, 0)?;
    let node = fixture.place_in(f.graph, kind)?;
    fixture.connect_in(f.graph, (node, Pin::Value), (ret, out))?;
    fixture.connect_in(f.graph, (f.entry, Pin::Next), (ret, Pin::Enter))?;
    Ok((fixture, node))
}

#[test]
fn sample_gameplay_nodes_are_refused_at_the_node() -> Outcome {
    let (fixture, node) = fed_by(Kind::Health)?;
    let (id, origin) = refused(&fixture)?;
    assert_eq!(id, "FC0003");
    assert!(matches!(origin, Some(Origin::Node { node: held, .. }) if held == node));
    Ok(())
}

#[test]
fn a_constant_without_a_value_is_refused() -> Outcome {
    let (fixture, _) = fed_by(Kind::Constant)?;
    assert_eq!(refused(&fixture)?.0, "FC0005");
    Ok(())
}

#[test]
fn a_comparison_that_states_no_operator_is_refused() -> Outcome {
    let mut fixture = Fixture::new(3)?;
    let mut f = fixture.function("test", vec![], vec![port("ok", Literal::Boolean(false))])?;
    let ret = fixture.returns(&mut f)?;
    let out = fixture.port_of(f.id, false, 0)?;
    let compare = fixture.place_in(f.graph, Kind::Compare)?;
    fixture.connect_in(f.graph, (compare, Pin::Result), (ret, out))?;
    fixture.connect_in(f.graph, (f.entry, Pin::Next), (ret, Pin::Enter))?;
    assert_eq!(refused(&fixture)?.0, "FC0004");
    Ok(())
}

#[test]
fn nodes_outside_any_function_are_refused_instead_of_dropped() -> Outcome {
    let mut fixture = Fixture::new(3)?;
    let main = visual::document::GraphId::new(0);
    fixture.place_in(main, Kind::Print)?;
    assert_eq!(refused(&fixture)?.0, "FC0014");
    Ok(())
}

#[test]
fn a_wait_that_a_function_can_reach_is_refused_by_the_analysis() -> Outcome {
    let mut fixture = Fixture::new(3)?;
    let f = fixture.function("pause", vec![], vec![])?;
    let wait = fixture.place_in(f.graph, Kind::Delay)?;
    fixture.connect_in(f.graph, (f.entry, Pin::Next), (wait, Pin::Enter))?;
    assert_eq!(refused(&fixture)?.0, "FW0027");
    Ok(())
}

#[test]
fn a_wait_on_the_path_of_an_event_function_entry_is_refused() -> Outcome {
    let mut fixture = Fixture::new(3)?;
    let class = fixture.class("Timer")?;
    let signal = fixture.signal(class, "done", vec![])?;
    let f = fixture.method(class, "run", vec![], vec![])?;
    let handler = fixture.place_in(f.graph, Kind::Handler(signal))?;
    let wait = fixture.place_in(f.graph, Kind::Delay)?;
    fixture.connect_in(f.graph, (f.entry, Pin::Next), (wait, Pin::Enter))?;
    let other = fixture.place_in(f.graph, Kind::Delay)?;
    fixture.connect_in(f.graph, (handler, Pin::Next), (other, Pin::Enter))?;
    assert_eq!(refused(&fixture)?.0, "FC0007");
    Ok(())
}

#[test]
fn a_signal_of_the_document_has_no_instance_to_emit_it() -> Outcome {
    let mut fixture = Fixture::new(3)?;
    let signal = fixture.declare(&Refactor::CreateSignal { owner: None })?;
    let f = fixture.function("shout", vec![], vec![])?;
    let emit = fixture.place_in(f.graph, Kind::Emit(signal))?;
    fixture.connect_in(f.graph, (f.entry, Pin::Next), (emit, Pin::Enter))?;
    assert_eq!(refused(&fixture)?.0, "FC0012");
    Ok(())
}

#[test]
fn a_variable_of_the_document_has_no_instance_to_live_in() -> Outcome {
    let mut fixture = Fixture::new(3)?;
    let scope = Scope::Member;
    let variable = fixture.declare(&Refactor::CreateVariable {
        scope,
        ty: DataType::Float,
    })?;
    let mut f = fixture.function("read", vec![], vec![float()])?;
    let ret = fixture.returns(&mut f)?;
    let out = fixture.port_of(f.id, false, 0)?;
    let get = fixture.place_in(f.graph, Kind::Get(variable))?;
    fixture.connect_in(f.graph, (get, Pin::Value), (ret, out))?;
    fixture.connect_in(f.graph, (f.entry, Pin::Next), (ret, Pin::Enter))?;
    assert_eq!(refused(&fixture)?.0, "FC0011");
    // One that nothing writes is the same wherever it is read.
    let access = Access::ReadOnly;
    fixture.commit(&Refactor::SetAccess {
        id: variable,
        access,
    })?;
    let value = Literal::Float(Float::new(7.0).ok_or("not finite")?);
    fixture.commit(&Refactor::SetDefault {
        id: variable,
        value,
    })?;
    let input = Input::capture(&fixture.authoring, |_| None)?.against(None);
    let built = compile(&input)?;
    assert!(built.files.iter().any(|file| file.text.contains("7.0_f64")));
    Ok(())
}

#[test]
fn a_class_is_generated_with_what_it_inherits() -> Outcome {
    let mut fixture = Fixture::new(3)?;
    let base = fixture.class("Base")?;
    let derived = fixture.class("Derived")?;
    fixture.commit(&Refactor::Reparent {
        class: derived,
        base: Some(base),
    })?;
    let built =
        compiler::compile(&compiler::Input::capture(&fixture.authoring, |_| None)?.against(None))?;
    let mut files = built.files.iter();
    let classes = files.find(|file| file.path == "src/classes.rs");
    let classes = &classes.ok_or("no classes")?.text;
    assert_eq!(classes.matches("#[class(").count(), 2);
    Ok(())
}

#[test]
fn a_loop_entered_at_two_nodes_is_refused_as_irreducible() -> Outcome {
    let mut fixture = Fixture::new(3)?;
    let mut f = fixture.function("tangle", vec![port("go", Literal::Boolean(false))], vec![])?;
    let go = fixture.port_of(f.id, true, 0)?;
    let done = fixture.returns(&mut f)?;
    let g = f.graph;
    let (entry, first, second) = (
        fixture.place_in(g, Kind::Branch)?,
        fixture.place_in(g, Kind::Branch)?,
        fixture.place_in(g, Kind::Branch)?,
    );
    for branch in [entry, first, second] {
        fixture.connect_in(g, (f.entry, go), (branch, Pin::Condition))?;
    }
    fixture.connect_in(g, (f.entry, Pin::Next), (entry, Pin::Enter))?;
    fixture.connect_in(g, (entry, Pin::True), (first, Pin::Enter))?;
    fixture.connect_in(g, (entry, Pin::False), (second, Pin::Enter))?;
    fixture.connect_in(g, (first, Pin::True), (second, Pin::Enter))?;
    fixture.connect_in(g, (first, Pin::False), (done, Pin::Enter))?;
    fixture.connect_in(g, (second, Pin::True), (first, Pin::Enter))?;
    fixture.connect_in(g, (second, Pin::False), (done, Pin::Enter))?;
    assert_eq!(refused(&fixture)?.0, "FC0008");
    Ok(())
}

/// A document whose functions carry `names`, each of which only prints.
fn named_functions(names: &[&str]) -> Made<Fixture> {
    let mut fixture = Fixture::new(3)?;
    for name in names {
        let f = fixture.function(name, vec![], vec![])?;
        let print = fixture.place_in(f.graph, Kind::Print)?;
        fixture.connect_in(f.graph, (f.entry, Pin::Next), (print, Pin::Enter))?;
    }
    Ok(fixture)
}

#[test]
fn a_name_the_engine_would_see_rewritten_is_refused() -> Outcome {
    for name in ["d\u{ed}a", "\u{3a9}mega"] {
        let fixture = named_functions(&[name])?;
        let (id, origin) = refused(&fixture)?;
        assert_eq!(id, "FC0015", "{name}");
        assert!(origin.is_some(), "{name} should say which declaration");
    }
    Ok(())
}

#[test]
fn a_function_cannot_take_the_name_of_a_method_the_facade_adds() -> Outcome {
    for name in ["fault_kind", "fault_site"] {
        let fixture = named_functions(&[name])?;
        assert_eq!(refused(&fixture)?.0, "FC0015", "{name}");
    }
    Ok(())
}

#[test]
fn two_names_the_engine_would_see_as_one_are_refused() -> Outcome {
    // `type` is a word of Rust, so it is `type_` for the engine; so is `type_`.
    let fixture = named_functions(&["type", "type_"])?;
    assert_eq!(refused(&fixture)?.0, "FC0015");
    Ok(())
}

#[test]
fn a_function_called_like_a_word_of_rust_is_compiled() -> Outcome {
    let fixture = named_functions(&["type"])?;
    let input = Input::capture(&fixture.authoring, |_| None)?;
    let generated = compile(&input)?;
    let facade = generated
        .files
        .iter()
        .find(|file| file.path == "src/facade.rs")
        .ok_or("no facade")?;
    assert!(facade.text.contains("fn type_("), "{}", facade.text);
    Ok(())
}

/// A word of Rust is not one of Godot: a scene stores an export by the name
/// its author gave it.
#[test]
fn an_export_called_like_a_word_of_rust_keeps_its_name_in_godot() -> Outcome {
    let mut fixture = Fixture::new(3)?;
    let class = fixture.class("Screen")?;
    let id = fixture.member(class, "box", DataType::Integer, Literal::Integer(1))?;
    let export = Some(Box::new(Exported::named("box")));
    fixture.commit(&Refactor::SetExport { id, export })?;
    let generated = compile(&Input::capture(&fixture.authoring, |_| None)?)?;
    let text: String = generated
        .files
        .iter()
        .map(|file| file.text.as_str())
        .collect();
    let renamed: Vec<&str> = text
        .match_indices("rename = box")
        .filter_map(|(at, _)| text.get(at..at + "rename = box".len() + 1))
        .collect();
    assert_eq!(renamed, ["rename = box)"]);
    Ok(())
}

/// A function of one integer whose result is `a + a + … + a`, `links` times:
/// a chain of pure nodes that lowering works out one inside the other.
fn chained(links: usize) -> Made<Fixture> {
    let int = |name: &str| port(name, Literal::Integer(0));
    let mut fixture = Fixture::new(5)?;
    let mut f = fixture.function("chain", vec![int("a")], vec![int("r")])?;
    let ret = fixture.returns(&mut f)?;
    let input = fixture.port_of(f.id, true, 0)?;
    let out = fixture.port_of(f.id, false, 0)?;
    let mut previous = (f.entry, input);
    for _ in 0..links {
        let node = fixture.place_in(f.graph, Kind::AddInteger)?;
        fixture.connect_in(f.graph, previous, (node, Pin::Left))?;
        fixture.connect_in(f.graph, (f.entry, input), (node, Pin::Right))?;
        previous = (node, Pin::Result);
    }
    fixture.connect_in(f.graph, previous, (ret, out))?;
    fixture.connect_in(f.graph, (f.entry, Pin::Next), (ret, Pin::Enter))?;
    Ok(fixture)
}

#[test]
fn a_chain_of_pure_nodes_longer_than_the_compiler_can_follow_is_refused_at_a_node() -> Outcome {
    // Compiled on a thread with the smallest stack a program may have: the
    // refusal must come from the bound, not from the stack.
    let outcome = std::thread::Builder::new()
        .stack_size(1024 * 1024)
        .spawn(|| -> Result<(String, bool), String> {
            let held = chained(1_200).map_err(|error| error.to_string())?;
            let (id, origin) = refused(&held).map_err(|error| error.to_string())?;
            Ok((id, matches!(origin, Some(Origin::Node { .. }))))
        })?
        .join()
        .map_err(|_| "the compiler overflowed its stack")??;
    assert_eq!(outcome, (String::from("FC0009"), true));
    Ok(())
}

#[test]
fn a_chain_within_the_bound_compiles() -> Outcome {
    let fixture = chained(300)?;
    let input = Input::capture(&fixture.authoring, |_| None)?;
    compile(&input)?;
    Ok(())
}

#[test]
fn an_untyped_function_node_is_refused_at_the_node_and_never_compiled_to_a_stub() -> Outcome {
    let mut fixture = Fixture::new(3)?;
    let mut f = fixture.function("go", vec![], vec![])?;
    let ret = fixture.returns(&mut f)?;
    let node = fixture.place_in(f.graph, Kind::Function)?;
    fixture.connect_in(f.graph, (f.entry, Pin::Next), (node, Pin::Enter))?;
    fixture.connect_in(f.graph, (node, Pin::Next), (ret, Pin::Enter))?;
    let (id, origin) = refused(&fixture)?;
    assert_eq!(id, "FC0006");
    assert!(matches!(origin, Some(Origin::Node { node: held, .. }) if held == node));
    Ok(())
}

/// Change the stored document as no command would, and read it again.
fn rewrite(fixture: &mut Fixture, change: impl FnOnce(&mut DocumentData)) -> Outcome {
    let mut data = fixture.authoring.snapshot().map_err(GraphError::message)?;
    change(&mut data);
    let restored = Authoring::restore(&data);
    fixture.authoring = restored.map_err(|error| error.message())?;
    Ok(())
}

#[test]
fn a_signal_parameter_the_engine_cannot_carry_is_refused_at_its_declaration() -> Outcome {
    let mut fixture = Fixture::new(3)?;
    let class = fixture.class("Hero")?;
    let of = fixture.declare(&Refactor::CreateStructure)?;
    let whole = Literal::Record {
        of,
        fields: Box::new([]),
    };
    let plain = port("wound", Literal::Integer(0));
    let signal = fixture.signal(class, "hurt", vec![plain])?;
    // No command gives a signal such a parameter; a stored document can.
    rewrite(&mut fixture, |data| {
        let signals = data.symbols.signals.iter_mut();
        for port in signals.flat_map(|held| &mut held.parameters) {
            port.default = whole.clone();
        }
    })?;
    let (id, origin) = refused(&fixture)?;
    assert_eq!(id, "FC0013");
    assert!(matches!(origin, Some(Origin::Declaration { symbol, .. }) if symbol == signal));
    Ok(())
}

/// The engine knows a signal by the name of its Rust function, which is
/// spelled in snake case, so a signal named otherwise is refused instead of
/// being spelled differently from what the author wrote.
#[test]
fn a_signal_named_otherwise_than_in_snake_case_is_refused() -> Outcome {
    let mut fixture = Fixture::new(3)?;
    let class = fixture.class("Actor")?;
    fixture.signal(class, "hit", vec![])?;
    // No command names a signal so; a stored document can.
    rewrite(&mut fixture, |data| {
        for signal in &mut data.symbols.signals {
            signal.name = "Hit".into();
        }
    })?;
    let (id, origin) = refused(&fixture)?;
    assert_eq!(id, "FC0015");
    assert!(origin.is_some());
    Ok(())
}

#[test]
fn a_handler_of_a_signal_of_the_document_has_no_instance_to_run_as() -> Outcome {
    let mut fixture = Fixture::new(3)?;
    let signal = fixture.declare(&Refactor::CreateSignal { owner: None })?;
    let f = fixture.function("hear", vec![], vec![])?;
    let handler = fixture.place_in(f.graph, Kind::Handler(signal))?;
    let print = fixture.place_in(f.graph, Kind::Print)?;
    let text = fixture.literal_in(f.graph, Literal::Text("heard".into()))?;
    fixture.connect_in(f.graph, (text, Pin::Value), (print, Pin::Message))?;
    fixture.connect_in(f.graph, (handler, Pin::Next), (print, Pin::Enter))?;
    // The document itself already says so: it never reaches the lowering.
    assert_eq!(refused(&fixture)?.0, "FW0025");
    Ok(())
}

/// A class whose generated methods are a handler (`handler_0`), the wake of a
/// signal wait (`wake_0`), `resume_due` and `cancel_waits`, plus one method of
/// the author's called `name` or one signal of theirs.
fn waiting_class(name: &str, as_signal: bool) -> Made<Fixture> {
    let mut fixture = Fixture::new(3)?;
    let class = fixture.class("Actor")?;
    let begin = fixture.signal(class, "begin", vec![])?;
    let open = fixture.signal(class, "open", vec![])?;
    let listen = fixture.method(class, "listen", vec![], vec![])?;
    let handler = fixture.place_in(listen.graph, Kind::Handler(begin))?;
    let wait = fixture.place_in(listen.graph, Kind::Await(open))?;
    let print = fixture.place_in(listen.graph, Kind::Print)?;
    let graph = listen.graph;
    fixture.connect_in(graph, (handler, Pin::Next), (wait, Pin::Enter))?;
    fixture.connect_in(graph, (wait, Pin::Completed), (print, Pin::Enter))?;
    if as_signal {
        fixture.signal(class, name, vec![])?;
    } else {
        let own = fixture.method(class, name, vec![], vec![])?;
        let print = fixture.place_in(own.graph, Kind::Print)?;
        fixture.connect_in(own.graph, (own.entry, Pin::Next), (print, Pin::Enter))?;
    }
    Ok(fixture)
}

#[test]
fn a_name_the_generated_class_defines_itself_is_refused_at_its_declaration() -> Outcome {
    let taken = [
        "ready",
        "process",
        "resume_due",
        "cancel_waits",
        "handler_0",
        "wake_0",
    ];
    for name in taken {
        for as_signal in [false, true] {
            let fixture = waiting_class(name, as_signal)?;
            let (id, origin) = refused(&fixture)?;
            assert_eq!(id, "FC0015", "{name} {as_signal}");
            assert!(origin.is_some(), "{name} should say which declaration");
        }
    }
    Ok(())
}

#[test]
fn a_name_like_a_generated_one_is_the_authors_where_nothing_is_generated_for_it() -> Outcome {
    // One handler and one wait: there is no second of either.
    for name in ["handler_1", "wake_1", "handler", "resume"] {
        let fixture = waiting_class(name, false)?;
        compile(&Input::capture(&fixture.authoring, |_| None)?)?;
    }
    // A class that waits for nothing has no wake and no handler method.
    let mut fixture = Fixture::new(3)?;
    let class = fixture.class("Quiet")?;
    for name in ["handler_0", "wake_0"] {
        let own = fixture.method(class, name, vec![], vec![])?;
        let print = fixture.place_in(own.graph, Kind::Print)?;
        fixture.connect_in(own.graph, (own.entry, Pin::Next), (print, Pin::Enter))?;
    }
    compile(&Input::capture(&fixture.authoring, |_| None)?)?;
    Ok(())
}

#[test]
fn a_class_cannot_take_the_name_of_the_class_of_the_functions() -> Outcome {
    let mut fixture = Fixture::new(3)?;
    fixture.class("Functions")?;
    let (id, origin) = refused(&fixture)?;
    assert_eq!(id, "FC0015");
    assert!(origin.is_some());
    Ok(())
}

#[test]
fn a_signal_parameter_spelled_by_its_place_never_repeats_an_authored_label() -> Outcome {
    // The document itself refuses an empty name, so the label that needs the
    // place is one that is not spelled as Rust would.
    let mut fixture = Fixture::new(3)?;
    let class = fixture.class("Hero")?;
    let zero = Literal::Integer(0);
    let ports = vec![port("Total", zero.clone()), port("arg0", zero.clone())];
    fixture.signal(class, "counted", ports)?;
    let generated = compile(&Input::capture(&fixture.authoring, |_| None)?)?;
    let classes = generated
        .files
        .iter()
        .find(|file| file.path == "src/classes.rs")
        .ok_or("classes.rs was not generated")?;
    assert!(
        classes.text.contains("fn counted(arg0_: i64, arg0: i64);"),
        "{}",
        classes.text
    );
    Ok(())
}

#[test]
fn what_a_file_cannot_hold_is_refused_at_the_node_that_saves_it() -> Outcome {
    let mut fixture = Fixture::new(3)?;
    let class = fixture.class("Hero")?;
    let inner = fixture.declare(&Refactor::CreateStructure)?;
    let fields = vec![port("held", Literal::Null(class))];
    fixture.commit(&Refactor::SetFields { id: inner, fields })?;
    let outer = fixture.declare(&Refactor::CreateStructure)?;
    let fields = vec![port("inner", Literal::default_of(DataType::Struct(inner)))];
    fixture.commit(&Refactor::SetFields { id: outer, fields })?;
    let load = fixture.function("load", vec![], vec![])?;
    let node = fixture.place_in(load.graph, Kind::Service(Service::Restore, Some(outer)))?;
    fixture.connect_in(load.graph, (load.entry, Pin::Next), (node, Pin::Enter))?;
    let (id, origin) = refused(&fixture)?;
    assert_eq!(id, "FC0026");
    assert!(matches!(origin, Some(Origin::Node { node: at, .. }) if at == node));
    Ok(())
}

/// Turn `node` of `graph` off.
fn turn_off(fixture: &mut Fixture, graph: GraphId, node: NodeId) -> Outcome {
    let session = fixture.authoring.session(graph).ok_or("missing graph")?;
    let revision = session.revision();
    let held = session.graph().node(node).ok_or("missing node")?;
    let mut properties = held.properties();
    properties.enabled = false;
    let edit = Edit::Properties(node, properties);
    let applied = fixture.authoring.edit(graph).apply(revision, edit);
    applied.map_err(|error| error.message())?;
    Ok(())
}

#[test]
fn execution_passes_over_the_nodes_that_are_turned_off() -> Outcome {
    let mut fixture = Fixture::new(3)?;
    let int = |name| port(name, Literal::Integer(0));
    let mut f = fixture.function("kept", vec![], vec![int("out")])?;
    let held = fixture.variable(f.id, "held", DataType::Integer)?;
    let ret = fixture.returns(&mut f)?;
    let out = fixture.port_of(f.id, false, 0)?;
    let mut last = f.entry;
    let mut sets = Vec::new();
    for value in [41, 42, 43] {
        let set = fixture.place_in(f.graph, Kind::Set(held))?;
        let value = fixture.literal_in(f.graph, Literal::Integer(value))?;
        fixture.connect_in(f.graph, (value, Pin::Value), (set, Pin::Value))?;
        fixture.connect_in(f.graph, (last, Pin::Next), (set, Pin::Enter))?;
        sets.push(set);
        last = set;
    }
    let get = fixture.place_in(f.graph, Kind::Get(held))?;
    fixture.connect_in(f.graph, (get, Pin::Value), (ret, out))?;
    fixture.connect_in(f.graph, (last, Pin::Next), (ret, Pin::Enter))?;
    for set in sets.iter().skip(1) {
        turn_off(&mut fixture, f.graph, *set)?;
    }
    let generated = compile(&Input::capture(&fixture.authoring, |_| None)?)?;
    let mut files = generated.files.iter();
    let file = files.find(|file| file.path == "src/functions.rs");
    let text = &file.ok_or("functions.rs was not generated")?.text;
    assert!(text.contains("41"), "{text}");
    assert!(!text.contains("42") && !text.contains("43"), "{text}");
    Ok(())
}

#[test]
fn a_node_that_is_off_and_cannot_be_passed_over_is_refused() -> Outcome {
    // Its value is used.
    let (mut fixture, node) = fed_by(Kind::Health)?;
    let graph = fixture.authoring.graphs().map(|(id, _)| id).find(|id| {
        let session = fixture.authoring.session(*id);
        session.is_some_and(|session| session.graph().node(node).is_some())
    });
    let graph = graph.ok_or("no graph")?;
    turn_off(&mut fixture, graph, node)?;
    let (id, origin) = refused(&fixture)?;
    assert_eq!(id, "FC0032");
    assert!(matches!(origin, Some(Origin::Node { node: held, .. }) if held == node));
    // Execution leaves it by two ways.
    let mut fixture = Fixture::new(3)?;
    let f = fixture.function("test", vec![], vec![])?;
    let branch = fixture.place_in(f.graph, Kind::Branch)?;
    fixture.connect_in(f.graph, (f.entry, Pin::Next), (branch, Pin::Enter))?;
    turn_off(&mut fixture, f.graph, branch)?;
    assert_eq!(refused(&fixture)?.0, "FC0032");
    Ok(())
}

/// One compilation tells everything it can, each at its place: an author does
/// not mend one node to be told of the next.
#[test]
fn every_function_that_cannot_be_compiled_is_told_in_one_answer() -> Outcome {
    let mut fixture = Fixture::new(3)?;
    let mut placed = Vec::new();
    for (name, kind) in [("first", Kind::Health), ("second", Kind::Constant)] {
        let mut f = fixture.function(name, vec![], vec![float()])?;
        let ret = fixture.returns(&mut f)?;
        let out = fixture.port_of(f.id, false, 0)?;
        let node = fixture.place_in(f.graph, kind)?;
        fixture.connect_in(f.graph, (node, Pin::Value), (ret, out))?;
        fixture.connect_in(f.graph, (f.entry, Pin::Next), (ret, Pin::Enter))?;
        placed.push((f.graph, node));
    }
    let input = Input::capture(&fixture.authoring, |_| None)?;
    let told = compile(&input).err().ok_or("it compiled")?;
    let said: Vec<_> = told
        .all()
        .iter()
        .filter_map(|refusal| match (&refusal.reason, &refusal.origin) {
            (reason, Some(Origin::Node { graph, node, .. })) => Some((reason.id(), *graph, *node)),
            _ => None,
        })
        .collect();
    let [(first, one), (second, two)] = [("FC0003", placed[0]), ("FC0005", placed[1])];
    assert_eq!(said, [(first, one.0, one.1), (second, two.0, two.1)]);
    Ok(())
}

#[test]
fn every_finding_of_the_analysis_is_told_in_one_answer() -> Outcome {
    let mut fixture = Fixture::new(3)?;
    for name in ["pause", "rest"] {
        let f = fixture.function(name, vec![], vec![])?;
        let wait = fixture.place_in(f.graph, Kind::Delay)?;
        fixture.connect_in(f.graph, (f.entry, Pin::Next), (wait, Pin::Enter))?;
    }
    let told = Input::capture(&fixture.authoring, |_| None).err();
    let told = told.ok_or("it was admitted")?;
    let said = |held: &compiler::Refusal| match held.reason {
        Reason::Finding(code) => code.id(),
        other => other.id(),
    };
    let found: Vec<_> = told.all().iter().map(said).collect();
    assert_eq!(found, ["FW0027", "FW0027"]);
    Ok(())
}

#[test]
fn what_the_analysis_warns_of_is_told_with_the_compilation_it_came_with() -> Outcome {
    let mut fixture = Fixture::new(3)?;
    let idle = fixture.function("idle", vec![], vec![])?;
    let lone = fixture.place_in(idle.graph, Kind::Branch)?;
    let warned = |warnings: &[compiler::Warning]| -> Vec<_> {
        let node = |held: &compiler::Warning| match held.origin {
            Origin::Node { graph, node, .. } => Some((held.id, graph, node)),
            _ => None,
        };
        warnings.iter().filter_map(node).collect()
    };
    let expected = [("FW0010", idle.graph, lone)];
    let generated = compile(&Input::capture(&fixture.authoring, |_| None)?)?;
    assert_eq!(warned(&generated.warnings), expected);
    // A compilation that is refused still says them, beside why it was.
    let pause = fixture.function("pause", vec![], vec![])?;
    let wait = fixture.place_in(pause.graph, Kind::Delay)?;
    fixture.connect_in(pause.graph, (pause.entry, Pin::Next), (wait, Pin::Enter))?;
    let told = Input::capture(&fixture.authoring, |_| None).err();
    let told = told.ok_or("it was admitted")?;
    assert_eq!(told.all().len(), 1);
    assert_eq!(warned(told.warnings()), expected);
    Ok(())
}

/// A class of a script of the project, as an old catalog or an old document holds it.
use visual::semantic::Receiver;

fn scripted(path: &str, receiver: Receiver) -> Made<Fixture> {
    use visual::authoring::{Usage, Use};
    use visual::catalog::{Availability, Catalog, Entry, Form, Owner, Slot, Type};
    use visual::graph::Position;
    use visual::semantic::{Holding, NativeSort, Passing};
    let member = Entry {
        name: "strike".into(),
        revision: 1,
        form: Form::Method {
            receiver,
            overridable: false,
            dynamic: false,
            reads: false,
            inputs: Vec::new(),
            output: Some(Slot {
                ty: Type::Plain(DataType::Integer),
                passing: Passing::Natural,
            }),
        },
        availability: Availability::Available,
        help: "Hits.".into(),
    };
    let owner = Owner {
        name: "Enemy".into(),
        sort: NativeSort::Script {
            uid: "uid://enemy".into(),
            path: path.into(),
            engine: "Node".into(),
        },
        holding: Holding::Identity,
        lineage: Vec::from([Box::from("Node")]),
        required: Vec::new(),
        creatable: true,
        availability: Availability::Available,
        help: "A script.".into(),
        members: Vec::from([member]),
    };
    let node = Owner {
        name: "Node".into(),
        sort: NativeSort::Class,
        lineage: Vec::new(),
        members: Vec::new(),
        ..owner.clone()
    };
    let catalog = Catalog::new("4.8", Vec::from([node, owner]), Vec::new());
    let catalog = catalog.ok_or("the catalog is not well formed")?;
    let (owner, entry) = catalog
        .member("Enemy", "strike", |_| true)
        .ok_or("no member")?;
    let offer = catalog.offer(owner, entry).ok_or("it cannot be used")?;
    let mut fixture = Fixture::new(77)?;
    let work = fixture.function("work", Vec::new(), Vec::new())?;
    fixture.commit(&Refactor::Use(Box::new(Use {
        offer,
        usage: Usage::Call,
        graph: work.graph,
        position: Position::new(0, 0),
        wire: None,
    })))?;
    Ok(fixture)
}

#[test]
fn a_class_written_in_a_script_is_refused_at_the_node_that_uses_it() -> Outcome {
    let fixture = scripted("res://enemy.gd", Receiver::Static)?;
    let (id, origin) = refused(&fixture)?;
    assert_eq!(id, "FC0034");
    assert!(origin.is_some());
    Ok(())
}

/// A document taken before the engine's scripting classes were withdrawn, with nothing but a
/// variable typed `name`, whose engine classes above are `lineage`.
fn typed(name: &str, lineage: &[&str]) -> Made<(Fixture, visual::graph::SymbolId)> {
    use visual::catalog::{Availability, Catalog, Owner};
    use visual::semantic::{Holding, NativeSort};
    let owner = Owner {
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
    let catalog = Catalog::new("4.8", Vec::from([owner]), Vec::new());
    let catalog = catalog.ok_or("the catalog is not well formed")?;
    let mut fixture = Fixture::new(78)?;
    let offer = catalog.offer_class(name).ok_or("it cannot be used")?;
    let class = fixture.declare(&Refactor::Take(Box::new(offer)))?;
    let work = fixture.function("work", Vec::new(), Vec::new())?;
    fixture.variable(work.id, "held", DataType::Object(class))?;
    Ok((fixture, class))
}

#[test]
fn a_document_that_only_takes_a_scripting_class_is_refused_at_its_declaration() -> Outcome {
    let resource = ["Resource", "RefCounted", "Object"];
    for (name, lineage) in [
        ("Script", &resource[..]),
        (
            "GDScript",
            &["Script", "Resource", "RefCounted", "Object"][..],
        ),
        ("Expression", &["RefCounted", "Object"][..]),
    ] {
        let (fixture, class) = typed(name, lineage)?;
        let (id, origin) = refused(&fixture)?;
        assert_eq!(id, "FC0034", "{name}");
        let at = Origin::declaration(fixture.authoring.id(), class);
        assert_eq!(origin, Some(at), "{name}");
    }
    // Another class of the engine is taken as before.
    let (fixture, _) = typed("Curve", &resource)?;
    let input = Input::capture(&fixture.authoring, |_| None)?;
    assert!(compile(&input).is_ok());
    Ok(())
}

/// A class of a native library of the project is described like a script, with no file.
#[test]
fn a_class_of_an_extension_of_the_project_is_not_taken_for_a_script() -> Outcome {
    let fixture = scripted("", Receiver::Instance)?;
    let (id, _) = refused(&fixture)?;
    // Only the target the node was not given is missing.
    assert_eq!(id, "FW0031");
    Ok(())
}

#[test]
fn a_base_taken_for_an_engine_class_that_a_library_registers_is_refused() -> Outcome {
    use visual::catalog::{Availability, Catalog, Owner};
    use visual::semantic::{Holding, NativeSort};
    let node = Owner {
        name: "Node".into(),
        sort: NativeSort::Class,
        holding: Holding::Identity,
        lineage: Vec::new(),
        required: Vec::new(),
        creatable: true,
        availability: Availability::Available,
        help: "".into(),
        members: Vec::new(),
    };
    let claimed = Owner {
        name: "CueNotify".into(),
        lineage: Vec::from([Box::from("Node")]),
        ..node.clone()
    };
    let registered = Owner {
        sort: NativeSort::Script {
            uid: "".into(),
            path: "".into(),
            engine: "Node".into(),
        },
        ..claimed.clone()
    };
    let catalog = |owner| Catalog::new("4.8", Vec::from([node.clone(), owner]), Vec::new());
    // What a document written by hand can say: admitted, as an engine class it
    // is not. Said of the class of a library it is, admission refuses the base.
    let written = catalog(claimed).ok_or("the catalog is not well formed")?;
    let mut fixture = Fixture::new(80)?;
    let offer = written
        .offer_class("CueNotify")
        .ok_or("it cannot be used")?;
    let base = fixture.declare(&Refactor::Take(Box::new(offer)))?;
    let class = fixture.class("Extended")?;
    fixture.commit(&Refactor::Reparent {
        class,
        base: Some(base),
    })?;
    let read = catalog(registered).ok_or("the catalog is not well formed")?;
    let input = Input::capture(&fixture.authoring, |_| None)?;
    let refused = input.agreeing(&read, true).err().ok_or("it was admitted")?;
    let first = refused.all().first().ok_or("nothing was said")?;
    assert_eq!(first.reason.id(), "FC0030");
    let at = Origin::declaration(fixture.authoring.id(), class);
    assert_eq!(first.origin, Some(at));
    Ok(())
}
