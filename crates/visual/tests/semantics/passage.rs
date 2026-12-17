//! Whether execution that enters a use of a reusable macro comes out of it
//! again, judged from the body of the macro for each way in.

use crate::analysis::{Body, body};
use crate::support::{Made, Outcome};
use visual::authoring::{Code, Refactor, TunnelDraft};
use visual::document::GraphId;
use visual::graph::{DataType, Kind, NodeId, Pin, SymbolId};
use visual::semantic::{Carries, Scope};

/// A reusable macro with one execution way out and as many ways in as named.
struct Reusable {
    id: SymbolId,
    graph: GraphId,
    ways_in: Vec<Pin>,
    way_out: Pin,
    inputs: NodeId,
    outputs: NodeId,
}

fn tunnel(name: &str) -> TunnelDraft {
    TunnelDraft {
        id: None,
        name: name.into(),
        carries: Carries::Execution,
    }
}

fn reusable(body: &mut Body, names: &[&str]) -> Made<Reusable> {
    let fixture = &mut body.fixture;
    let made = fixture.plan_commit(&Refactor::CreateMacro)?;
    let (id, graph) = made.symbol.zip(made.graph).ok_or("no macro")?;
    fixture.plan_commit(&Refactor::SetTunnels {
        id,
        inputs: names.iter().map(|name| tunnel(name)).collect(),
        outputs: Vec::from([tunnel("done")]),
    })?;
    let declared = fixture.authoring.symbols().expansion(id);
    let declared = declared.ok_or("no declaration")?;
    let ways_in = declared.inputs.iter().map(|t| Pin::Port(t.id)).collect();
    let way_out = Pin::Port(declared.outputs.first().ok_or("no way out")?.id);
    let session = fixture.authoring.session(graph).ok_or("no body")?;
    let find = |kind| {
        let mut nodes = session.graph().nodes();
        nodes.find(|node| node.kind() == kind).map(|node| node.id())
    };
    Ok(Reusable {
        id,
        graph,
        ways_in,
        way_out,
        inputs: find(Kind::Inputs(id)).ok_or("no inputs node")?,
        outputs: find(Kind::Outputs(id)).ok_or("no outputs node")?,
    })
}

impl Reusable {
    fn way_in(&self, index: usize) -> Made<Pin> {
        let found = self.ways_in.get(index).copied();
        found.ok_or_else(|| "no such way in".into())
    }

    /// Lead from way in `index` to a branch whose true side comes out, and
    /// whose false side comes out too only when `whole`.
    fn branch(&self, body: &mut Body, index: usize, whole: bool) -> Outcome {
        let fixture = &mut body.fixture;
        let branch = fixture.place_in(self.graph, Kind::Branch, 300)?;
        let entered = (self.inputs, self.way_in(index)?);
        fixture.connect_in(self.graph, entered, (branch, Pin::Enter))?;
        let left = (self.outputs, self.way_out);
        fixture.connect_in(self.graph, (branch, Pin::True), left)?;
        if whole {
            fixture.connect_in(self.graph, (branch, Pin::False), left)?;
        }
        Ok(())
    }
}

/// Enter a use of `used` from the entry by `way_in`, and return after it.
fn through(body: &mut Body, used: &Reusable, way_in: Pin) -> Made<NodeId> {
    let usage = body.place(Kind::Expand(used.id))?;
    body.wire((body.entry, Pin::Next), (usage, way_in))?;
    body.returns((usage, used.way_out))?;
    Ok(usage)
}

fn open(body: &Body) -> Vec<(GraphId, Option<NodeId>, Option<Pin>)> {
    let found = body.fixture.authoring.diagnostics();
    let same = found
        .iter()
        .filter(|finding| finding.code == Code::FallThrough);
    same.map(|f| (f.graph, f.node, f.pin)).collect()
}

#[test]
fn a_path_that_ends_inside_a_macro_is_reported_at_the_use() -> Outcome {
    let mut body = body()?;
    let used = reusable(&mut body, &["run"])?;
    used.branch(&mut body, 0, false)?;
    let way_in = used.way_in(0)?;
    let usage = through(&mut body, &used, way_in)?;
    assert_eq!(open(&body), [(body.graph, Some(usage), Some(way_in))]);
    Ok(())
}

#[test]
fn a_macro_whose_paths_all_come_out_is_clean() -> Outcome {
    let mut body = body()?;
    let used = reusable(&mut body, &["run"])?;
    used.branch(&mut body, 0, true)?;
    let way_in = used.way_in(0)?;
    through(&mut body, &used, way_in)?;
    assert_eq!(open(&body), []);
    Ok(())
}

