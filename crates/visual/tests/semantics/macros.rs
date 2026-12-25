//! Collapsing, extracting and expanding: what crosses the boundary of a
//! selection, what comes back, and what is refused.

use crate::support::{Fixture, Made, Outcome};
use visual::authoring::{Extraction, Refactor, SelectionError, StructureError, TunnelDraft};
use visual::document::GraphId;
use visual::graph::{DataType, GraphError, Kind, Literal, NodeId, Pin, SymbolId};
use visual::semantic::{Carries, Scope};

/// `Get count` added to a literal and written back by `Set count`, between two
/// more writes, so data and execution both cross any cut around the middle.
struct Chain {
    fixture: Fixture,
    before: NodeId,
    add: NodeId,
    set: NodeId,
    after: NodeId,
}

fn chain() -> Made<Chain> {
    let mut fixture = Fixture::new()?;
    let count = fixture.declare(&Refactor::CreateVariable {
        scope: Scope::Member,
        ty: DataType::Integer,
    })?;
    let before = fixture.place(Kind::Set(count))?;
    let read = fixture.place(Kind::Get(count))?;
    let add = fixture.place(Kind::AddInteger)?;
    let set = fixture.place(Kind::Set(count))?;
    let after = fixture.place(Kind::Set(count))?;
    fixture.connect((read, Pin::Value), (add, Pin::Left))?;
    fixture.connect((add, Pin::Result), (set, Pin::Value))?;
    fixture.connect((before, Pin::Next), (set, Pin::Enter))?;
    fixture.connect((set, Pin::Next), (after, Pin::Enter))?;
    Ok(Chain {
        fixture,
        before,
        add,
        set,
        after,
    })
}

fn extract(chain: &mut Chain, nodes: &[NodeId], into: Extraction) -> Made<(SymbolId, GraphId)> {
    let graph = chain.fixture.main;
    let outcome = chain.fixture.plan_commit(&Refactor::Extract {
        graph,
        nodes: nodes.to_vec(),
        into,
    })?;
    let made = outcome.symbol.zip(outcome.graph);
    made.ok_or_else(|| "nothing was extracted".into())
}

fn refusal(chain: &Chain, nodes: &[NodeId], into: Extraction) -> Option<StructureError> {
    let graph = chain.fixture.main;
    let nodes = nodes.to_vec();
    let refactor = Refactor::Extract { graph, nodes, into };
    chain.fixture.authoring.plan(&refactor).err()
}

fn usage(chain: &Chain, kind: Kind) -> Made<NodeId> {
    let session = chain.fixture.authoring.session(chain.fixture.main);
    let mut nodes = session.ok_or("missing graph")?.graph().nodes();
    let found = nodes.find(|node| node.kind() == kind);
    found
        .map(|node| node.id())
        .ok_or_else(|| "missing usage".into())
}

#[test]
fn collapsing_keeps_every_connection_across_the_boundary() -> Outcome {
    let mut chain = chain()?;
    let selection = [chain.add, chain.set];
    let (id, body) = extract(&mut chain, &selection, Extraction::Collapse)?;
    let item = chain.fixture.authoring.symbols().expansion(id);
    let item = item.ok_or("missing declaration")?;
    assert_eq!(item.parent, Some(chain.fixture.main));
    assert_eq!(item.inputs.len(), 2);
    assert_eq!(item.outputs.len(), 1);
    assert_eq!(chain.fixture.nodes(), 4);
    assert_eq!(chain.fixture.links(), 3);
    assert_eq!(chain.fixture.nodes_in(body), 4);
    assert_eq!(chain.fixture.links_in(body), 4);
    Ok(())
}

#[test]
fn undoing_a_collapse_restores_the_same_nodes() -> Outcome {
    let mut chain = chain()?;
    let original = chain.fixture.snapshot()?;
    let selection = [chain.add, chain.set];
    extract(&mut chain, &selection, Extraction::Collapse)?;
    let collapsed = chain.fixture.snapshot()?;
    chain.fixture.undo()?;
    let undone = chain.fixture.snapshot()?;
    let nodes = |data: &visual::document::DocumentData| {
        let graph = data.graphs.first();
        graph.map(|named| named.data.nodes.clone())
    };
    assert_eq!(nodes(&undone), nodes(&original));
    assert_eq!(undone.graphs.len(), 1);
    assert_eq!(undone.symbols, original.symbols);
    chain.fixture.redo()?;
    assert_eq!(chain.fixture.snapshot()?.graphs, collapsed.graphs);
    Ok(())
}

