//! Content of a kind this version does not know, kept as it was written.

use crate::support::{Made, Outcome};
use visual::authoring::{Authoring, Code};
use visual::document::{DocumentData, Problem, Proposal, Side, decode, encode};
use visual::graph::{Edit, GraphError, Kind, Node, NodeId};

const BEFORE: &str = "frameworks-document 8
catalog core 1
document 0000000000000000000000000000002a
graphs next=1
symbols next=0
graph 0 \"Main\"
counters nodes=4 edges=3 frames=0
node 0 literal-i64 character value 3
";
const STRANGE: &str =
    "node 1 hover-board=\"a b\"  character  disabled mode:(fast,  4) \"Kept \\\"title\\\"\"\n";
const AFTER: &str = "node 2 select:i64 character
node 3 literal-bool character value true
edge 1 0.value -> 1.lift
edge 2 1.p0x -> 2.true
edge 3 3.value -> 2.condition
layout
place 0 0 0
place 1 200 0
place 2 400 0
place 3 200 90
end graph
end document
";

fn text(strange: &str) -> String {
    [BEFORE, strange, AFTER].concat()
}

fn read(source: &str) -> Made<DocumentData> {
    Ok(decode(source).map_err(|error| error.problem.message())?)
}

fn written(data: &DocumentData) -> Made<String> {
    Ok(encode(data).map_err(|error| error.problem.message())?)
}

fn saved(authoring: &Authoring) -> Made<String> {
    written(&authoring.snapshot().map_err(|error| error.message())?)
}

#[test]
fn what_is_not_known_is_written_back_as_it_was_read() -> Outcome {
    let source = text(STRANGE);
    let data = read(&source)?;
    assert_eq!(written(&data)?, source);
    let mut authoring = Authoring::restore(&data).map_err(|error| error.message())?;
    assert_eq!(saved(&authoring)?, source);
    let graph = authoring.graphs().next().ok_or("no graph")?.0;
    let session = authoring.session(graph).ok_or("no session")?;
    let strange = session.graph().nodes().nth(1).ok_or("no node")?;
    let id = strange.id();
    let unknown = |node: &&Node| matches!(node.kind(), Kind::Unknown(_));
    assert_eq!(session.graph().nodes().filter(unknown).count(), 1);
    assert!(matches!(strange.kind(), Kind::Unknown(_)));
    assert!(strange.title().starts_with("hover-board"));
    let pins = (strange.inputs().len(), strange.outputs().len());
    assert_eq!(pins, (1, 1));
    let found = authoring.diagnostics();
    let found: Vec<_> = found.iter().filter(|d| d.node == Some(id)).collect();
    assert!(matches!(found.as_slice(), [one] if one.code == Code::UnknownNode));
    refuses_a_change_it_could_not_write(&mut authoring, id)?;
    Ok(())
}

fn refuses_a_change_it_could_not_write(authoring: &mut Authoring, id: NodeId) -> Outcome {
    let graph = authoring.graphs().next().ok_or("no graph")?.0;
    let revision = authoring.session(graph).ok_or("no session")?.revision();
    let renamed = authoring
        .edit(graph)
        .apply(revision, Edit::Rename(id, "Other".into()));
    assert_eq!(renamed, Err(GraphError::Unresolved));
    let editing = authoring.edit(graph);
    let deleted = editing.apply(revision, Edit::Delete(id));
    deleted.map_err(|error| error.message())?;
    let left = saved(authoring)?;
    assert!(!left.contains("hover-board") && !left.contains("lift"));
    Ok(())
}

#[test]
fn a_hostile_size_is_refused_before_it_is_kept() {
    let long = "x".repeat(5000);
    let wide = text(&["node 1 odd character \"", &long, "\"\n"].concat());
    let pin = text(STRANGE).replace("1.lift", &["1.", &long].concat());
    for source in [wide, pin] {
        let problem = decode(&source).map_err(|error| error.problem);
        assert_eq!(problem.err(), Some(Problem::UnknownTooLarge));
    }
    // A pin that is not known belongs to a node that is not known.
    let damaged = text(STRANGE).replace("2.condition", "2.lift");
    let problem = decode(&damaged).map_err(|error| error.problem);
    assert_eq!(problem.err(), Some(Problem::UnknownName));
}

#[test]
fn two_versions_that_hold_the_same_merge_without_a_conflict() -> Outcome {
    let base = read(&text(STRANGE))?;
    // Another node of the same sort comes first, so nothing has the number
    // it has on the other side.
    let added = text(STRANGE).replace(
        "node 0 literal-i64 character value 3",
        "node 0 glider character",
    );
    let external = read(&added)?;
    let moved = read(&text(STRANGE).replace("place 2 400 0", "place 2 500 0"))?;
    let proposal = Proposal::new(&base, &moved, &external).map_err(|error| error.message())?;
    assert!(proposal.conflicts().is_empty());
    let decisions: &[Side] = &[];
    let merged = proposal
        .resolve(decisions)
        .map_err(|error| error.message())?;
    let merged = written(&merged)?;
    assert_eq!(merged, added.replace("place 2 400 0", "place 2 500 0"));
    Ok(())
}