#[test]
fn a_macro_that_leads_nowhere_is_reported_at_the_use() -> Outcome {
    let mut body = body()?;
    let used = reusable(&mut body, &["run"])?;
    let way_in = used.way_in(0)?;
    let usage = through(&mut body, &used, way_in)?;
    assert_eq!(open(&body), [(body.graph, Some(usage), Some(way_in))]);
    Ok(())
}

#[test]
fn a_way_in_that_is_not_taken_does_not_count() -> Outcome {
    let mut body = body()?;
    let used = reusable(&mut body, &["run", "stop"])?;
    used.branch(&mut body, 0, true)?;
    let way_in = used.way_in(0)?;
    through(&mut body, &used, way_in)?;
    assert_eq!(open(&body), []);
    Ok(())
}

#[test]
fn only_the_way_in_that_is_taken_is_reported() -> Outcome {
    let mut body = body()?;
    let used = reusable(&mut body, &["run", "stop"])?;
    used.branch(&mut body, 0, true)?;
    let way_in = used.way_in(1)?;
    let usage = through(&mut body, &used, way_in)?;
    assert_eq!(open(&body), [(body.graph, Some(usage), Some(way_in))]);
    Ok(())
}

#[test]
fn a_path_that_ends_inside_a_nested_macro_is_reported() -> Outcome {
    let mut body = body()?;
    let inner = reusable(&mut body, &["run"])?;
    inner.branch(&mut body, 0, false)?;
    let outer = reusable(&mut body, &["run"])?;
    let nested = body
        .fixture
        .place_in(outer.graph, Kind::Expand(inner.id), 300)?;
    let entered = (outer.inputs, outer.way_in(0)?);
    body.fixture
        .connect_in(outer.graph, entered, (nested, inner.way_in(0)?))?;
    let left = (outer.outputs, outer.way_out);
    body.fixture
        .connect_in(outer.graph, (nested, inner.way_out), left)?;
    let way_in = outer.way_in(0)?;
    let usage = through(&mut body, &outer, way_in)?;
    assert_eq!(open(&body), [(body.graph, Some(usage), Some(way_in))]);
    Ok(())
}

/// A reusable macro with two ways in and two ways out, where the first way in
/// leads only to the first way out and the second only to the second.
struct Lanes {
    id: SymbolId,
    graph: GraphId,
    ways_in: [Pin; 2],
    ways_out: [Pin; 2],
    inputs: NodeId,
    outputs: NodeId,
}

fn lanes(body: &mut Body) -> Made<Lanes> {
    let fixture = &mut body.fixture;
    let made = fixture.plan_commit(&Refactor::CreateMacro)?;
    let (id, graph) = made.symbol.zip(made.graph).ok_or("no macro")?;
    fixture.plan_commit(&Refactor::SetTunnels {
        id,
        inputs: Vec::from([tunnel("first"), tunnel("second")]),
        outputs: Vec::from([tunnel("one"), tunnel("two")]),
    })?;
    let declared = fixture.authoring.symbols().expansion(id);
    let declared = declared.ok_or("no declaration")?;
    let [first, second] = declared.inputs.as_slice() else {
        return Err("expected two ways in".into());
    };
    let [one, two] = declared.outputs.as_slice() else {
        return Err("expected two ways out".into());
    };
    let ways_in = [Pin::Port(first.id), Pin::Port(second.id)];
    let ways_out = [Pin::Port(one.id), Pin::Port(two.id)];
    let session = fixture.authoring.session(graph).ok_or("no body")?;
    let find = |kind| {
        let mut nodes = session.graph().nodes();
        nodes.find(|node| node.kind() == kind).map(|node| node.id())
    };
    Ok(Lanes {
        id,
        graph,
        ways_in,
        ways_out,
        inputs: find(Kind::Inputs(id)).ok_or("no inputs node")?,
        outputs: find(Kind::Outputs(id)).ok_or("no outputs node")?,
    })
}

fn straight(body: &mut Body) -> Made<Lanes> {
    let made = lanes(body)?;
    for (way_in, way_out) in made.ways_in.into_iter().zip(made.ways_out) {
        let from = (made.inputs, way_in);
        body.fixture
            .connect_in(made.graph, from, (made.outputs, way_out))?;
    }
    Ok(made)
}

