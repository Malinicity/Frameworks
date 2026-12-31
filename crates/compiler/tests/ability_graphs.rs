//! A graph of a class that is an ability is compiled to a type of the core's
//! trait, which the rows of the table of abilities name.

#[path = "abilities/slash.rs"]
mod slash;
#[path = "cases/support.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod support;
#[path = "tables/mod.rs"]
mod tables;

use compiler::{Generated, Input, compile};
use slash::Body;
use support::{Fixture, Made, Outcome};
use visual::authoring::Authoring;
use visual::graph::{
    AbilityEvent, AbilityNode, Builtin, DataType, Float, Flow, Kind, Literal, Parts, Pin,
};

fn written<'g>(generated: &'g Generated, path: &str) -> Made<&'g str> {
    let found = generated.files.iter().find(|file| file.path == path);
    Ok(&found.ok_or("no such file")?.text)
}

fn built(authoring: &Authoring) -> Made<Result<Generated, String>> {
    let input = Input::capture(authoring, |_| None)?;
    Ok(compile(&input).map_err(|refused| refused.to_string()))
}

#[test]
fn an_ability_graph_is_a_type_of_the_core_that_its_row_names() -> Outcome {
    let mut fixture = Fixture::new(0x5A5)?;
    slash::slash(&mut fixture)?;
    slash::guard(&mut fixture)?;
    slash::tap(&mut fixture)?;
    let authoring = slash::tables(&fixture.authoring, "Slash", &["Guard", "Tap"])?;
    // An editor that does not know the node of the owner's row refuses the document.
    let document = authoring.snapshot().map_err(|error| error.message())?;
    assert_eq!(document.schema(), 28);
    let generated = built(&authoring)??;
    let classes = written(&generated, "src/classes.rs")?;
    assert!(classes.contains("impl crate::abilities::Graph for Slash"));
    assert!(
        classes.contains("#[class(no_init, base=RefCounted"),
        "{classes}"
    );
    let functions = written(&generated, "src/functions.rs")?;
    assert!(
        functions.contains("crate::abilities::Spec::repeat("),
        "{functions}"
    );
    let content = written(&generated, "src/content.rs")?;
    assert!(
        content.contains("crate::classes::ability_graph(\"Slash\""),
        "{content}"
    );
    assert!(
        !content.contains("struct Applies"),
        "no row applies an effect alone"
    );
    written(&generated, "src/abilities.rs")?;
    Ok(())
}

#[test]
fn a_graph_that_no_class_is_and_a_graph_without_rules_are_refused() -> Outcome {
    let mut fixture = Fixture::new(0x5A6)?;
    slash::slash(&mut fixture)?;
    let Err(refused) = built(&fixture.authoring)? else {
        return Err("a graph without rules was built".into());
    };
    assert!(refused.contains("FC0038"), "{refused}");
    let authoring = slash::tables(&fixture.authoring, "Missing", &[])?;
    let Err(refused) = built(&authoring)? else {
        return Err("a row naming no graph was built".into());
    };
    assert!(refused.contains("names the one ability graph"), "{refused}");
    Ok(())
}

#[test]
fn an_ability_does_not_wait_while_it_ends() -> Outcome {
    let mut fixture = Fixture::new(0x5A7)?;
    let (_, body) = slash::class(&mut fixture, "Late")?;
    let mut held = Body {
        fixture: &mut fixture,
        graph: body.graph,
    };
    let ended = held.node(AbilityNode::On(AbilityEvent::Ended))?;
    let strike = [
        Literal::Text("Event.Strike".into()),
        Literal::Boolean(false),
    ];
    let wait = held.with(AbilityNode::WaitEvent, &strike)?;
    held.wire((ended, Pin::Next), (wait, Pin::Enter))?;
    let authoring = slash::tables(&fixture.authoring, "Late", &[])?;
    let Err(refused) = built(&authoring)? else {
        return Err("an ability waiting as it ends was built".into());
    };
    assert!(
        refused.contains("An ability waits in Activated"),
        "{refused}"
    );
    Ok(())
}

