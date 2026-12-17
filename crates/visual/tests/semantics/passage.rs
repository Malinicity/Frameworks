//! Whether execution that enters a use of a reusable macro comes out of it
//! again, judged from the body of the macro for each way in.

use crate::analysis::{Body, body};
use crate::support::{Made, Outcome};
use visual::authoring::{Code, Refactor, TunnelDraft};
use visual::document::GraphId;
use visual::graph::{Kind, NodeId, Pin, SymbolId};
use visual::semantic::Carries;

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
