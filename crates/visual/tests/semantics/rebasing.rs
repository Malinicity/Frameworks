//! Identities of what another program created, when both sides counted on from
//! the same base.

use crate::support::{Fixture, Made, Outcome};
use visual::authoring::{Authoring, Refactor};
use visual::document::{DocumentData, DocumentId, MergeError, NamedGraph, Proposal};
use visual::graph::{Counters, DataType, Kind, SymbolId};

fn base() -> Made<DocumentData> {
    let mut fixture = Fixture::new()?;
    fixture.place(Kind::Print)?;
    fixture.snapshot()
}

fn counted(data: &DocumentData, change: impl FnOnce(&mut Counters)) -> DocumentData {
    let mut data = data.clone();
    if let Some(NamedGraph { data: graph, .. }) = data.graphs.first_mut() {
        change(&mut graph.counters);
    }
    data
}

fn refused(base: &DocumentData, local: &DocumentData, external: &DocumentData) {
    let outcome = Proposal::new(base, local, external);
    assert_eq!(outcome.err(), Some(MergeError::Exhausted));
}

#[test]
fn declaration_identities_that_do_not_fit_refuse_the_merge() -> Outcome {
    let base = base()?;
    let mut local = base.clone();
    local.next_symbol = u32::MAX - 1;
    let mut external = base.clone();
    external.next_symbol = 3;
    refused(&base, &local, &external);
    Ok(())
}

#[test]
fn graph_identities_that_do_not_fit_refuse_the_merge() -> Outcome {
    let base = base()?;
    let mut local = base.clone();
    local.next_graph = u32::MAX;
    let mut external = base.clone();
    external.next_graph = 2;
    refused(&base, &local, &external);
    Ok(())
}

#[test]
fn node_identities_that_do_not_fit_refuse_the_merge() -> Outcome {
    let base = base()?;
    let local = counted(&base, |c| c.nodes = usize::MAX);
    let external = counted(&base, |c| c.nodes = 3);
    refused(&base, &local, &external);
    Ok(())
}

#[test]
fn connection_identities_that_do_not_fit_refuse_the_merge() -> Outcome {
    let base = base()?;
    let local = counted(&base, |c| c.edges = u64::MAX);
    let external = counted(&base, |c| c.edges = 1);
    refused(&base, &local, &external);
    Ok(())
}

#[test]
fn frame_identities_that_do_not_fit_refuse_the_merge() -> Outcome {
    let base = base()?;
    let local = counted(&base, |c| c.frames = usize::MAX);
    let external = counted(&base, |c| c.frames = 1);
    refused(&base, &local, &external);
    Ok(())
}

#[test]
fn counters_at_the_last_value_that_fits_still_merge() -> Outcome {
    let base = base()?;
    let local = counted(&base, |c| c.edges = u64::MAX - 1);
    let external = counted(&base, |c| c.edges = 1);
    let proposal = Proposal::new(&base, &local, &external);
    let merged = proposal
        .and_then(|proposal| proposal.resolve(&[]))
        .map_err(MergeError::message)?;
    let edges = merged.graphs.first().map(|graph| graph.data.counters.edges);
    assert_eq!(edges, Some(u64::MAX));
    Ok(())
}

#[test]
fn what_each_side_declared_keeps_its_own_references() -> Outcome {
    let base = base()?;
    let version = |name: &str, import: bool| -> Made<DocumentData> {
        let mut fixture = Fixture::new()?;
        let restored = Authoring::restore(&base);
        fixture.authoring = restored.map_err(|error| error.message())?;
        let id = fixture.declare(&Refactor::CreateStructure)?;
        fixture.rename(id, name)?;
        fixture.place(Kind::Literal(DataType::Struct(id)))?;
        if import {
            fixture.declare(&Refactor::Import {
                document: DocumentId::new(99),
                symbol: SymbolId::new(0),
                name: "Elsewhere".into(),
            })?;
        }
        fixture.snapshot()
    };
    let (local, external) = (version("Mine", false)?, version("Theirs", true)?);
    let proposal = Proposal::new(&base, &local, &external).map_err(MergeError::message)?;
    let sides = Vec::from_iter(
        proposal
            .conflicts()
            .iter()
            .map(|_| visual::document::Side::Local),
    );
    let merged = proposal.resolve(&sides).map_err(MergeError::message)?;
    let symbols = &merged.symbols;
    let mut names: Vec<&str> = symbols.structures.iter().map(|item| &*item.name).collect();
    names.sort_unstable();
    assert_eq!(names, ["Mine", "Theirs"]);
    let import = symbols.imports.first().ok_or("no import")?;
    assert_eq!(import.symbol, Some(SymbolId::new(0)));
    assert!(import.id.number() > 0);
    Ok(())
}