#[test]
fn an_ability_graph_keeps_its_mark_in_the_document() -> Outcome {
    let mut fixture = Fixture::new(0x5A8)?;
    slash::slash(&mut fixture)?;
    let data = fixture
        .authoring
        .snapshot()
        .map_err(|error| error.message())?;
    let text = visual::document::encode(&data).map_err(|_| "the document did not go round")?;
    let back = visual::document::decode(&text).map_err(|_| "the document did not go round")?;
    assert!(back.symbols.classes.iter().any(|class| class.ability));
    let again = visual::document::encode(&back).map_err(|_| "the document did not go round")?;
    assert_eq!(again, text);
    Ok(())
}

#[test]
fn a_row_says_how_its_ability_starts_and_where_it_runs() -> Outcome {
    let mut fixture = Fixture::new(0x5A9)?;
    slash::slash(&mut fixture)?;
    let whole = Literal::Integer;
    let tag = |name: &str| Literal::Text(name.into());
    let fields = [
        ("Triggers", tag("Event.Strike")),
        ("NetExecution", whole(1)),
    ];
    let authoring = slash::tables_with(&fixture.authoring, "Slash", &[], &fields)?;
    let generated = built(&authoring)??;
    let content = written(&generated, "src/content.rs")?;
    for said in [
        "ActivationPolicy::OnGameplayEvent",
        "TriggerSource::GameplayEvent",
        "NetExecutionPolicy::LocalPredicted",
    ] {
        assert!(content.contains(said), "{said}: {content}");
    }
    let passive = [("Activation", whole(2))];
    let authoring = slash::tables_with(&fixture.authoring, "Slash", &[], &passive)?;
    let generated = built(&authoring)??;
    let content = written(&generated, "src/content.rs")?;
    assert!(content.contains("ActivationPolicy::Passive"), "{content}");
    let refused: [(&[(&str, Literal)], &str); 5] = [
        (&[("Activation", whole(3))], "Activation of an ability is"),
        (
            &[("NetExecution", whole(4))],
            "NetExecution of an ability is",
        ),
        (
            &[("Triggers", tag("Event.Unknown"))],
            "not in the table of tags",
        ),
        (
            &[("Triggers", tag("Event.Strike")), ("Activation", whole(1))],
            "starts by its events",
        ),
        (
            &[("Activation", whole(1)), ("Target", whole(1))],
            "has no event to name a target",
        ),
    ];
    for (fields, why) in refused {
        let authoring = slash::tables_with(&fixture.authoring, "Slash", &[], fields)?;
        let Err(said) = built(&authoring)? else {
            return Err(["a row was built that says: ", why].concat().into());
        };
        assert!(said.contains(why), "{why}: {said}");
    }
    Ok(())
}

#[test]
fn a_cue_is_added_and_removed_and_a_wait_asks_once_it_is_ready() -> Outcome {
    let mut fixture = Fixture::new(0x5AA)?;
    let (_, body) = slash::class(&mut fixture, "Asking")?;
    let mut held = Body {
        fixture: &mut fixture,
        graph: body.graph,
    };
    let activated = held.node(AbilityNode::On(AbilityEvent::Activated))?;
    let cue = [Literal::Text("Cue.Guard".into())];
    let add = held.with(AbilityNode::AddCue, &cue)?;
    let remove = held.with(AbilityNode::RemoveCue, &cue)?;
    let ask = [
        Literal::Text("Event.Strike".into()),
        Literal::Boolean(false),
        Literal::Text("Cooldown.Slash".into()),
    ];
    let wait = held.with(AbilityNode::WaitEvent, &ask)?;
    held.wire((activated, Pin::Next), (add, Pin::Enter))?;
    held.wire((add, Pin::Next), (wait, Pin::Enter))?;
    held.wire((wait, Pin::Completed), (remove, Pin::Enter))?;
    let authoring = slash::tables(&fixture.authoring, "Asking", &[])?;
    let generated = built(&authoring)??;
    let functions = written(&generated, "src/functions.rs")?;
    for said in ["::add_cue(", "::remove_cue(", "::wait(", "::ask("] {
        assert!(functions.contains(said), "{said}: {functions}");
    }
    Ok(())
}

