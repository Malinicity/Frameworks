//! A timeline is declared only for a class that is a node.

use std::error::Error;
use visual::authoring::{Authoring, Refactor};
use visual::catalog::{Availability, Catalog, Owner};
use visual::document::DocumentId;
use visual::graph::SymbolId;
use visual::semantic::{Holding, NativeSort};

type Made<T> = Result<T, Box<dyn Error>>;

const NEEDS_NODE: &str = "A timeline needs a class that is a node: only a node sees time pass.";

fn declare(authoring: &mut Authoring, refactor: &Refactor) -> Made<SymbolId> {
    let plan = authoring.plan(refactor).map_err(|error| error.message())?;
    let outcome = authoring.commit(plan).map_err(|error| error.message())?;
    Ok(outcome.symbol.ok_or("nothing was declared")?)
}

fn resource() -> Made<Catalog> {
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
    Ok(catalog.ok_or("the catalog is not well formed")?)
}

#[test]
fn a_timeline_is_refused_for_a_class_that_is_not_a_node() -> Made<()> {
    let authoring = Authoring::new(DocumentId::new(0x72), []);
    let mut authoring = authoring.map_err(|error| error.message())?;
    let graph = authoring.create_graph("Main");
    graph.map_err(|error| error.message())?;
    let class = declare(&mut authoring, &Refactor::CreateClass)?;
    // A class that names no base is a node.
    declare(&mut authoring, &Refactor::CreateTimeline(class))?;

    let offer = resource()?.offer_class("Resource").ok_or("no class")?;
    let base = declare(&mut authoring, &Refactor::Take(Box::new(offer)))?;
    let other = declare(&mut authoring, &Refactor::CreateClass)?;
    let reparent = Refactor::Reparent {
        class: other,
        base: Some(base),
    };
    let plan = authoring.plan(&reparent).map_err(|error| error.message())?;
    authoring.commit(plan).map_err(|error| error.message())?;

    let refused = authoring.plan(&Refactor::CreateTimeline(other)).err();
    assert_eq!(refused.map(|error| error.message()), Some(NEEDS_NODE));
    Ok(())
}