/// Lanes that are straight only because the macro they use is.
fn nested(body: &mut Body) -> Made<Lanes> {
    let inner = straight(body)?;
    let outer = lanes(body)?;
    let fixture = &mut body.fixture;
    let usage = fixture.place_in(outer.graph, Kind::Expand(inner.id), 300)?;
    for lane in 0..2 {
        let (Some(way_in), Some(inward)) = (outer.ways_in.get(lane), inner.ways_in.get(lane))
        else {
            return Err("no such way in".into());
        };
        let (Some(way_out), Some(outward)) = (outer.ways_out.get(lane), inner.ways_out.get(lane))
        else {
            return Err("no such way out".into());
        };
        fixture.connect_in(outer.graph, (outer.inputs, *way_in), (usage, *inward))?;
        fixture.connect_in(outer.graph, (usage, *outward), (outer.outputs, *way_out))?;
    }
    Ok(outer)
}

/// Enter a use of `used` by its first way in and return from its first way out.
fn first_lane(body: &mut Body, used: &Lanes) -> Made<NodeId> {
    let usage = body.place(Kind::Expand(used.id))?;
    let [way_in, _] = used.ways_in;
    let [way_out, _] = used.ways_out;
    body.wire((body.entry, Pin::Next), (usage, way_in))?;
    body.returns((usage, way_out))?;
    Ok(usage)
}

#[test]
fn a_way_out_that_the_way_in_does_not_reach_is_not_an_open_path() -> Outcome {
    let mut body = body()?;
    let used = straight(&mut body)?;
    first_lane(&mut body, &used)?;
    assert_eq!(open(&body), []);
    Ok(())
}

#[test]
fn the_same_holds_through_a_nested_macro() -> Outcome {
    let mut body = body()?;
    let used = nested(&mut body)?;
    first_lane(&mut body, &used)?;
    assert_eq!(open(&body), []);
    Ok(())
}

#[test]
fn a_way_out_opens_once_its_way_in_is_taken() -> Outcome {
    let mut body = body()?;
    let used = straight(&mut body)?;
    let usage = body.place(Kind::Expand(used.id))?;
    let branch = body.place(Kind::Branch)?;
    let [first, second] = used.ways_in;
    let [one, two] = used.ways_out;
    body.wire((body.entry, Pin::Next), (branch, Pin::Enter))?;
    body.wire((branch, Pin::True), (usage, first))?;
    body.wire((branch, Pin::False), (usage, second))?;
    body.returns((usage, one))?;
    assert_eq!(open(&body), [(body.graph, Some(usage), Some(two))]);
    Ok(())
}

#[test]
fn what_follows_a_way_out_that_is_not_reached_is_unreachable() -> Outcome {
    for deep in [false, true] {
        let mut body = body()?;
        let used = if deep {
            nested(&mut body)?
        } else {
            straight(&mut body)?
        };
        let usage = first_lane(&mut body, &used)?;
        let after = body.place(Kind::Branch)?;
        let [_, two] = used.ways_out;
        body.wire((usage, two), (after, Pin::Enter))?;
        let found = body.fixture.authoring.diagnostics();
        let unreached: Vec<_> = found
            .iter()
            .filter(|finding| finding.code == Code::UnreachableNode)
            .map(|finding| finding.node)
            .collect();
        assert_eq!(unreached, [Some(after)]);
        assert_eq!(open(&body), []);
    }
    Ok(())
}

#[test]
fn a_local_is_not_read_unassigned_along_a_way_out_that_is_not_reached() -> Outcome {
    let mut body = body()?;
    let used = straight(&mut body)?;
    let kind = body.fixture.declare(&Refactor::CreateEnumeration)?;
    let ty = DataType::Enum(kind);
    let member = body.fixture.declare(&Refactor::CreateVariable {
        scope: Scope::Member,
        ty,
    })?;
    let local = body.fixture.declare(&Refactor::CreateVariable {
        scope: Scope::Local(body.function),
        ty,
    })?;
    let branch = body.place(Kind::Branch)?;
    let usage = body.place(Kind::Expand(used.id))?;
    let source = body.place(Kind::Get(member))?;
    let write = body.place(Kind::Set(local))?;
    let read = body.place(Kind::Get(local))?;
    let reader = body.place(Kind::Set(member))?;
    let [way_in, _] = used.ways_in;
    let [one, two] = used.ways_out;
    body.wire((source, Pin::Value), (write, Pin::Value))?;
    body.wire((read, Pin::Value), (reader, Pin::Value))?;
    body.wire((body.entry, Pin::Next), (branch, Pin::Enter))?;
    body.wire((branch, Pin::True), (write, Pin::Enter))?;
    body.wire((write, Pin::Next), (reader, Pin::Enter))?;
    body.wire((branch, Pin::False), (usage, way_in))?;
    body.returns((usage, one))?;
    body.wire((usage, two), (reader, Pin::Enter))?;
    body.returns((reader, Pin::Next))?;
    assert!(!body.codes().contains(&Code::UnassignedLocal));
    Ok(())
}