/// A graph whose Activated runs one node, built with the rules of the game.
fn one_node(node: AbilityNode, names: &[Literal]) -> Made<Result<Generated, String>> {
    let mut fixture = Fixture::new(0x5AB)?;
    let (_, body) = slash::class(&mut fixture, "Lone")?;
    let mut held = Body {
        fixture: &mut fixture,
        graph: body.graph,
    };
    let activated = held.node(AbilityNode::On(AbilityEvent::Activated))?;
    let placed = held.with(node, names)?;
    held.wire((activated, Pin::Next), (placed, Pin::Enter))?;
    built(&slash::tables(&fixture.authoring, "Lone", &[])?)
}

#[test]
fn a_name_no_table_has_is_refused_at_every_pin_that_takes_one() -> Outcome {
    let text = |name: &str| Literal::Text(name.into());
    let no = Literal::Boolean(false);
    let effect = "not in the table of effects";
    let tag = "not in the table of tags";
    let attribute = "not in the table of attributes";
    let ask = [text("Event.Strike"), no.clone(), text("Event.Gone")];
    let cases: [(AbilityNode, Vec<Literal>, &str); 9] = [
        (AbilityNode::Apply, vec![text("Damage")], effect),
        (AbilityNode::Apply, vec![text("")], effect),
        (AbilityNode::Cue, vec![text("Cue.Gone")], tag),
        (AbilityNode::AddCue, vec![text("Cue.Gone")], tag),
        (AbilityNode::WaitEvent, ask.to_vec(), tag),
        (AbilityNode::TagAdded, vec![text("State.Gone")], tag),
        (AbilityNode::EffectApplied, vec![text("State.Gone")], tag),
        (
            AbilityNode::AttributeChanged,
            vec![text("Stamina")],
            attribute,
        ),
        (AbilityNode::Threshold, vec![text("Stamina")], attribute),
    ];
    for (node, names, why) in cases {
        let Err(said) = one_node(node, &names)? else {
            return Err(["a graph was built naming what is ", why].concat().into());
        };
        assert!(said.contains(why), "{why}: {said}");
    }
    Ok(())
}

#[test]
fn a_cue_node_passes_where_it_happens_how_much_and_who_caused_it() -> Outcome {
    let cue = || Literal::Text("Cue.Guard".into());
    let no = Literal::Boolean(false);
    let spot = |parts: [f64; 3]| {
        let parts = parts.into_iter().filter_map(Float::new).collect();
        Literal::Builtin(Builtin::Vector3, Parts::Reals(parts))
    };
    let much = Float::new(4.5).map(Literal::Float);
    let much = much.ok_or("not a finite number")?;
    let call = |names: &[Literal]| -> Made<String> {
        let generated = one_node(AbilityNode::Cue, names)??;
        let functions = written(&generated, "src/functions.rs")?;
        let line = functions.lines().find(|line| line.contains("::cue("));
        let line = line.ok_or("no cue")?;
        let from = line.find("::cue(").ok_or("no cue")?;
        Ok(line.get(from..).ok_or("no cue")?.to_string())
    };
    // A pin left alone passes nothing, as in a graph saved before it was there.
    let bare = call(&[cue()])?;
    assert_eq!(bare.matches("false.then_some(").count(), 3, "{bare}");
    let up = spot([0.0, 1.0, 0.0]);
    let at = spot([1.0, 2.0, 3.0]);
    let told = call(&[cue(), no.clone(), at, up, much, no])?;
    assert_eq!(told.matches("true.then_some(").count(), 3, "{told}");
    assert!(told.contains(&4.5_f64.to_bits().to_string()), "{told}");
    Ok(())
}

