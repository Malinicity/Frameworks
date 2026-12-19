//! Functions of a class that take the place of those of the engine.

use crate::engine::{catalog, offered};
use crate::support::{Fixture, Made, Outcome};
use visual::authoring::{Code, Inherited, Refactor, StructureError};
use visual::graph::{DataType, Kind, SymbolId};
use visual::semantic::Purity;

/// A class that extends the engine's `Texture2D`.
fn texture(fixture: &mut Fixture) -> Made<SymbolId> {
    let base = catalog()
        .and_then(|catalog| catalog.offer_class("Texture2D"))
        .ok_or("no class")?;
    let base = fixture.plan_commit(&Refactor::Take(Box::new(base)))?.symbol;
    let class = fixture.plan_commit(&Refactor::CreateClass)?;
    let class = class.symbol.ok_or("no class")?;
    fixture.plan_commit(&Refactor::Reparent { class, base })?;
    Ok(class)
}

fn own(class: SymbolId, name: &str) -> Made<Refactor> {
    let catalog = catalog().ok_or("no catalog")?;
    let offer = offered(&catalog, "Texture2D", name)?;
    let inherited = Inherited::Offered(Box::new(offer));
    Ok(Refactor::Override { class, inherited })
}

fn lacks(fixture: &Fixture) -> usize {
    let found = fixture.authoring.diagnostics();
    let codes = found.iter().map(|found| found.code);
    codes.filter(|code| *code == Code::MissingMethod).count()
}

#[test]
fn a_class_takes_the_place_of_a_function_of_the_engine_in_one_step() -> Outcome {
    let mut fixture = Fixture::new()?;
    let class = texture(&mut fixture)?;
    let before = fixture.snapshot()?.symbols;
    let made = fixture.plan_commit(&own(class, "_get_width")?)?;
    let (id, graph) = made.symbol.zip(made.graph).ok_or("nothing was made")?;
    let symbols = fixture.authoring.symbols();
    let function = symbols.function(id).ok_or("no function")?;
    assert_eq!(function.owner, Some(class));
    assert_eq!(function.purity, Purity::Pure);
    assert!(function.inputs.is_empty());
    let gives: Vec<DataType> = function.outputs.iter().map(|port| port.ty()).collect();
    assert_eq!(gives, [DataType::Integer]);
    assert!(
        function
            .overrides
            .and_then(|id| symbols.native_member(id))
            .is_some_and(|(_, member)| &*member.name == "_get_width")
    );
    let name = fixture.authoring.name(graph).ok_or("no name")?;
    assert!(name.ends_with("._get_width"), "{name}");
    let body = fixture.authoring.session(graph).ok_or("no body")?.graph();
    let kinds: Vec<Kind> = body.nodes().map(|node| node.kind()).collect();
    assert_eq!(kinds, [Kind::Entry(id), Kind::Return(id)]);
    assert_eq!(fixture.reopened()?, fixture.snapshot()?);

    let again = fixture.authoring.plan(&own(class, "_get_width")?);
    assert!(again.is_err(), "it has one already");
    fixture.undo()?;
    assert_eq!(fixture.snapshot()?.symbols, before);
    Ok(())
}

#[test]
fn only_what_the_engine_lets_a_class_replace_is_replaced() -> Outcome {
    let mut fixture = Fixture::new()?;
    let class = texture(&mut fixture)?;
    let refused = fixture.authoring.plan(&own(class, "get_width")?);
    assert_eq!(refused.err(), Some(StructureError::IncompatibleOverride));
    let other = fixture.plan_commit(&Refactor::CreateClass)?;
    let other = other.symbol.ok_or("no class")?;
    let refused = fixture.authoring.plan(&own(other, "_get_width")?);
    assert_eq!(refused.err(), Some(StructureError::IncompatibleOverride));
    Ok(())
}

#[test]
fn a_class_is_incomplete_until_it_has_every_function_its_base_requires() -> Outcome {
    let mut fixture = Fixture::new()?;
    let class = texture(&mut fixture)?;
    assert_eq!(lacks(&fixture), 1);
    fixture.plan_commit(&own(class, "_shade")?)?;
    for name in ["_get_width", "_get_height"] {
        fixture.plan_commit(&own(class, name)?)?;
        assert_eq!(lacks(&fixture), 1, "{name} is not all of it");
    }
    fixture.plan_commit(&own(class, "_redraw")?)?;
    assert_eq!(lacks(&fixture), 0);
    let symbols = fixture.authoring.symbols();
    let names = symbols.required_methods(class).iter();
    let names: Vec<(&str, bool)> = names.map(|held| (&*held.name, held.constant)).collect();
    let asked = [
        ("_get_height", true),
        ("_get_width", true),
        ("_redraw", false),
    ];
    assert_eq!(names, asked);
    assert_eq!(fixture.reopened()?, fixture.snapshot()?);

    // A class that inherits from one that has them needs none of its own.
    let heir = fixture.plan_commit(&Refactor::CreateClass)?.symbol;
    let heir = heir.ok_or("no class")?;
    let base = Some(class);
    fixture.plan_commit(&Refactor::Reparent { class: heir, base })?;
    assert_eq!(lacks(&fixture), 0);
    Ok(())
}

#[test]
fn a_class_extends_one_of_the_engine_in_one_step() -> Outcome {
    let mut fixture = Fixture::new()?;
    let class = fixture.plan_commit(&Refactor::CreateClass)?;
    let class = class.symbol.ok_or("no class")?;
    let base = catalog().and_then(|catalog| catalog.offer_class("CharacterBody2D"));
    let base = Box::new(base.ok_or("no class")?);
    let extend = Refactor::Extend { class, base };
    fixture.plan_commit(&extend)?;
    let symbols = fixture.authoring.symbols();
    let lineage = symbols.engine_lineage(class);
    assert_eq!(lineage.first(), Some(&"CharacterBody2D"));
    assert!(fixture.authoring.plan(&extend).is_err(), "nothing changes");
    fixture.undo()?;
    assert!(fixture.authoring.symbols().natives.is_empty());
    Ok(())
}
