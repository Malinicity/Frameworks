//! Cycles of calls that do not show as a function calling itself: through
//! collapsed graphs, reusable macros, overrides and other documents.

use crate::support::{Fixture, Made, Outcome};
use visual::authoring::{Authoring, Code, Extraction, MAX_DOCUMENTS, Refactor};
use visual::document::{DocumentId, GraphId};
use visual::graph::{GraphError, Kind, NodeId, Session, SymbolId};

#[derive(Clone, Copy)]
struct Declared {
    id: SymbolId,
    graph: GraphId,
}

fn function(fixture: &mut Fixture) -> Made<Declared> {
    let outcome = fixture.plan_commit(&Refactor::CreateFunction)?;
    let (id, graph) = outcome.symbol.zip(outcome.graph).ok_or("no function")?;
    Ok(Declared { id, graph })
}

fn reusable(fixture: &mut Fixture) -> Made<Declared> {
    let outcome = fixture.plan_commit(&Refactor::CreateMacro)?;
    let (id, graph) = outcome.symbol.zip(outcome.graph).ok_or("no macro")?;
    Ok(Declared { id, graph })
}

/// Where recursion is reported, as graph and node.
fn found(fixture: &Fixture) -> Vec<(GraphId, Option<NodeId>)> {
    let findings = fixture.authoring.diagnostics();
    let recursive = findings.iter().filter(|f| f.code == Code::RecursiveCall);
    recursive.map(|f| (f.graph, f.node)).collect()
}

#[test]
fn a_call_inside_a_collapsed_graph_is_part_of_its_function() -> Outcome {
    let mut fixture = Fixture::new()?;
    let f = function(&mut fixture)?;
    let call = fixture.place_in(f.graph, Kind::Call(f.id), 300)?;
    assert_eq!(found(&fixture), [(f.graph, Some(call))]);
    let outcome = fixture.plan_commit(&Refactor::Extract {
        graph: f.graph,
        nodes: Vec::from([call]),
        into: Extraction::Collapse,
    })?;
    let inner = outcome.graph.ok_or("nothing was collapsed")?;
    let reported: Vec<GraphId> = found(&fixture).into_iter().map(|(g, _)| g).collect();
    assert_eq!(reported, [inner]);
    Ok(())
}

#[test]
fn a_call_inside_a_macro_is_reported_where_the_function_uses_the_macro() -> Outcome {
    let mut fixture = Fixture::new()?;
    let f = function(&mut fixture)?;
    let m = reusable(&mut fixture)?;
    fixture.place_in(m.graph, Kind::Call(f.id), 300)?;
    assert_eq!(found(&fixture), [], "an unused macro calls nothing");
    let used = fixture.place_in(f.graph, Kind::Expand(m.id), 300)?;
    assert_eq!(found(&fixture), [(f.graph, Some(used))]);
    Ok(())
}

#[test]
fn a_cycle_of_two_functions_through_a_macro_is_reported_in_both() -> Outcome {
    let mut fixture = Fixture::new()?;
    let first = function(&mut fixture)?;
    let second = function(&mut fixture)?;
    let m = reusable(&mut fixture)?;
    fixture.place_in(m.graph, Kind::Call(second.id), 300)?;
    let used = fixture.place_in(first.graph, Kind::Expand(m.id), 300)?;
    assert_eq!(found(&fixture), []);
    let back = fixture.place_in(second.graph, Kind::Call(first.id), 300)?;
    let mut reported = found(&fixture);
    reported.sort();
    let mut expected = [(first.graph, Some(used)), (second.graph, Some(back))];
    expected.sort();
    assert_eq!(reported, expected);
    Ok(())
}

#[test]
fn a_macro_that_calls_an_unrelated_function_is_not_recursion() -> Outcome {
    let mut fixture = Fixture::new()?;
    let caller = function(&mut fixture)?;
    let other = function(&mut fixture)?;
    let m = reusable(&mut fixture)?;
    fixture.place_in(m.graph, Kind::Call(other.id), 300)?;
    fixture.place_in(caller.graph, Kind::Expand(m.id), 300)?;
    assert_eq!(found(&fixture), []);
    Ok(())
}