#[test]
fn expanding_a_collapsed_graph_puts_its_nodes_back() -> Outcome {
    let mut chain = chain()?;
    let selection = [chain.add, chain.set];
    let (id, _) = extract(&mut chain, &selection, Extraction::Collapse)?;
    let node = usage(&chain, Kind::Expand(id))?;
    let graph = chain.fixture.main;
    chain
        .fixture
        .plan_commit(&Refactor::ExpandNode { graph, node })?;
    assert_eq!(chain.fixture.nodes(), 5);
    assert_eq!(chain.fixture.links(), 4);
    let symbols = chain.fixture.authoring.symbols();
    assert!(symbols.macros.is_empty());
    assert_eq!(chain.fixture.snapshot()?.graphs.len(), 1);
    Ok(())
}

#[test]
fn a_reusable_macro_survives_the_expansion_of_one_use() -> Outcome {
    let mut chain = chain()?;
    let selection = [chain.add, chain.set];
    let (id, body) = extract(&mut chain, &selection, Extraction::Macro)?;
    let node = usage(&chain, Kind::Expand(id))?;
    let graph = chain.fixture.main;
    chain
        .fixture
        .plan_commit(&Refactor::ExpandNode { graph, node })?;
    assert_eq!(chain.fixture.nodes(), 5);
    assert!(chain.fixture.authoring.symbols().expansion(id).is_some());
    assert_eq!(chain.fixture.nodes_in(body), 4);
    Ok(())
}

#[test]
fn a_macro_may_leave_by_more_than_one_path() -> Outcome {
    let mut chain = chain()?;
    let branch = chain.fixture.place(Kind::Branch)?;
    let left = chain.fixture.place(Kind::Merge)?;
    let right = chain.fixture.place(Kind::Merge)?;
    let fixture = &mut chain.fixture;
    fixture.connect((chain.after, Pin::Next), (branch, Pin::Enter))?;
    fixture.connect((branch, Pin::True), (left, Pin::Left))?;
    fixture.connect((branch, Pin::False), (right, Pin::Left))?;
    let selection = [branch];
    assert_eq!(
        refusal(&chain, &selection, Extraction::Function),
        Some(StructureError::Selection(SelectionError::Exits))
    );
    let (id, _) = extract(&mut chain, &selection, Extraction::Macro)?;
    let item = chain.fixture.authoring.symbols().expansion(id);
    let exits = item.map(|item| {
        let tunnels = item.outputs.iter();
        tunnels.filter(|t| t.carries == Carries::Execution).count()
    });
    assert_eq!(exits, Some(2));
    Ok(())
}

#[test]
fn extracting_a_function_declares_its_signature_and_returns() -> Outcome {
    let mut chain = chain()?;
    let selection = [chain.add, chain.set];
    let (id, body) = extract(&mut chain, &selection, Extraction::Function)?;
    let function = chain.fixture.authoring.symbols().function(id);
    let function = function.ok_or("missing function")?;
    assert_eq!(function.inputs.len(), 1);
    assert!(function.outputs.is_empty());
    let session = chain
        .fixture
        .authoring
        .session(body)
        .ok_or("missing body")?;
    let graph = session.graph();
    let returned = graph.edges().any(|link| {
        let target = graph.node(link.to.node);
        target.is_some_and(|node| node.kind() == Kind::Return(id))
    });
    assert!(returned);
    assert_eq!(chain.fixture.links(), 3);
    Ok(())
}

#[test]
fn a_function_needs_exactly_one_way_in() -> Outcome {
    let chain = chain()?;
    assert_eq!(
        refusal(&chain, &[chain.add], Extraction::Function),
        Some(StructureError::Selection(SelectionError::Pure))
    );
    assert_eq!(
        refusal(&chain, &[chain.before, chain.after], Extraction::Function),
        Some(StructureError::Selection(SelectionError::Detour))
    );
    Ok(())
}

#[test]
fn an_empty_selection_is_refused() -> Outcome {
    let chain = chain()?;
    assert_eq!(
        refusal(&chain, &[], Extraction::Collapse),
        Some(StructureError::Selection(SelectionError::Empty))
    );
    Ok(())
}

