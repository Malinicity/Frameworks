//! Classes that extend classes of the engine, run by the engine itself.

use crate::support::{Fixture, Made, Outcome, port};
use crate::{TURN, catalog, expect, launch, repository, run, store_of};
use builder::{Profile, install};
use compiler::{Input, compile};
use std::sync::atomic::AtomicBool;
use visual::authoring::{Inherited, Refactor, Usage, Use};
use visual::catalog::{Catalog, Form};
use visual::document::GraphId;
use visual::graph::{DataType, Kind, Literal, Pin, Position, SymbolId};

const PLAY: &str = r#"extends SceneTree
func _initialize():
	var skin = Swatch.new()
	print("SKIN ", skin.get_width(), " ", skin.get_height(), " ", skin.get_size())
	var tally = Tally.new()
	tally.emit_changed()
	tally.emit_changed()
	print("TALLY ", tally.count())
	var held = weakref(tally)
	tally = null
	await process_frame
	await process_frame
	print("GONE ", held.get_ref() == null)
	quit()
"#;

/// A class of the document that extends the engine's `base`.
fn extending(fixture: &mut Fixture, catalog: &Catalog, name: &str, base: &str) -> Made<SymbolId> {
    let class = fixture.class(name)?;
    let base = catalog.offer_class(base).ok_or("no class")?;
    let base = fixture.declare(&Refactor::Take(Box::new(base)))?;
    let base = Some(base);
    fixture.commit(&Refactor::Reparent { class, base })?;
    Ok(class)
}

/// `class` answers `value` where the engine asks for `method`.
fn answers(
    fixture: &mut Fixture,
    catalog: &Catalog,
    (class, base): (SymbolId, &str),
    (method, value): (&str, i64),
) -> Outcome {
    let known = |form: &Form| matches!(form, Form::Method { .. });
    let (owner, entry) = catalog.member(base, method, known).ok_or("no method")?;
    let offer = catalog.offer(owner, entry).ok_or("not offered")?;
    let inherited = Inherited::Offered(Box::new(offer));
    let made = fixture.commit(&Refactor::Override { class, inherited })?;
    let (graph, id) = made.graph.zip(made.symbol).ok_or("no function")?;
    let session = fixture.authoring.session(graph).ok_or("no body")?;
    let find = |kind: Kind| {
        let mut nodes = session.graph().nodes();
        nodes.find(|node| node.kind() == kind).map(|node| node.id())
    };
    let ends = find(Kind::Entry(id)).zip(find(Kind::Return(id)));
    let (entry, ret) = ends.ok_or("no entry and return")?;
    let out = fixture.port_of(id, false, 0)?;
    let value = fixture.literal_in(graph, Literal::Integer(value))?;
    fixture.connect_in(graph, (value, Pin::Value), (ret, out))?;
    fixture.connect_in(graph, (entry, Pin::Next), (ret, Pin::Enter))
}

/// Count in `member` every time the engine's `signal` is heard.
fn counts(
    fixture: &mut Fixture,
    catalog: &Catalog,
    (base, signal): (&str, &str),
    (graph, member): (GraphId, SymbolId),
) -> Outcome {
    let known = |form: &Form| matches!(form, Form::Signal { .. });
    let (owner, entry) = catalog.member(base, signal, known).ok_or("no signal")?;
    let offer = catalog.offer(owner, entry).ok_or("not offered")?;
    let made = fixture.commit(&Refactor::Use(Box::new(Use {
        offer,
        usage: Usage::Handler,
        graph,
        position: Position::new(0, 0),
        wire: None,
    })))?;
    let signal = made.symbol.ok_or("no signal")?;
    let session = fixture.authoring.session(graph).ok_or("no body")?;
    let handler = session
        .graph()
        .nodes()
        .find(|node| node.kind() == Kind::Handler(signal))
        .map(|node| node.id())
        .ok_or("no handler")?;
    let get = fixture.place_in(graph, Kind::Get(member))?;
    let one = fixture.literal_in(graph, Literal::Integer(1))?;
    let add = fixture.place_in(graph, Kind::AddInteger)?;
    let set = fixture.place_in(graph, Kind::Set(member))?;
    fixture.connect_in(graph, (get, Pin::Value), (add, Pin::Left))?;
    fixture.connect_in(graph, (one, Pin::Value), (add, Pin::Right))?;
    fixture.connect_in(graph, (add, Pin::Result), (set, Pin::Value))?;
    fixture.connect_in(graph, (handler, Pin::Next), (set, Pin::Enter))
}

#[test]
fn a_class_answers_what_its_base_requires_and_hears_it_from_the_moment_it_is_made() -> Outcome {
    let catalog = catalog::catalog()?;
    let mut fixture = Fixture::new(0x5c1)?;
    let skin = extending(&mut fixture, &catalog, "Swatch", "Texture2D")?;
    for asked in [("_get_width", 12), ("_get_height", 7)] {
        answers(&mut fixture, &catalog, (skin, "Texture2D"), asked)?;
    }
    let tally = extending(&mut fixture, &catalog, "Tally", "Resource")?;
    let heard = fixture.member(tally, "heard", DataType::Integer, Literal::Integer(10))?;
    let value = port("value", Literal::Integer(0));
    let mut count = fixture.method(tally, "count", Vec::new(), vec![value])?;
    let ret = fixture.returns(&mut count)?;
    let out = fixture.port_of(count.id, false, 0)?;
    let get = fixture.place_in(count.graph, Kind::Get(heard))?;
    fixture.connect_in(count.graph, (get, Pin::Value), (ret, out))?;
    fixture.connect_in(count.graph, (count.entry, Pin::Next), (ret, Pin::Enter))?;
    let listens = fixture.method(tally, "listens", Vec::new(), Vec::new())?;
    let place = (listens.graph, heard);
    counts(&mut fixture, &catalog, ("Resource", "changed"), place)?;

    let generated = compile(&Input::capture(&fixture.authoring, |_| None)?)?;
    let project = repository().join("target/game-project-members");
    {
        let _turn = TURN.lock().map_err(|_| "the store lock was poisoned")?;
        let store = store_of(Profile::Debug)?;
        let built = store.build(&generated, Profile::Debug, &AtomicBool::new(false))?;
        launch::clear(&project)?;
        install(&built.generation, &project)?;
    }
    let printed = run(&project, PLAY)?;
    expect(
        &printed,
        &["SKIN 12 7 (12.0, 7.0)", "TALLY 12", "GONE true"],
    );
    assert!(!printed.contains("ERROR"), "{printed}");
    Ok(())
}
