//! How the compiler's time and output grow with the size of a document.

use super::support::{Fixture, Made, Outcome, port};
use compiler::{Bound, Input, Origin, Reason, compile};
use std::time::Instant;
use visual::authoring::{Authoring, Refactor};
use visual::graph::{DataType, Kind, Literal, Pin};

const LINKS: usize = 300;

/// A document of `functions` functions, each a chain of `LINKS` additions.
fn document(functions: usize) -> Made<Fixture> {
    let int = |name: &str| port(name, Literal::Integer(0));
    let mut fixture = Fixture::new(9)?;
    for at in 0..functions {
        let name = ["chain", &at.to_string()].concat();
        let mut f = fixture.function(&name, vec![int("a")], vec![int("r")])?;
        let ret = fixture.returns(&mut f)?;
        let input = fixture.port_of(f.id, true, 0)?;
        let out = fixture.port_of(f.id, false, 0)?;
        let mut previous = (f.entry, input);
        for _ in 0..LINKS {
            let node = fixture.place_in(f.graph, Kind::AddInteger)?;
            fixture.connect_in(f.graph, previous, (node, Pin::Left))?;
            fixture.connect_in(f.graph, (f.entry, input), (node, Pin::Right))?;
            previous = (node, Pin::Result);
        }
        fixture.connect_in(f.graph, previous, (ret, out))?;
        fixture.connect_in(f.graph, (f.entry, Pin::Next), (ret, Pin::Enter))?;
        // The history of a document holds 16,384 steps and a function of this
        // size takes about 900: saving and reopening the document starts a new
        // one, as an author does, so that a document of ten thousand nodes can
        // be made.
        if at % 8 == 7 {
            let saved = fixture
                .authoring
                .snapshot()
                .map_err(|_| "the document did not save")?;
            fixture.authoring =
                Authoring::restore(&saved).map_err(|_| "the document did not reopen")?;
        }
    }
    Ok(fixture)
}

#[test]
fn compiling_grows_in_step_with_the_document_and_the_sizes_are_recorded() -> Outcome {
    let mut record = String::new();
    let mut previous = None;
    for functions in [1, 3, 10, 33] {
        let fixture = document(functions)?;
        let nodes = functions * (LINKS + 2);
        let started = Instant::now();
        let generated = compile(&Input::capture(&fixture.authoring, |_| None)?)?;
        let elapsed = started.elapsed();
        let bytes: usize = generated.files.iter().map(|file| file.text.len()).sum();
        record.push_str(
            &[
                "nodes ",
                &nodes.to_string(),
                ": compile ",
                &elapsed.as_millis().to_string(),
                " ms, generated ",
                &bytes.to_string(),
                " bytes\n",
            ]
            .concat(),
        );
        // Ten times the nodes may not cost a hundred times the time.
        if let Some((before_nodes, before)) = previous {
            let grown: f64 = elapsed.as_secs_f64() / f64::max(before, 1e-6);
            let size = nodes as f64 / f64::from(before_nodes);
            assert!(grown < size * size, "{record}");
        }
        previous = Some((u32::try_from(nodes)?, elapsed.as_secs_f64()));
    }
    std::fs::write(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/compile-scale.log"),
        record,
    )?;
    Ok(())
}

/// `levels` choices one over another. With `same`, both sides of each take the
/// one wire below; without it, two additions of the one value below.
fn choices(levels: usize, same: bool) -> Made<Fixture> {
    let mut fixture = Fixture::new(9)?;
    let mut f = fixture.function(
        "choices",
        vec![
            port("chosen", Literal::Boolean(false)),
            port("seed", Literal::Integer(0)),
        ],
        vec![port("out", Literal::Integer(0))],
    )?;
    let ret = fixture.returns(&mut f)?;
    let flag = fixture.port_of(f.id, true, 0)?;
    let seed = fixture.port_of(f.id, true, 1)?;
    let out = fixture.port_of(f.id, false, 0)?;
    let one = fixture.literal_in(f.graph, Literal::Integer(1))?;
    let two = fixture.literal_in(f.graph, Literal::Integer(2))?;
    let mut below = (f.entry, seed);
    for _ in 0..levels {
        let mut sides = [below; 2];
        if !same {
            for (side, amount) in sides.iter_mut().zip([one, two]) {
                let add = fixture.place_in(f.graph, Kind::AddInteger)?;
                fixture.connect_in(f.graph, below, (add, Pin::Left))?;
                fixture.connect_in(f.graph, (amount, Pin::Value), (add, Pin::Right))?;
                *side = (add, Pin::Result);
            }
        }
        let select = fixture.place_in(f.graph, Kind::Select(DataType::Integer))?;
        fixture.connect_in(f.graph, (f.entry, flag), (select, Pin::Condition))?;
        fixture.connect_in(f.graph, sides[0], (select, Pin::True))?;
        fixture.connect_in(f.graph, sides[1], (select, Pin::False))?;
        below = (select, Pin::Result);
    }
    fixture.connect_in(f.graph, below, (ret, out))?;
    fixture.connect_in(f.graph, (f.entry, Pin::Next), (ret, Pin::Enter))?;
    Ok(fixture)
}

