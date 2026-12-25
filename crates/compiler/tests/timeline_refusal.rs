//! A timeline of a class that is not a node is refused by its own name.

#[allow(dead_code)]
#[path = "cases/support.rs"]
mod support;

use compiler::{Input, Origin, compile};
use support::{Fixture, Outcome};
use visual::authoring::Refactor;
use visual::catalog::{Availability, Catalog, Owner};
use visual::semantic::{Holding, NativeSort};

#[test]
fn a_timeline_needs_a_class_that_is_a_node() -> Outcome {
    let owner = Owner {
        name: "Resource".into(),
        sort: NativeSort::Class,
        holding: Holding::Counted,
        lineage: Vec::from([Box::from("RefCounted"), Box::from("Object")]),
        required: Vec::new(),
        creatable: true,
        availability: Availability::Available,
        help: "".into(),
        members: Vec::new(),
    };
    let catalog = Catalog::new("4.8", Vec::from([owner]), Vec::new());
    let catalog = catalog.ok_or("the catalog is not well formed")?;
    let mut fixture = Fixture::new(81)?;
    let offer = catalog.offer_class("Resource").ok_or("no class")?;
    let base = fixture.declare(&Refactor::Take(Box::new(offer)))?;
    // Declared while the class is a node, which it is no longer afterwards.
    let class = fixture.class("Fade")?;
    let timeline = fixture.declare(&Refactor::CreateTimeline(class))?;
    fixture.commit(&Refactor::Reparent {
        class,
        base: Some(base),
    })?;

    let input = Input::capture(&fixture.authoring, |_| None)?;
    let told = compile(&input).err().ok_or("it compiled")?;
    let first = told.all().first().ok_or("nothing was said")?;
    assert_eq!(
        first.to_string(),
        "FC0037: A timeline needs a class that is a node: only a node sees time pass."
    );
    let at = Origin::declaration(fixture.authoring.id(), timeline);
    assert_eq!(first.origin, Some(at));
    Ok(())
}
