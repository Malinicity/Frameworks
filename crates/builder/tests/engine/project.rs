//! Documents that need each other, built as one library.

use crate::support::{Fixture, Function, Made, Outcome, port};
use crate::{TURN, expect, launch, repository, run, store_of};
use builder::{Profile, install};
use compiler::{Input, compile};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use visual::authoring::{Authoring, Refactor, TunnelDraft};
use visual::graph::{DataType, Kind, Literal, Pin, SymbolId};
use visual::semantic::{Carries, Settings};

struct Part {
    fixture: Fixture,
    class: SymbolId,
    /// The class of the next document, as this one knows it.
    other: Option<SymbolId>,
}

/// `function` returns `value`, whatever it is given.
fn gives(fixture: &mut Fixture, mut function: Function, value: i64) -> Outcome {
    let ret = fixture.returns(&mut function)?;
    let out = fixture.port_of(function.id, false, 0)?;
    let literal = fixture.literal_in(function.graph, Literal::Integer(value))?;
    fixture.connect_in(function.graph, (literal, Pin::Value), (ret, out))?;
    let start = (function.entry, Pin::Next);
    fixture.connect_in(function.graph, start, (ret, Pin::Enter))
}

fn part(id: u128, library: &str, class: &str) -> Made<Part> {
    let mut fixture = Fixture::new(id)?;
    let value = || vec![port("answer", Literal::Integer(0))];
    let settings = Settings {
        library: Some(library.into()),
        ..Settings::default()
    };
    fixture.commit(&Refactor::Configure(settings))?;
    let class = fixture.class(class)?;
    let number = i64::try_from(id)?;
    let own = fixture.method(class, "value", Vec::new(), value())?;
    gives(&mut fixture, own, number * 10)?;
    let free = fixture.function("number", Vec::new(), value())?;
    gives(&mut fixture, free, number)?;
    Ok(Part {
        fixture,
        class,
        other: None,
    })
}

/// Take what `from` offers of the class imported as `id`.
fn update(fixture: &mut Fixture, from: &Authoring, id: SymbolId) -> Outcome {
    let interface = fixture.authoring.interface_of(id, |_| Some(from));
    let interface = interface.ok_or("nothing to take")?;
    fixture.commit(&Refactor::UpdateImport { id, interface })?;
    Ok(())
}

/// `part` asks an instance of the class of the next document for its value.
fn asks(part: &mut Part, from: &Authoring, class: SymbolId, name: &str) -> Outcome {
    let fixture = &mut part.fixture;
    let other = fixture.declare(&Refactor::Import {
        document: from.id(),
        symbol: class,
        name: name.into(),
    })?;
    part.other = Some(other);
    update(fixture, from, other)?;
    let given = port("other", Literal::Null(other));
    let value = port("answer", Literal::Integer(0));
    let mut ask = fixture.method(part.class, "ask", vec![given], vec![value])?;
    let ret = fixture.returns(&mut ask)?;
    let import = fixture.authoring.symbols().import(other);
    let members = import.map(|import| import.members.iter());
    let member = members.and_then(|mut held| held.find(|held| &*held.name == "value"));
    let member = member.map(|held| held.id).ok_or("nothing was taken")?;
    let call = fixture.place_in(ask.graph, Kind::Call(member))?;
    let session = fixture.authoring.session(ask.graph).ok_or("no body")?;
    let node = session.graph().node(call).ok_or("no call")?;
    let result = node.outputs().last().ok_or("no result")?.pin;
    let steps = node.inputs().iter().any(|pin| pin.pin == Pin::Enter);
    let given = fixture.port_of(ask.id, true, 0)?;
    let out = fixture.port_of(ask.id, false, 0)?;
    fixture.connect_in(ask.graph, (ask.entry, given), (call, Pin::Target))?;
    fixture.connect_in(ask.graph, (call, result), (ret, out))?;
    let start = (ask.entry, Pin::Next);
    if steps {
        fixture.connect_in(ask.graph, start, (call, Pin::Enter))?;
        fixture.connect_in(ask.graph, (call, Pin::Next), (ret, Pin::Enter))
    } else {
        fixture.connect_in(ask.graph, start, (ret, Pin::Enter))
    }
}

