//! What a document takes of the classes of the project's extensions, held to
//! what was last read of them.

use super::support::{Fixture, Outcome};
use compiler::{Input, Origin};
use visual::authoring::Refactor;
use visual::catalog::{Availability, Catalog, Owner};
use visual::graph::DataType;
use visual::semantic::{Holding, NativeSort};

fn class(name: &str, sort: NativeSort, lineage: &[&str]) -> Owner {
    Owner {
        name: name.into(),
        sort,
        holding: Holding::Identity,
        lineage: lineage.iter().map(|held| Box::from(*held)).collect(),
        required: Vec::new(),
        creatable: true,
        availability: Availability::Available,
        help: "".into(),
        members: Vec::new(),
    }
}

/// The engine's `Node`, and an extension's `Enemy` above which are `lineage`.
fn read(lineage: Option<&[&str]>) -> Option<Catalog> {
    let node = class("Node", NativeSort::Class, &[]);
    let enemy = lineage.map(|lineage| {
        let sort = NativeSort::Script {
            uid: "".into(),
            path: "".into(),
            engine: "Node".into(),
        };
        class("Enemy", sort, lineage)
    });
    let owners = std::iter::once(node).chain(enemy).collect();
    Catalog::new("4.8", owners, Vec::new())
}

#[test]
fn an_extension_class_only_taken_as_a_type_is_held_to_the_last_read() -> Outcome {
    let catalog = read(Some(&["Node"])).ok_or("not well formed")?;
    let mut fixture = Fixture::new(79)?;
    let offer = catalog.offer_class("Enemy").ok_or("it cannot be used")?;
    let taken = fixture.declare(&Refactor::Take(Box::new(offer)))?;
    let work = fixture.function("work", Vec::new(), Vec::new())?;
    fixture.variable(work.id, "held", DataType::Object(taken))?;
    let at = Some(Origin::declaration(fixture.authoring.id(), taken));
    let told = |catalog: &Catalog, extensions| -> Result<_, compiler::Refusals> {
        let input = Input::capture(&fixture.authoring, |_| None)?;
        let refused = input.agreeing(catalog, extensions).err();
        Ok(refused.and_then(|told| {
            let first = told.all().first()?;
            Some((first.reason.id(), first.origin.clone()))
        }))
    };
    assert_eq!(told(&catalog, true)?, None);
    let moved = read(Some(&["Node3D", "Node"])).ok_or("not well formed")?;
    assert_eq!(told(&moved, true)?, Some(("FC0030", at.clone())));
    let gone = read(None).ok_or("not well formed")?;
    assert_eq!(told(&gone, true)?, Some(("FC0031", at)));
    // A catalog of the engine alone says nothing of the project.
    assert_eq!(told(&gone, false)?, None);
    Ok(())
}
