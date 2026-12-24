//! Projections of nodes whose pins come from declarations.

use super::*;
use crate::graph::shapes::WireShape;
use visual::authoring::{Authoring, PortDraft, Refactor, StructureError};
use visual::document::{DocumentData, DocumentId, GraphId, NamedGraph};
use visual::graph::{
    Counters, DataType, EdgeRecord, Edit, GraphData, GraphError, Literal, NodeRecord, Pin,
    Position, Properties, Session, SymbolId,
};

type Outcome = Result<(), StructureError>;

const MAIN: GraphId = GraphId::new(0);
const PORTS: usize = 32;

fn session(authoring: &Authoring) -> Result<&Session, GraphError> {
    authoring.session(MAIN).ok_or(GraphError::StaleRevision)
}

fn commit(authoring: &mut Authoring, refactor: &Refactor) -> Outcome {
    let plan = authoring.plan(refactor)?;
    authoring.commit(plan)?;
    Ok(())
}

fn connect(authoring: &mut Authoring, from: Endpoint, to: Endpoint) -> Outcome {
    let revision = session(authoring)?.revision();
    authoring
        .edit(MAIN)
        .apply(revision, Edit::Connect(from, to))?;
    Ok(())
}

/// Every input of `call` is under its own anchor, inside the painted area,
/// and the wire that feeds it ends there.
fn assert_projects(authoring: &Authoring, call: NodeId) -> Outcome {
    let graph = session(authoring)?.graph();
    let node = graph.node(call).ok_or(GraphError::MissingNode)?;
    let (body, paint) = (bounds(node), paint_bounds(node));
    assert!(body.width <= MAX_WIDTH);
    for (index, spec) in node.inputs().iter().enumerate() {
        let point = anchor(node, origin(node), false, index);
        assert!(paint.contains(point));
        let endpoint = Endpoint {
            node: call,
            pin: spec.pin,
        };
        assert!(matches!(
            hit_node(graph, point, 10.0),
            Some(NodeHit::Pin(hit, false)) if hit == endpoint
        ));
        for link in graph.edges().filter(|link| link.to == endpoint) {
            assert_eq!(WireShape::resolve(graph, link)?.0.to, point);
        }
    }
    let whole = extent(graph, &[]).ok_or(GraphError::MissingNode)?;
    assert!(whole.y + whole.height >= body.y + body.height);
    let minimap = Minimap::new(graph, Rectangle::with_size(Size::new(900.0, 600.0)));
    let minimap = minimap.ok_or(GraphError::MissingNode)?;
    let drawn = minimap.project(body);
    assert!(drawn.y + drawn.height <= minimap.rect.y + minimap.rect.height);
    Ok(())
}

#[test]
fn a_tall_call_projects_every_pin_by_identity_before_and_after_reordering() -> Outcome {
    let session_of_main = Session::new(64, 256)?;
    let mut authoring = Authoring::new(DocumentId::new(1), [("Main".into(), session_of_main)])?;
    commit(&mut authoring, &Refactor::CreateFunction)?;
    let function = authoring.symbols().functions.first();
    let function = function.ok_or(StructureError::MissingSymbol)?.id;
    let inputs = (0..PORTS)
        .map(|index| {
            let mut name = String::from("a_parameter_with_a_rather_long_name_");
            name.push_str(&index.to_string());
            PortDraft {
                id: None,
                name,
                default: Literal::default_of(DataType::Integer),
            }
        })
        .collect();
    let signature = Refactor::SetSignature {
        id: function,
        inputs,
        outputs: Vec::new(),
    };
    commit(&mut authoring, &signature)?;
    let source = authoring.place(
        MAIN,
        Kind::Literal(DataType::Integer),
        Position::new(-400, 0),
    )?;
    let source = source.ok_or(GraphError::MissingNode)?;
    let call = authoring.place(MAIN, Kind::Call(function), Position::new(0, 0))?;
    let call = call.ok_or(GraphError::MissingNode)?;
    let ports = authoring.symbols().function(function);
    let ports = ports.ok_or(StructureError::MissingSymbol)?.inputs.clone();
    for port in &ports {
        let from = Endpoint {
            node: source,
            pin: Pin::Value,
        };
        let to = Endpoint {
            node: call,
            pin: Pin::Port(port.id),
        };
        connect(&mut authoring, from, to)?;
    }
    assert_projects(&authoring, call)?;
    let graph = session(&authoring)?.graph();
    let before = graph.node(call).ok_or(GraphError::MissingNode)?;
    let painted = before.appearance_revision();

    let reversed = ports
        .iter()
        .rev()
        .map(|port| PortDraft {
            id: Some(port.id),
            name: String::from(&*port.name),
            default: port.default.clone(),
        })
        .collect();
    let signature = Refactor::SetSignature {
        id: function,
        inputs: reversed,
        outputs: Vec::new(),
    };
    commit(&mut authoring, &signature)?;
    let graph = session(&authoring)?.graph();
    assert_eq!(graph.link_count(), PORTS);
    let node = graph.node(call).ok_or(GraphError::MissingNode)?;
    assert_ne!(node.appearance_revision(), painted, "its cache is stale");
    let last = ports.last().map(|port| Pin::Port(port.id));
    let first_data = node
        .inputs()
        .iter()
        .find(|spec| spec.ty != ValueType::Execution);
    assert_eq!(first_data.map(|spec| spec.pin), last);
    assert_projects(&authoring, call)?;

    let reopened = Authoring::restore(&authoring.snapshot()?);
    let reopened = reopened.map_err(|_| StructureError::MissingSymbol)?;
    assert_projects(&reopened, call)
}

#[test]
fn a_connection_to_a_missing_declaration_still_has_a_projection() -> Outcome {
    let node = |id, kind| NodeRecord {
        id,
        kind,
        title: None,
        position: Position::new(0, i32::try_from(id).map_or(0, |row| row * 300)),
        properties: Properties::default(),
        trigger: None,
        literal: None,
        given: visual::graph::Given::default(),
    };
    let data = GraphData {
        counters: Counters {
            nodes: 2,
            edges: 1,
            frames: 0,
        },
        nodes: Vec::from([
            node(0, Kind::Get(SymbolId::new(0))),
            node(1, Kind::SetHealth),
        ]),
        edges: Vec::from([EdgeRecord {
            id: 1,
            from: (0, Pin::Value),
            to: (1, Pin::Value),
        }]),
        frames: Vec::new(),
    };
    let named = NamedGraph {
        id: MAIN,
        name: "Main".into(),
        data,
    };
    let mut document = DocumentData::new(DocumentId::new(3), Vec::from([named]));
    document.next_symbol = 1;
    let authoring = Authoring::restore(&document).map_err(|_| StructureError::MissingSymbol)?;
    let graph = session(&authoring)?.graph();
    let links: Vec<_> = graph.edges().collect();
    assert_eq!(links.len(), 1);
    for link in links {
        let shape = WireShape::resolve(graph, link)?.0;
        assert_eq!(shape.color, crate::graph::shapes::tint(ValueType::Unknown));
    }
    Ok(())
}