fn built<const N: usize>(place: &str, documents: [&Authoring; N]) -> Made<PathBuf> {
    let generated = compile(&Input::project(documents)?)?;
    let project = repository().join(place);
    let _turn = TURN.lock().map_err(|_| "the store lock was poisoned")?;
    let store = store_of(Profile::Debug)?;
    let built = store.build(&generated, Profile::Debug, &AtomicBool::new(false))?;
    launch::clear(&project)?;
    install(&built.generation, &project)?;
    Ok(project)
}

#[test]
fn three_documents_that_import_each_other_are_one_library() -> Outcome {
    let mut first = part(1, "First", "Alpha")?;
    let mut second = part(2, "Second", "Beta")?;
    let mut third = part(3, "Third", "Gamma")?;
    asks(&mut first, &second.fixture.authoring, second.class, "Beta")?;
    asks(&mut second, &third.fixture.authoring, third.class, "Gamma")?;
    asks(&mut third, &first.fixture.authoring, first.class, "Alpha")?;
    // What each one offers grew after the one before had taken it.
    let known = |part: &Part| part.other.ok_or("nothing was imported");
    let (one, two) = (known(&first)?, known(&second)?);
    update(&mut first.fixture, &second.fixture.authoring, one)?;
    update(&mut second.fixture, &third.fixture.authoring, two)?;

    let documents = [&third, &first, &second].map(|part| &part.fixture.authoring);
    let project = built("target/game-project-documents", documents)?;
    let printed = run(&project, "project")?;
    expect(&printed, &["ASKED 20 30 10", "FREE 1 2 3"]);
    assert!(!printed.contains("ERROR"), "{printed}");
    Ok(())
}

fn library(id: u128, name: &str) -> Made<Fixture> {
    let mut fixture = Fixture::new(id)?;
    let settings = Settings {
        library: Some(name.into()),
        ..Settings::default()
    };
    fixture.commit(&Refactor::Configure(settings))?;
    Ok(fixture)
}

/// A structure `Pair { left: 3, right: 4 }`, the macro that adds its parts,
/// and the function that makes one.
fn shapes() -> Made<(Fixture, SymbolId)> {
    let mut fixture = library(1, "Shapes")?;
    let pair = fixture.declare(&Refactor::CreateStructure)?;
    let name = "Pair".into();
    fixture.commit(&Refactor::Rename { id: pair, name })?;
    let fields = vec![
        port("left", Literal::Integer(3)),
        port("right", Literal::Integer(4)),
    ];
    fixture.commit(&Refactor::SetFields { id: pair, fields })?;
    let symbols = fixture.authoring.symbols();
    let whole = symbols.conform(&Literal::default_of(DataType::Struct(pair)));
    let held = symbols.structure(pair).ok_or("no structure")?;
    let parts: Vec<Pin> = held.fields.iter().map(|held| Pin::Port(held.id)).collect();
    let [left, right] = parts[..] else {
        return Err("not two fields".into());
    };

    let made = fixture.commit(&Refactor::CreateMacro)?;
    let (id, graph) = made.symbol.zip(made.graph).ok_or("no macro")?;
    let tunnel = |name: &str, value| TunnelDraft {
        id: None,
        name: name.into(),
        carries: Carries::Data(value),
    };
    fixture.commit(&Refactor::SetTunnels {
        id,
        inputs: vec![tunnel("both", whole.clone())],
        outputs: vec![tunnel("sum", Literal::Integer(0))],
    })?;
    let item = fixture
        .authoring
        .symbols()
        .expansion(id)
        .ok_or("no macro")?;
    let given = item.inputs.first().ok_or("no input")?.id;
    let out = item.outputs.first().ok_or("no output")?.id;
    let session = fixture.authoring.session(graph).ok_or("no body")?;
    let node = |kind| {
        let mut nodes = session.graph().nodes();
        Some(nodes.find(|node| node.kind() == kind)?.id())
    };
    let (entry, exit) = node(Kind::Inputs(id))
        .zip(node(Kind::Outputs(id)))
        .ok_or("no tunnels")?;
    let apart = fixture.place_in(graph, Kind::Break(pair))?;
    let add = fixture.place_in(graph, Kind::AddInteger)?;
    fixture.connect_in(graph, (entry, Pin::Port(given)), (apart, Pin::Value))?;
    fixture.connect_in(graph, (apart, left), (add, Pin::Left))?;
    fixture.connect_in(graph, (apart, right), (add, Pin::Right))?;
    fixture.connect_in(graph, (add, Pin::Result), (exit, Pin::Port(out)))?;

    let mut make = fixture.function("make", Vec::new(), vec![port("made", whole)])?;
    let ret = fixture.returns(&mut make)?;
    let built = fixture.place_in(make.graph, Kind::Make(pair))?;
    let answer = fixture.port_of(make.id, false, 0)?;
    fixture.connect_in(make.graph, (built, Pin::Value), (ret, answer))?;
    fixture.connect_in(make.graph, (make.entry, Pin::Next), (ret, Pin::Enter))?;
    Ok((fixture, id))
}

