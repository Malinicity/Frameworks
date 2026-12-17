//! Where the execution of a function body may end.

use crate::analysis::{Body, body};
use crate::support::{Made, Outcome};
use visual::authoring::{Code, Extraction, Refactor};
use visual::document::GraphId;
use visual::graph::{Edit, Endpoint, GraphError, Kind, NodeId, Pin};

fn at(body: &Body, code: Code) -> Vec<Option<NodeId>> {
    let found = body.fixture.authoring.diagnostics();
    let same = found.iter().filter(|finding| finding.code == code);
    same.map(|finding| finding.node).collect()
}

#[test]
fn a_return_that_only_an_event_leads_to_is_isolated() -> Outcome {
    let mut b = body()?;
    let event = b.place(Kind::Damage)?;
    let end = b.returns((event, Pin::Next))?;
    let print = b.place(Kind::Print)?;
    b.wire((b.entry, Pin::Next), (print, Pin::Enter))?;
    assert_eq!(at(&b, Code::IsolatedReturn), [Some(end)]);
    assert_eq!(at(&b, Code::FallThrough), [Some(print)]);
    Ok(())
}

#[test]
fn an_event_inside_a_function_is_reported_where_it_stands() -> Outcome {
    let mut b = body()?;
    b.returns((b.entry, Pin::Next))?;
    let event = b.place(Kind::Damage)?;
    assert_eq!(at(&b, Code::MisplacedRoot), [Some(event)]);
    Ok(())
}

#[test]
fn an_event_in_a_free_graph_is_where_it_belongs() -> Outcome {
    let mut b = body()?;
    b.returns((b.entry, Pin::Next))?;
    b.fixture.place(Kind::Damage)?;
    assert_eq!(b.codes(), []);
    Ok(())
}

#[test]
fn a_body_without_an_entry_still_reports_its_return() -> Outcome {
    let mut b = body()?;
    let end = b.place(Kind::Return(b.function))?;
    let session = b.fixture.authoring.session(b.graph).ok_or("no body")?;
    let revision = session.revision();
    let deleted = b.fixture.authoring.edit(b.graph);
    let deleted = deleted.delete_nodes(revision, &[b.entry]);
    deleted.map_err(GraphError::message)?;
    assert!(b.codes().contains(&Code::MissingEntry));
    assert_eq!(at(&b, Code::IsolatedReturn), [Some(end)]);
    Ok(())
}

#[test]
fn a_function_without_results_may_simply_end() -> Outcome {
    let mut b = body()?;
    b.fixture.plan_commit(&Refactor::SetSignature {
        id: b.function,
        inputs: Vec::new(),
        outputs: Vec::new(),
    })?;
    let print = b.place(Kind::Print)?;
    b.wire((b.entry, Pin::Next), (print, Pin::Enter))?;
    assert!(!b.codes().contains(&Code::FallThrough));
    Ok(())
}

/// A body whose Print was collapsed: the use leads to the Return, and inside
/// it the Print leads out.
fn collapsed_step(b: &mut Body) -> Made<(GraphId, NodeId)> {
    let print = b.place(Kind::Print)?;
    b.wire((b.entry, Pin::Next), (print, Pin::Enter))?;
    b.returns((print, Pin::Next))?;
    let made = b.fixture.plan_commit(&Refactor::Extract {
        graph: b.graph,
        nodes: Vec::from([print]),
        into: Extraction::Collapse,
    })?;
    let inside = made.graph.filter(|graph| *graph != b.graph);
    let inside = match inside {
        Some(graph) => graph,
        None => {
            b.fixture
                .authoring
                .symbols()
                .macros
                .first()
                .ok_or("no body")?
                .graph
        }
    };
    let session = b
        .fixture
        .authoring
        .session(inside)
        .ok_or("no inner graph")?;
    let mut nodes = session.graph().nodes();
    let print = nodes.find(|node| node.kind() == Kind::Print);
    Ok((inside, print.ok_or("no print inside")?.id()))
}

#[test]
fn a_collapsed_step_that_leads_out_is_clean() -> Outcome {
    let mut b = body()?;
    collapsed_step(&mut b)?;
    assert_eq!(b.codes(), []);
    Ok(())
}

#[test]
fn a_path_that_ends_inside_a_collapsed_graph_does_not_return() -> Outcome {
    let mut b = body()?;
    let (inside, print) = collapsed_step(&mut b)?;
    let session = b
        .fixture
        .authoring
        .session(inside)
        .ok_or("no inner graph")?;
    let revision = session.revision();
    let graph = session.graph();
    let link = graph.edges().find(|link| link.from.node == print);
    let link = link.ok_or("the step leads nowhere")?;
    let cut = Edit::Unlink(link.from, link.to);
    let cut = b.fixture.authoring.edit(inside).apply(revision, cut);
    cut.map_err(GraphError::message)?;
    let found = b.fixture.authoring.diagnostics();
    let open: Vec<_> = found
        .iter()
        .filter(|finding| finding.code == Code::FallThrough)
        .map(|finding| (finding.graph, finding.node, finding.pin))
        .collect();
    assert_eq!(open, [(inside, Some(print), Some(Pin::Next))]);
    Ok(())
}

#[test]
fn a_path_that_ends_inside_a_reusable_macro_is_the_macro_s_business() -> Outcome {
    let mut b = body()?;
    b.returns((b.entry, Pin::Next))?;
    let made = b.fixture.plan_commit(&Refactor::CreateMacro)?;
    let graph = made.graph.ok_or("no macro")?;
    b.fixture.place_in(graph, Kind::Print, 200)?;
    assert!(!b.codes().contains(&Code::FallThrough));
    Ok(())
}

#[test]
fn two_returns_behind_one_join_are_clean() -> Outcome {
    let mut b = body()?;
    let branch = b.place(Kind::Branch)?;
    let condition = b.place(Kind::Literal(visual::graph::DataType::Boolean))?;
    b.wire((condition, Pin::Value), (branch, Pin::Condition))?;
    b.wire((b.entry, Pin::Next), (branch, Pin::Enter))?;
    let end = b.returns((branch, Pin::True))?;
    b.wire((branch, Pin::False), (end, Pin::Enter))?;
    let graph = b
        .fixture
        .authoring
        .session(b.graph)
        .ok_or("no body")?
        .graph();
    let input = Endpoint {
        node: end,
        pin: Pin::Enter,
    };
    assert_eq!(graph.sources(input).count(), 2);
    assert_eq!(b.codes(), []);
    Ok(())
}

#[test]
fn a_reached_step_with_nowhere_to_go_that_is_not_a_return_is_reported() -> Outcome {
    let mut b = body()?;
    let none = b.fixture.declare(&Refactor::CreateEnumeration)?;
    let branch = b.place(Kind::Branch)?;
    b.wire((b.entry, Pin::Next), (branch, Pin::Enter))?;
    b.returns((branch, Pin::True))?;
    let switch = b.place(Kind::Switch(none))?;
    b.wire((branch, Pin::False), (switch, Pin::Enter))?;
    assert_eq!(at(&b, Code::FallThrough), [Some(switch)]);
    Ok(())
}