#[test]
fn the_values_of_an_apply_node_are_named_by_rows_of_tags() -> Outcome {
    let text = |name: &str| Literal::Text(name.into());
    let no = Literal::Boolean(false);
    let number = |value: f64| {
        Float::new(value)
            .map(Literal::Float)
            .ok_or("not a finite number")
    };
    let pins = |first: &str, second: &str| -> Made<Vec<Literal>> {
        Ok(vec![
            text("Hurt"),
            no.clone(),
            text(first),
            number(1.0)?,
            text(second),
            number(2.0)?,
        ])
    };
    let generated = one_node(AbilityNode::Apply, &pins("State.Braced", "Event.Strike")?)??;
    let functions = written(&generated, "src/functions.rs")?;
    assert!(!functions.contains("String"), "{functions}");
    assert_eq!(functions.matches("Some(").count(), 2, "{functions}");
    let cases = [
        (pins("State.Gone", "")?, "not in the table of tags"),
        (pins("", "State.Gone")?, "not in the table of tags"),
        (pins("State.Braced", "State.Braced")?, "under the same tag"),
    ];
    for (names, why) in cases {
        let Err(said) = one_node(AbilityNode::Apply, &names)? else {
            return Err(["a graph was built that must say ", why].concat().into());
        };
        assert!(said.contains(why), "{why}: {said}");
    }
    Ok(())
}

#[test]
fn a_wired_name_is_refused() -> Outcome {
    let mut fixture = Fixture::new(0x5AC)?;
    let (class, body) = slash::class(&mut fixture, "Wired")?;
    let name = Literal::Text("Hurt".into());
    let held_name = fixture.member(class, "chosen", DataType::Text, name)?;
    let get = fixture.place_in(body.graph, Kind::Get(held_name))?;
    let mut held = Body {
        fixture: &mut fixture,
        graph: body.graph,
    };
    let activated = held.node(AbilityNode::On(AbilityEvent::Activated))?;
    let apply = held.node(AbilityNode::Apply)?;
    held.wire((get, Pin::Value), (apply, Pin::Slot(0)))?;
    held.wire((activated, Pin::Next), (apply, Pin::Enter))?;
    let authoring = slash::tables(&fixture.authoring, "Wired", &[])?;
    let Err(said) = built(&authoring)? else {
        return Err("a graph with a wired name was built".into());
    };
    assert!(said.contains("written on the pin"), "{said}");
    Ok(())
}

#[test]
fn a_name_of_the_rules_is_an_index_and_no_text_in_what_is_written() -> Outcome {
    let text = |name: &str| Literal::Text(name.into());
    let ask = [
        text("Event.Strike"),
        Literal::Boolean(false),
        text("Cooldown.Slash"),
    ];
    let cases: [(AbilityNode, &[Literal]); 4] = [
        (AbilityNode::Apply, &[text("Hurt")]),
        (AbilityNode::WaitEvent, &ask),
        (AbilityNode::Threshold, &[text("Health")]),
        (AbilityNode::EffectRemoved, &[text("")]),
    ];
    for (node, names) in cases {
        let generated = one_node(node, names)??;
        let functions = written(&generated, "src/functions.rs")?;
        assert!(!functions.contains("String"), "{functions}");
    }
    Ok(())
}

#[test]
fn every_branch_of_a_sequence_after_a_wait_is_written() -> Outcome {
    let mut fixture = Fixture::new(0x5AE)?;
    let (_, body) = slash::class(&mut fixture, "Turns")?;
    let graph = body.graph;
    let mut held = Body {
        fixture: &mut fixture,
        graph,
    };
    let activated = held.node(AbilityNode::On(AbilityEvent::Activated))?;
    let cue = [Literal::Text("Cue.Guard".into())];
    let add = held.with(AbilityNode::AddCue, &cue)?;
    let remove = held.with(AbilityNode::RemoveCue, &cue)?;
    let delay = held.fixture.place_in(graph, Kind::Delay)?;
    let turns = held
        .fixture
        .place_in(graph, Kind::Flow(Flow::Sequence(3)))?;
    let gate = held.fixture.place_in(graph, Kind::Flow(Flow::Gate(true)))?;
    held.wire((activated, Pin::Next), (delay, Pin::Enter))?;
    held.wire((delay, Pin::Completed), (turns, Pin::Enter))?;
    held.wire((turns, Pin::Slot(0)), (gate, Pin::Close))?;
    held.wire((turns, Pin::Slot(1)), (add, Pin::Enter))?;
    held.wire((turns, Pin::Slot(2)), (remove, Pin::Enter))?;
    let authoring = slash::tables(&fixture.authoring, "Turns", &[])?;
    let generated = built(&authoring)??;
    let functions = written(&generated, "src/functions.rs")?;
    for said in ["::add_cue(", "::remove_cue("] {
        assert!(functions.contains(said), "{said}: {functions}");
    }
    Ok(())
}