fn lines(fixture: &Fixture) -> Made<usize> {
    let generated = compile(&Input::capture(&fixture.authoring, |_| None)?)?;
    let file = generated
        .files
        .iter()
        .find(|file| file.path == "src/functions.rs")
        .ok_or("functions.rs was not generated")?;
    Ok(file.text.lines().count())
}

#[test]
fn choices_between_one_wire_grow_in_step_with_their_number() -> Outcome {
    let (short, long) = (lines(&choices(12, true)?)?, lines(&choices(24, true)?)?);
    assert!(long <= short * 2, "{short} and {long}");
    Ok(())
}

#[test]
fn a_shared_value_that_would_be_written_twice_per_level_is_refused() -> Outcome {
    // Both sides of every level need the level below, which straight code
    // can only write again on each side: the bound stops it where it grows.
    assert!(lines(&choices(8, false)?)? > 0);
    let fixture = choices(24, false)?;
    let refusal = compile(&Input::capture(&fixture.authoring, |_| None)?).err();
    let told = refusal.ok_or("it compiled")?;
    let refusal = told.all().first().ok_or("nothing was said")?;
    assert!(matches!(refusal.reason, Reason::TooLarge(_)));
    assert!(refusal.origin.is_some(), "{refusal}");
    Ok(())
}

/// A method that waits `waits` times, adding to a member between the waits.
fn waiting(waits: usize) -> Made<Fixture> {
    let mut fixture = Fixture::new(9)?;
    let class = fixture.class("Patient")?;
    let int = DataType::Integer;
    let held = fixture.member(class, "held", int, Literal::Integer(1))?;
    let go = fixture.declare(&Refactor::CreateSignal { owner: Some(class) })?;
    let graph = fixture.method(class, "host", vec![], vec![])?.graph;
    let handler = fixture.place_in(graph, Kind::Handler(go))?;
    let mut ran = (handler, Pin::Next);
    for _ in 0..waits {
        let delay = fixture.place_in(graph, Kind::Delay)?;
        fixture.connect_in(graph, ran, (delay, Pin::Enter))?;
        let get = fixture.place_in(graph, Kind::Get(held))?;
        let add = fixture.place_in(graph, Kind::AddInteger)?;
        fixture.connect_in(graph, (get, Pin::Value), (add, Pin::Left))?;
        fixture.connect_in(graph, (get, Pin::Value), (add, Pin::Right))?;
        let save = fixture.place_in(graph, Kind::Set(held))?;
        fixture.connect_in(graph, (add, Pin::Result), (save, Pin::Value))?;
        fixture.connect_in(graph, (delay, Pin::Completed), (save, Pin::Enter))?;
        ran = (save, Pin::Next);
    }
    Ok(fixture)
}

#[test]
fn a_bound_that_is_passed_is_named_and_placed() -> Outcome {
    assert!(lines(&waiting(200)?).is_ok());
    let fixture = waiting(300)?;
    let refusal = compile(&Input::capture(&fixture.authoring, |_| None)?).err();
    let told = refusal.ok_or("it compiled")?;
    let refusal = told.all().first().ok_or("nothing was said")?;
    assert_eq!(refusal.reason, Reason::TooLarge(Bound::Chain));
    let said = refusal.to_string();
    assert!(said.contains("512 execution nodes"), "{said}");
    assert!(
        matches!(refusal.origin, Some(Origin::Node { .. })),
        "{said}"
    );
    Ok(())
}