#[test]
fn a_structure_a_macro_and_a_function_of_one_document_serve_another() -> Outcome {
    let (shapes, sum) = shapes()?;
    let mut totals = library(2, "Totals")?;
    let document = shapes.authoring.id();
    let name = "Shapes".into();
    let id = totals.declare(&Refactor::ImportLibrary { document, name })?;
    let open = |_| Some(&shapes.authoring);
    let interface = totals.authoring.interface_with_types(id, open);
    let interface = interface.ok_or("nothing to take")?;
    totals.commit(&Refactor::UpdateImport { id, interface })?;
    let loans = shapes.authoring.lend(&[sum]);
    let loans = Box::new(loans.map_err(|error| error.message())?);
    let sum = totals.declare(&Refactor::Borrow(loans))?;
    let symbols = totals.authoring.symbols();
    let member = symbols.import(id).and_then(|held| held.members.first());
    let member = member.ok_or("no function was taken")?.id;
    let item = symbols.expansion(sum).ok_or("no macro was taken")?;
    let given = Pin::Port(item.inputs.first().ok_or("no input")?.id);
    let out = Pin::Port(item.outputs.first().ok_or("no output")?.id);

    let answer = vec![port("answer", Literal::Integer(0))];
    let mut total = totals.function("total", Vec::new(), answer)?;
    let ret = totals.returns(&mut total)?;
    let call = totals.place_in(total.graph, Kind::Call(member))?;
    let uses = totals.place_in(total.graph, Kind::Expand(sum))?;
    let session = totals.authoring.session(total.graph).ok_or("no body")?;
    let node = session.graph().node(call).ok_or("no call")?;
    let made = node.outputs().last().ok_or("no result")?.pin;
    let answer = totals.port_of(total.id, false, 0)?;
    totals.connect_in(total.graph, (total.entry, Pin::Next), (call, Pin::Enter))?;
    totals.connect_in(total.graph, (call, Pin::Next), (ret, Pin::Enter))?;
    totals.connect_in(total.graph, (call, made), (uses, given))?;
    totals.connect_in(total.graph, (uses, out), (ret, answer))?;

    let documents = [&totals.authoring, &shapes.authoring];
    let project = built("target/game-project-types", documents)?;
    let printed = run(&project, "total")?;
    expect(&printed, &["TOTAL 7"]);
    assert!(!printed.contains("ERROR"), "{printed}");
    Ok(())
}

