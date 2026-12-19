//! The three documents the iteration is measured on. Each declares a function
//! `probe` that answers the literal a measurement changes.

use crate::corpus;
use crate::support::{Fixture as Builder, port};
use visual::authoring::Authoring;
use visual::document::{DocumentData, GraphId};
use visual::graph::{Kind, Literal, NodeId, Pin};

pub(super) use crate::support::Made;

/// The demonstration of Run: one function that prints twice.
const DEMO: &str = include_str!("demo.fwdoc");

/// How many literals the large document adds up on top of the medium one.
const BULK: usize = 2048;
/// How many of them are placed before the undo history is emptied.
const BATCH: usize = 512;

/// What `probe` answers until a measurement changes it.
pub(super) const FIRST: i64 = 1;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Size {
    Small,
    Medium,
    Large,
}

impl Size {
    pub(super) fn named(name: &str) -> Option<Self> {
        match name {
            "small" => Some(Self::Small),
            "medium" => Some(Self::Medium),
            "large" => Some(Self::Large),
            _ => None,
        }
    }
}

pub(super) struct Fixture {
    pub(super) data: DocumentData,
    /// The body of `probe` and the node that holds what it answers.
    pub(super) graph: GraphId,
    pub(super) literal: NodeId,
    /// Graphs, nodes and functions, as declared.
    pub(super) counts: String,
}

fn document(size: Size) -> Made<Authoring> {
    match size {
        Size::Small => {
            let data = visual::document::decode(DEMO).map_err(|_| "the demonstration")?;
            Ok(Authoring::restore(&data).map_err(|_| "the demonstration did not open")?)
        }
        Size::Medium | Size::Large => corpus::document(),
    }
}

/// Saved and opened again, which empties the undo history.
fn reopened(authoring: &Authoring) -> Made<Authoring> {
    let data = authoring
        .snapshot()
        .map_err(|_| "the fixture did not save")?;
    Ok(Authoring::restore(&data).map_err(|_| "the fixture did not open")?)
}

/// What `from` answers plus a sum of `BULK` literals taken no times, as more
/// nodes of `graph`: a document has no room for more functions and still one for
/// the structural change. The tree is balanced, so that no value nests deeply.
fn bulk(builder: &mut Builder, graph: GraphId, from: (NodeId, Pin)) -> Made<(NodeId, Pin)> {
    let mut level = Vec::with_capacity(BULK);
    for number in 0..BULK {
        if number % BATCH == 0 {
            builder.authoring = reopened(&builder.authoring)?;
        }
        // Never the zero a literal starts with.
        let value = Literal::Integer(i64::try_from(number % 9 + 1)?);
        level.push((builder.literal_in(graph, value)?, Pin::Value));
    }
    while level.len() > 1 {
        let (pairs, _) = level.as_chunks::<2>();
        let mut next = Vec::with_capacity(pairs.len());
        for (index, &[left, right]) in pairs.iter().enumerate() {
            if index % BATCH == 0 {
                builder.authoring = reopened(&builder.authoring)?;
            }
            let sum = builder.place_in(graph, Kind::AddInteger)?;
            builder.connect_in(graph, left, (sum, Pin::Left))?;
            builder.connect_in(graph, right, (sum, Pin::Right))?;
            next.push((sum, Pin::Result));
        }
        level = next;
    }
    let total = level.pop().ok_or("an empty tree")?;
    let none = builder.place_in(graph, Kind::MultiplyInteger)?;
    builder.connect_in(graph, total, (none, Pin::Left))?;
    let sum = builder.place_in(graph, Kind::AddInteger)?;
    builder.connect_in(graph, from, (sum, Pin::Left))?;
    builder.connect_in(graph, (none, Pin::Result), (sum, Pin::Right))?;
    Ok((sum, Pin::Result))
}

pub(super) fn build(size: Size) -> Made<Fixture> {
    let mut builder = Builder::new(0x17E8)?;
    builder.authoring = document(size)?;
    let answer = vec![port("value", Literal::Integer(0))];
    let mut probe = builder.function("probe", vec![], answer)?;
    let ret = builder.returns(&mut probe)?;
    let value = builder.port_of(probe.id, false, 0)?;
    let literal = builder.literal_in(probe.graph, Literal::Integer(FIRST))?;
    let mut answered = (literal, Pin::Value);
    if size == Size::Large {
        answered = bulk(&mut builder, probe.graph, answered)?;
    }
    builder.connect_in(probe.graph, answered, (ret, value))?;
    builder.connect_in(probe.graph, (probe.entry, Pin::Next), (ret, Pin::Enter))?;

    let authoring = &builder.authoring;
    let (mut graphs, mut nodes, mut functions) = (0_usize, 0_usize, 0_usize);
    for (graph, _) in authoring.graphs() {
        graphs += 1;
        let held = authoring.session(graph).ok_or("missing graph")?;
        nodes += held.graph().nodes().count();
        functions += usize::from(authoring.symbols().function_of(graph).is_some());
    }
    let counts = [
        &graphs.to_string(),
        " graphs, ",
        &nodes.to_string(),
        " nodes, ",
        &functions.to_string(),
        " functions",
    ]
    .concat();
    let data = authoring
        .snapshot()
        .map_err(|_| "the fixture did not save")?;
    Ok(Fixture {
        data,
        graph: probe.graph,
        literal,
        counts,
    })
}

#[test]
fn every_size_fits_a_document_and_each_is_larger_than_the_one_before() -> Made<()> {
    let nodes = |fixture: Fixture| {
        let graphs = fixture.data.graphs.iter();
        graphs.map(|graph| graph.data.nodes.len()).sum::<usize>()
    };
    let small = nodes(build(Size::Small)?);
    let medium = nodes(build(Size::Medium)?);
    let large = nodes(build(Size::Large)?);
    assert!(small < medium, "{small} {medium}");
    assert!(medium * 2 < large, "{medium} {large}");
    // The structural change declares one function more.
    for size in [Size::Small, Size::Medium, Size::Large] {
        let graphs = build(size)?.data.graphs.len();
        assert!(graphs < visual::document::MAX_GRAPHS, "{graphs}");
    }
    Ok(())
}