/// The body of the function whose name ends in `end`.
fn body<'t>(functions: &'t str, end: &str) -> Made<&'t str> {
    let mut all = functions.split("pub fn ");
    let found = all.find(|held| {
        held.split('(')
            .next()
            .is_some_and(|name| name.ends_with(end))
    });
    Ok(found.ok_or("no such function")?)
}

#[test]
fn an_output_that_waits_does_not_hold_the_next_one_back() -> Outcome {
    let mut fixture = Fixture::new(0x5AF)?;
    let (_, class) = slash::class(&mut fixture, "Both")?;
    let graph = class.graph;
    let mut held = Body {
        fixture: &mut fixture,
        graph,
    };
    let activated = held.node(AbilityNode::On(AbilityEvent::Activated))?;
    let cue = [Literal::Text("Cue.Guard".into())];
    let add = held.with(AbilityNode::AddCue, &cue)?;
    let remove = held.with(AbilityNode::RemoveCue, &cue)?;
    let ask = [
        Literal::Text("Event.Strike".into()),
        Literal::Boolean(false),
    ];
    let wait = held.with(AbilityNode::WaitEvent, &ask)?;
    let turns = held
        .fixture
        .place_in(graph, Kind::Flow(Flow::Sequence(2)))?;
    held.wire((activated, Pin::Next), (turns, Pin::Enter))?;
    held.wire((turns, Pin::Slot(0)), (wait, Pin::Enter))?;
    held.wire((wait, Pin::Completed), (add, Pin::Enter))?;
    held.wire((turns, Pin::Slot(1)), (remove, Pin::Enter))?;
    let authoring = slash::tables(&fixture.authoring, "Both", &[])?;
    let generated = built(&authoring)??;
    let functions = written(&generated, "src/functions.rs")?;
    let begun = body(functions, "_h0")?;
    for said in ["::wait(", "::remove_cue("] {
        assert!(begun.contains(said), "{said}: {functions}");
    }
    let woken = body(functions, "_h0_r1")?;
    assert!(woken.contains("::add_cue("), "{functions}");
    assert!(!woken.contains("::remove_cue("), "{functions}");
    Ok(())
}

#[test]
fn one_literal_names_a_row_on_both_sides_of_a_wait() -> Outcome {
    let mut fixture = Fixture::new(0x5AD)?;
    let (_, body) = slash::class(&mut fixture, "Shared")?;
    let mut held = Body {
        fixture: &mut fixture,
        graph: body.graph,
    };
    let activated = held.node(AbilityNode::On(AbilityEvent::Activated))?;
    let name = held.literal(Literal::Text("Cue.Guard".into()))?;
    let add = held.node(AbilityNode::AddCue)?;
    let remove = held.node(AbilityNode::RemoveCue)?;
    let press = held.node(AbilityNode::WaitPress)?;
    held.wire(name, (add, Pin::Slot(0)))?;
    held.wire(name, (remove, Pin::Slot(0)))?;
    held.wire((activated, Pin::Next), (add, Pin::Enter))?;
    held.wire((add, Pin::Next), (press, Pin::Enter))?;
    held.wire((press, Pin::Completed), (remove, Pin::Enter))?;
    let authoring = slash::tables(&fixture.authoring, "Shared", &[])?;
    let generated = built(&authoring)??;
    let functions = written(&generated, "src/functions.rs")?;
    assert!(!functions.contains("String"), "{functions}");
    Ok(())
}