#[test]
fn a_game_reads_a_table_that_another_document_declares() -> Outcome {
    let mut prices = library(1, "Prices")?;
    let item = prices.declare(&Refactor::CreateStructure)?;
    let fields = vec![port("price", Literal::Integer(0))];
    prices.commit(&Refactor::SetFields { id: item, fields })?;
    let table = prices.declare(&Refactor::CreateTable(item))?;
    let held = prices.authoring.symbols().structure(item);
    let price = held.and_then(|held| held.fields.first());
    let price = price.ok_or("no field")?.id;
    let row = visual::semantic::Row {
        name: "axe".into(),
        value: Literal::Record {
            of: item,
            fields: vec![(price, Literal::Integer(7))].into(),
        },
    };
    let what = Box::new(visual::semantic::Held::Table(visual::semantic::Table {
        of: item,
        rows: vec![row],
        source: Default::default(),
    }));
    prices.commit(&Refactor::SetContent { id: table, what })?;

    let mut totals = library(2, "Totals")?;
    let loans = prices.authoring.lend(&[table]);
    let loans = Box::new(loans.map_err(|error| error.message())?);
    let table = totals.declare(&Refactor::Borrow(loans))?;
    let held = totals.authoring.symbols().content(table);
    let of = held.and_then(|held| held.table()).map(|held| held.of);
    let of = of.ok_or("no table was taken")?;
    let held = totals.authoring.symbols().structure(of);
    let price = held.and_then(|held| held.fields.first());
    let price = Pin::Port(price.ok_or("no field was taken")?.id);
    let answer = vec![port("answer", Literal::Integer(0))];
    let mut total = totals.function("total", Vec::new(), answer)?;
    let ret = totals.returns(&mut total)?;
    let name = totals.literal_in(total.graph, Literal::Text("axe".into()))?;
    let row = totals.place_in(total.graph, Kind::Row(table))?;
    let apart = totals.place_in(total.graph, Kind::Break(of))?;
    let answer = totals.port_of(total.id, false, 0)?;
    totals.connect_in(total.graph, (name, Pin::Value), (row, Pin::Value))?;
    totals.connect_in(total.graph, (row, Pin::Result), (apart, Pin::Value))?;
    totals.connect_in(total.graph, (apart, price), (ret, answer))?;
    totals.connect_in(total.graph, (total.entry, Pin::Next), (ret, Pin::Enter))?;

    let documents = [&totals.authoring, &prices.authoring];
    let project = built("target/game-project-tables", documents)?;
    let printed = run(&project, "total")?;
    expect(&printed, &["TOTAL 7"]);
    assert!(!printed.contains("ERROR"), "{printed}");
    Ok(())
}

const ALONE: &str = "timed_patrol";

/// Whether some field of the row holds `text`.
fn says(row: &visual::graph::Literal, text: &str) -> bool {
    let visual::graph::Literal::Record { fields, .. } = row else {
        return false;
    };
    let mut values = fields.iter().map(|(_, value)| value);
    values.any(|value| matches!(value, visual::graph::Literal::Text(held) if &**held == text))
}

/// A game with only some of the content of the cores builds: the absent tables are empty.
#[test]
fn a_game_with_only_some_of_the_content_builds() -> Outcome {
    use visual::semantic::{Beat, Held, Then};
    let text = include_str!("../../../../examples/action_sample/smith.fwdoc");
    // Items alone, quests alone and, with no table at all, dialogues alone.
    for kept in [
        &["Item", "Bag"][..],
        &["Quest", "Objective", "Event", "Tag"],
        &[],
    ] {
        let mut data = visual::document::decode(text).map_err(|_| "the sample does not decode")?;
        let tables: Vec<_> = data
            .symbols
            .structures
            .iter()
            .filter(|held| kept.contains(&&*held.name))
            .map(|held| held.id)
            .collect();
        let named = |name: &str| {
            let structures = data.symbols.structures.iter();
            let mut found = structures.filter(|held| &*held.name == name);
            found.next().map(|held| held.id)
        };
        let (quest, objective) = (named("Quest"), named("Objective"));
        data.symbols
            .contents
            .retain_mut(|held| match &mut held.what {
                Held::Dialogue(dialogue) => {
                    dialogue.beats = vec![Beat::Say {
                        speaker: 1,
                        text: "Hello.".into(),
                        then: Then::End,
                    }];
                    kept.is_empty()
                }
                Held::Table(table) => {
                    // The one quest that names no level and pays nothing, so that
                    // quests stand on their own.
                    if Some(table.of) == quest {
                        table.rows.retain(|row| &*row.name == ALONE);
                    }
                    if Some(table.of) == objective {
                        table.rows.retain(|row| says(&row.value, ALONE));
                    }
                    tables.contains(&table.of)
                }
                _ => false,
            });
        let authoring = visual::authoring::Authoring::restore(&data).map_err(|_| "restore")?;
        let input = compiler::Input::capture(&authoring, |_| None)?;
        let generated = compiler::compile(&input)?;
        let _turn = crate::TURN
            .lock()
            .map_err(|_| "the store lock was poisoned")?;
        let store = crate::store_of(builder::Profile::Debug)?;
        let idle = std::sync::atomic::AtomicBool::new(false);
        store.build(&generated, builder::Profile::Debug, &idle)?;
    }
    Ok(())
}
