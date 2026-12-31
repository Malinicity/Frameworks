//! A weak reference is used where an object is asked for: it is checked at
//! each use, as a reference by identity is, and counted only while it is used.

use super::support::{Fixture, Made, Outcome, port};
use compiler::{Input, compile};
use visual::authoring::Refactor;
use visual::catalog::{Availability, Catalog, Owner};
use visual::graph::{DataType, Kind, Literal, Pin, Refer, SymbolId};
use visual::semantic::{Holding, NativeSort};

/// A function that stores what a weak variable names in an object variable,
/// stores it back, and answers whether the weak one is still valid. The builder
/// tests build what it emits.
pub(super) fn used(fixture: &mut Fixture, class: SymbolId) -> Outcome {
    let answer = port("alive", Literal::Boolean(false));
    let mut look = fixture.function("look", Vec::new(), Vec::from([answer]))?;
    let kept = fixture.variable(look.id, "kept", DataType::Weak(class))?;
    let held = fixture.variable(look.id, "held", DataType::Object(class))?;
    let graph = look.graph;
    let read = fixture.place_in(graph, Kind::Get(kept))?;
    let store = fixture.place_in(graph, Kind::Set(held))?;
    let strong = fixture.place_in(graph, Kind::Get(held))?;
    let release = fixture.place_in(graph, Kind::Set(kept))?;
    let valid = fixture.place_in(graph, Kind::Refer(Refer::Valid(class)))?;
    let ret = fixture.returns(&mut look)?;
    let alive = fixture.port_of(look.id, false, 0)?;
    for (from, to) in [
        ((look.entry, Pin::Next), (store, Pin::Enter)),
        ((read, Pin::Value), (store, Pin::Value)),
        ((store, Pin::Next), (release, Pin::Enter)),
        ((strong, Pin::Value), (release, Pin::Value)),
        ((release, Pin::Next), (ret, Pin::Enter)),
        ((read, Pin::Value), (valid, Pin::Value)),
        ((valid, Pin::Result), (ret, alive)),
    ] {
        fixture.connect_in(graph, from, to)?;
    }
    Ok(())
}

fn source(fixture: &Fixture, catalog: Option<&Catalog>) -> Made<String> {
    let input = Input::capture(&fixture.authoring, |_| None)?;
    let generated = match catalog {
        Some(catalog) => compile(&input.against(Some(catalog)))?,
        None => compile(&input)?,
    };
    Ok(generated.files.iter().map(|file| &*file.text).collect())
}

#[test]
fn a_weak_variable_is_read_written_and_asked_about() -> Outcome {
    let mut fixture = Fixture::new(91)?;
    let hero = fixture.class("Hero")?;
    used(&mut fixture, hero)?;
    let source = source(&fixture, None)?;
    assert!(source.contains("support::is::<"), "{source}");
    Ok(())
}

/// An engine class that is counted, taken into the document from its catalog.
pub(super) fn counted(fixture: &mut Fixture) -> Made<(Catalog, SymbolId)> {
    let owner = Owner {
        name: "Curve".into(),
        sort: NativeSort::Class,
        holding: Holding::Counted,
        lineage: ["Resource", "RefCounted", "Object"].map(Box::from).into(),
        required: Vec::new(),
        creatable: true,
        availability: Availability::Available,
        help: "".into(),
        members: Vec::new(),
    };
    let catalog = Catalog::new("4.8", Vec::from([owner]), Vec::new());
    let catalog = catalog.ok_or("the catalog is not well formed")?;
    let offer = catalog.offer_class("Curve").ok_or("it cannot be used")?;
    let curve = fixture.declare(&Refactor::Take(Box::new(offer)))?;
    Ok((catalog, curve))
}

#[test]
fn a_weak_variable_of_a_counted_class_is_found_without_faulting() -> Outcome {
    let mut fixture = Fixture::new(92)?;
    let (catalog, curve) = counted(&mut fixture)?;
    used(&mut fixture, curve)?;
    let source = source(&fixture, Some(&catalog))?;
    assert!(source.contains("support::Held::found("), "{source}");
    assert!(!source.contains("support::Held::gained(&"), "{source}");
    Ok(())
}