/// `work` of a base class, `work` of a derived class overriding it, and `step`
/// of the base class, which calls `work`.
#[test]
fn a_call_that_an_override_turns_back_is_recursion() -> Outcome {
    let mut fixture = Fixture::new()?;
    let base = fixture.declare(&Refactor::CreateClass)?;
    let derived = fixture.declare(&Refactor::CreateClass)?;
    fixture.plan_commit(&Refactor::Reparent {
        class: derived,
        base: Some(base),
    })?;
    let work = function(&mut fixture)?;
    let step = function(&mut fixture)?;
    let replacement = function(&mut fixture)?;
    let mut data = fixture.snapshot()?;
    for item in &mut data.symbols.functions {
        if item.id == work.id || item.id == step.id {
            item.owner = Some(base);
        }
        if item.id == replacement.id {
            item.owner = Some(derived);
            item.overrides = Some(work.id);
        }
    }
    let class = |id: SymbolId| {
        let found = data.symbols.class(id);
        found.map(|class| class.name.to_string()).ok_or("no class")
    };
    let (of_base, of_derived) = (class(base)?, class(derived)?);
    let qualified = |class: &str, name: &str| {
        let mut text = String::from(class);
        text.push('.');
        text.push_str(name);
        text
    };
    for named in &mut data.graphs {
        if named.id == work.graph {
            named.name = qualified(&of_base, "work").into();
        } else if named.id == step.graph {
            named.name = qualified(&of_base, "step").into();
        } else if named.id == replacement.graph {
            named.name = qualified(&of_derived, "work").into();
        }
    }
    fixture.authoring = Authoring::restore(&data).map_err(|error| error.message())?;
    let out = fixture.place_in(step.graph, Kind::Call(work.id), 300)?;
    assert_eq!(found(&fixture), [], "no override calls back yet");
    let back = fixture.place_in(replacement.graph, Kind::Call(step.id), 300)?;
    let mut reported = found(&fixture);
    reported.sort();
    let mut expected = [(step.graph, Some(out)), (replacement.graph, Some(back))];
    expected.sort();
    assert_eq!(reported, expected);
    Ok(())
}

/// A document with one class holding one function.
fn document(number: u128) -> Made<(Fixture, SymbolId, Declared)> {
    let session = Session::new(256, 256).map_err(GraphError::message)?;
    let graphs = [(Box::from("Main"), session)];
    let authoring = Authoring::new(DocumentId::new(number), graphs);
    let mut fixture = Fixture {
        authoring: authoring.map_err(|error| error.message())?,
        main: GraphId::new(0),
    };
    let class = fixture.declare(&Refactor::CreateClass)?;
    let owned = function(&mut fixture)?;
    fixture.plan_commit(&Refactor::SetOwner {
        id: owned.id,
        owner: Some(class),
    })?;
    Ok((fixture, class, owned))
}

/// Import `class` of `source` into `fixture` and give back the identity its
/// first function has here.
fn take(fixture: &mut Fixture, source: &Authoring, class: SymbolId) -> Made<SymbolId> {
    let import = fixture.declare(&Refactor::Import {
        document: source.id(),
        symbol: class,
        name: "Other".into(),
    })?;
    let interface = fixture
        .authoring
        .interface_of(import, |id| (id == source.id()).then_some(source))
        .ok_or("the import did not resolve")?;
    fixture.plan_commit(&Refactor::UpdateImport {
        id: import,
        interface,
    })?;
    let held = fixture.authoring.symbols().import(import);
    let member = held.and_then(|import| import.members.first());
    Ok(member.ok_or("nothing was taken")?.id)
}

#[test]
fn a_cycle_through_another_document_is_found_when_that_document_is_open() -> Outcome {
    let (mut here, own_class, own) = document(99)?;
    let (mut there, their_class, theirs) = document(7)?;
    let heal = take(&mut here, &there.authoring, their_class)?;
    let out = here.place_in(own.graph, Kind::Call(heal), 300)?;
    let back = take(&mut there, &here.authoring, own_class)?;
    there.place_in(theirs.graph, Kind::Call(back), 300)?;
    let recursive = |findings: Vec<visual::authoring::Diagnostic>| {
        let found = findings.into_iter();
        let found = found.filter(|f| f.code == Code::RecursiveCall);
        found.map(|f| f.node).collect::<Vec<_>>()
    };
    assert_eq!(recursive(here.authoring.diagnostics()), []);
    let other = &there.authoring;
    let open = |id: DocumentId| (id == other.id()).then_some(other);
    assert_eq!(
        recursive(here.authoring.diagnostics_with(open)),
        [Some(out)]
    );
    Ok(())
}

/// Documents that each import the class of the next one, the first of them
/// being the one that is analyzed.
fn chain(length: u128) -> Made<Vec<Fixture>> {
    let mut documents: Vec<Fixture> = Vec::new();
    let mut next_class = None;
    for id in (1..=length).rev() {
        let (mut fixture, class, _) = document(id)?;
        if let Some((_, imported)) = next_class.take() {
            let source: &Fixture = documents.first().ok_or("no document")?;
            take(&mut fixture, &source.authoring, imported)?;
        }
        next_class = Some((id, class));
        documents.insert(0, fixture);
    }
    Ok(documents)
}

fn unfollowed(documents: &[Fixture]) -> Made<usize> {
    let first = documents.first().ok_or("no document")?;
    let open = |id: DocumentId| {
        documents
            .iter()
            .map(|d| &d.authoring)
            .find(|a| a.id() == id)
    };
    let findings = first.authoring.diagnostics_with(open);
    Ok(findings.iter().filter(|f| f.code.id() == "FW0032").count())
}

#[test]
fn a_dependency_chain_within_the_bound_is_fully_followed() -> Outcome {
    assert_eq!(unfollowed(&chain(20)?)?, 0);
    Ok(())
}

#[test]
fn a_chain_beyond_the_bound_says_that_recursion_was_not_ruled_out() -> Outcome {
    assert_eq!(unfollowed(&chain(MAX_DOCUMENTS as u128 + 1)?)?, 1);
    Ok(())
}