#[test]
fn a_local_variable_does_not_leave_its_function_inside_collapsed_graphs() -> Outcome {
    let mut fixture = Fixture::new()?;
    let outcome = fixture.plan_commit(&Refactor::CreateFunction)?;
    let (function, body) = outcome.symbol.zip(outcome.graph).ok_or("no function")?;
    let ty = DataType::Integer;
    let local = fixture.declare(&Refactor::CreateVariable {
        scope: Scope::Local(function),
        ty,
    })?;
    let count = fixture.declare(&Refactor::CreateVariable {
        scope: Scope::Member,
        ty,
    })?;
    let before = fixture.place_in(body, Kind::Set(count), 0)?;
    let mut held = fixture.place_in(body, Kind::Set(local), 300)?;
    let after = fixture.place_in(body, Kind::Set(count), 600)?;
    fixture.connect_in(body, (before, Pin::Next), (held, Pin::Enter))?;
    fixture.connect_in(body, (held, Pin::Next), (after, Pin::Enter))?;
    // One collapsed graph around the local, then another around that one.
    for _ in 0..2 {
        let collapsed = fixture.plan_commit(&Refactor::Extract {
            graph: body,
            nodes: Vec::from([held]),
            into: Extraction::Collapse,
        })?;
        let usage = Kind::Expand(collapsed.symbol.ok_or("nothing was declared")?);
        let session = fixture.authoring.session(body).ok_or("missing body")?;
        let mut nodes = session.graph().nodes();
        held = nodes
            .find(|node| node.kind() == usage)
            .ok_or("no usage")?
            .id();
        for into in [Extraction::Macro, Extraction::Function] {
            let moved = fixture.authoring.plan(&Refactor::Extract {
                graph: body,
                nodes: Vec::from([held]),
                into,
            });
            assert_eq!(
                moved.err(),
                Some(StructureError::Graph(GraphError::OutOfScope))
            );
        }
    }
    Ok(())
}

#[test]
fn a_local_variable_does_not_leave_its_function() -> Outcome {
    let mut fixture = Fixture::new()?;
    let outcome = fixture.plan_commit(&Refactor::CreateFunction)?;
    let (function, body) = outcome.symbol.zip(outcome.graph).ok_or("no function")?;
    let local = fixture.declare(&Refactor::CreateVariable {
        scope: Scope::Local(function),
        ty: DataType::Integer,
    })?;
    let set = fixture.place_in(body, Kind::Set(local), 300)?;
    let as_macro = fixture.authoring.plan(&Refactor::Extract {
        graph: body,
        nodes: Vec::from([set]),
        into: Extraction::Macro,
    });
    assert!(as_macro.is_err());
    let collapsed = fixture.authoring.plan(&Refactor::Extract {
        graph: body,
        nodes: Vec::from([set]),
        into: Extraction::Collapse,
    });
    assert!(collapsed.is_ok());
    Ok(())
}

#[test]
fn a_signature_change_of_a_macro_is_previewed_on_its_uses() -> Outcome {
    let mut chain = chain()?;
    let selection = [chain.add, chain.set];
    let (id, _) = extract(&mut chain, &selection, Extraction::Macro)?;
    let item = chain.fixture.authoring.symbols().expansion(id);
    let item = item.ok_or("missing macro")?;
    let draft = |tunnel: &visual::semantic::Tunnel| TunnelDraft {
        id: Some(tunnel.id),
        name: tunnel.name.to_string(),
        carries: tunnel.carries.clone(),
    };
    let mut inputs: Vec<TunnelDraft> = item.inputs.iter().map(draft).collect();
    let outputs: Vec<TunnelDraft> = item.outputs.iter().map(draft).collect();
    for tunnel in &mut inputs {
        if tunnel.carries != Carries::Execution {
            tunnel.carries = Carries::Data(Literal::Text("".into()));
        }
    }
    let plan = chain.fixture.plan(&Refactor::SetTunnels {
        id,
        inputs,
        outputs,
    })?;
    // One connection outside the use and one inside the body change type.
    assert_eq!(plan.impact().links, 2);
    let before = chain.fixture.links();
    drop(plan);
    assert_eq!(chain.fixture.links(), before);
    Ok(())
}

#[test]
fn macros_survive_writing_and_reading() -> Outcome {
    let mut chain = chain()?;
    let selection = [chain.add, chain.set];
    extract(&mut chain, &selection, Extraction::Collapse)?;
    assert_eq!(chain.fixture.reopened()?, chain.fixture.snapshot()?);
    Ok(())
}

#[test]
fn an_extracted_parameter_is_not_named_after_the_member_it_feeds() -> Outcome {
    let mut fixture = Fixture::new()?;
    let count = fixture.declare(&Refactor::CreateVariable {
        scope: Scope::Member,
        ty: DataType::Integer,
    })?;
    let value = fixture.place(Kind::Literal(DataType::Integer))?;
    let before = fixture.place(Kind::Set(count))?;
    let set = fixture.place(Kind::Set(count))?;
    fixture.connect((before, Pin::Next), (set, Pin::Enter))?;
    fixture.connect((value, Pin::Value), (set, Pin::Value))?;
    let made = fixture.plan_commit(&Refactor::Extract {
        graph: fixture.main,
        nodes: Vec::from([set]),
        into: Extraction::Function,
    })?;
    let id = made.symbol.ok_or("nothing was extracted")?;
    let symbols = fixture.authoring.symbols();
    let member = symbols.variable(count).ok_or("missing member")?;
    let function = symbols.function(id).ok_or("missing function")?;
    let parameter = function.inputs.first().ok_or("no parameter")?;
    assert!(!parameter.name.eq_ignore_ascii_case(&member.name));
    Ok(())
}
