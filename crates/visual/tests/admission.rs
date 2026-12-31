//! What a document admits: the connection budget, literal values and
//! references to declarations that are missing. Editing, reading and writing
//! must give the same answer.

use visual::authoring::{Authoring, Code, PortDraft, Refactor, StructureError};
use visual::document::{DocumentData, DocumentId, GraphId, NamedGraph, decode, encode};
use visual::graph::{
    Counters, DataType, EdgeRecord, Edit, Endpoint, Float, Fragment, GraphData, GraphError,
    ImportError, Kind, Literal, LiteralError, MAX_EDGES, NodeId, NodeRecord, Pin, Position,
    Properties, SymbolId, ValueType,
};
use visual::semantic::{
    Access, Class, Function, MAX_PARAMETERS, MAX_PORTS, Port, Scope, SymbolError, Symbols,
    Variable, Visibility,
};

type Outcome = Result<(), Box<dyn std::error::Error>>;

#[derive(Debug)]
struct Failure(&'static str);

impl std::fmt::Display for Failure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.0)
    }
}

impl std::error::Error for Failure {}

const ORIGIN: Position = Position::new(0, 0);
const MAIN: GraphId = GraphId::new(0);
const BODY: GraphId = GraphId::new(1);
const FUNCTION: SymbolId = SymbolId::new(0);
const INTEGER: Kind = Kind::Literal(DataType::Integer);

fn open(data: &DocumentData) -> Result<Authoring, Failure> {
    Authoring::restore(data).map_err(|error| Failure(error.message()))
}

fn written(data: &DocumentData) -> Result<String, Failure> {
    encode(data).map_err(|error| Failure(error.problem.message()))
}

fn read(text: &str) -> Result<DocumentData, Failure> {
    decode(text).map_err(|error| Failure(error.problem.message()))
}

fn snapshot(authoring: &Authoring) -> Result<DocumentData, Failure> {
    let data = authoring.snapshot();
    data.map_err(|error| Failure(error.message()))
}

fn edit(authoring: &mut Authoring, change: Edit) -> Result<(), GraphError> {
    let session = authoring.session(MAIN).ok_or(GraphError::StaleRevision)?;
    let revision = session.revision();
    authoring.edit(MAIN).apply(revision, change)?;
    Ok(())
}

fn connect(
    authoring: &mut Authoring,
    from: (usize, Pin),
    to: (usize, Pin),
) -> Result<(), GraphError> {
    let session = authoring.session(MAIN).ok_or(GraphError::StaleRevision)?;
    let find = |number: usize| {
        let mut nodes = session.graph().nodes();
        let found = nodes.find(|node| node.id().number() == number);
        found.map(|node| node.id()).ok_or(GraphError::MissingNode)
    };
    let endpoint = |(number, pin): (usize, Pin)| {
        Ok::<_, GraphError>(Endpoint {
            node: find(number)?,
            pin,
        })
    };
    let link = Edit::Connect(endpoint(from)?, endpoint(to)?);
    edit(authoring, link)
}

fn links(authoring: &Authoring) -> usize {
    match authoring.session(MAIN) {
        Some(session) => session.graph().link_count(),
        None => 0,
    }
}

fn node(id: usize, kind: Kind) -> NodeRecord {
    NodeRecord {
        id,
        kind,
        title: None,
        position: ORIGIN,
        properties: Properties::default(),
        trigger: None,
        given: visual::graph::Given::default(),
        literal: match kind {
            Kind::Literal(ty) => Some(Literal::default_of(ty)),
            _ => None,
        },
    }
}

fn graph(id: GraphId, name: &str, nodes: Vec<NodeRecord>, edges: Vec<EdgeRecord>) -> NamedGraph {
    NamedGraph {
        id,
        name: name.into(),
        data: GraphData {
            counters: Counters {
                nodes: nodes.len(),
                edges: edges.iter().fold(0, |highest, edge| highest.max(edge.id)),
                frames: 0,
            },
            nodes,
            edges,
            frames: Vec::new(),
        },
    }
}

fn parameter(index: usize) -> Pin {
    Pin::Port(SymbolId::new(u32::try_from(index + 1).into_iter().sum()))
}

/// A document whose main graph holds `count` connections, all of them from two
/// integer literals into calls of a function with the widest signature. It is
/// built as data, so reaching the production budget takes no editing.
fn with_connections(count: usize) -> DocumentData {
    with_width(MAX_PORTS, count)
}

/// As [`with_connections`], with a function of `width` parameters.
fn with_width(width: usize, count: usize) -> DocumentData {
    let inputs = (0..width)
        .map(|index| {
            let mut name = String::from("p");
            name.push_str(&index.to_string());
            Port {
                id: SymbolId::new(u32::try_from(index + 1).into_iter().sum()),
                name: name.into(),
                default: Literal::default_of(DataType::Integer),
            }
        })
        .collect();
    let calls = count.div_ceil(width) + 1;
    let mut nodes = Vec::from([node(0, INTEGER), node(1, INTEGER)]);
    nodes.extend((0..calls).map(|index| node(index + 2, Kind::Call(FUNCTION))));
    let edges = (0..count)
        .map(|index| EdgeRecord {
            id: u64::try_from(index + 1).into_iter().sum(),
            from: (0, Pin::Value),
            to: (index / width + 2, parameter(index % width)),
        })
        .collect();
    let mut data = DocumentData::new(
        DocumentId::new(7),
        Vec::from([
            graph(MAIN, "Event Graph", nodes, edges),
            graph(BODY, "Wide", Vec::new(), Vec::new()),
        ]),
    );
    data.next_symbol = u32::try_from(width + 1).into_iter().sum();
    data.symbols = Symbols {
        functions: Vec::from([Function {
            inputs,
            ..Function::new(FUNCTION, BODY)
        }]),
        ..Symbols::default()
    };
    data
}

#[test]
fn a_function_of_the_document_takes_the_inputs_of_a_whole_calculation() -> Outcome {
    let wide = with_width(MAX_PARAMETERS, MAX_PARAMETERS);
    open(&wide)?;
    let read = read(&written(&wide)?)?;
    assert_eq!(links(&open(&read)?), MAX_PARAMETERS);
    assert!(open(&with_width(MAX_PARAMETERS + 1, 1)).is_err());
    // What a class declares is shown to the engine, and keeps the narrower side.
    let mut owned = with_width(MAX_PORTS + 1, 1);
    for function in &mut owned.symbols.functions {
        function.owner = Some(SymbolId::new(40));
    }
    owned.next_symbol = 41;
    let holder = Class::new(SymbolId::new(40), "Holder".into());
    owned.symbols.classes.push(holder);
    assert_eq!(
        Authoring::restore(&owned)
            .err()
            .map(|error| error.message()),
        Some(SymbolError::TooManyPorts.message())
    );
    Ok(())
}

#[test]
fn the_connection_budget_stops_at_exactly_its_limit() -> Outcome {
    let mut authoring = open(&with_connections(MAX_EDGES - 1))?;
    let free = MAX_EDGES / MAX_PORTS + 2;
    assert_eq!(links(&authoring), MAX_EDGES - 1);
    connect(&mut authoring, (0, Pin::Value), (free, parameter(0)))
        .map_err(|error| Failure(error.message()))?;
    assert_eq!(links(&authoring), MAX_EDGES);

    let full = snapshot(&authoring)?;
    let version = authoring.version();
    assert_eq!(
        connect(&mut authoring, (0, Pin::Value), (free, parameter(1))),
        Err(GraphError::TooManyConnections)
    );
    assert_eq!(snapshot(&authoring)?, full);
    assert_eq!(authoring.version(), version);
    assert_eq!(read(&written(&full)?)?, full);

    // Replacing what an input holds adds nothing, and removing makes room.
    connect(&mut authoring, (1, Pin::Value), (free, parameter(0)))
        .map_err(|error| Failure(error.message()))?;
    assert_eq!(links(&authoring), MAX_EDGES);
    authoring.undo().map_err(|error| Failure(error.message()))?;
    authoring.undo().map_err(|error| Failure(error.message()))?;
    assert_eq!(links(&authoring), MAX_EDGES - 1);
    authoring.redo().map_err(|error| Failure(error.message()))?;
    assert_eq!(links(&authoring), MAX_EDGES);
    Ok(())
}

#[test]
fn a_paste_that_would_cross_the_budget_is_refused_whole() -> Outcome {
    let mut authoring = open(&with_connections(MAX_EDGES))?;
    let session = authoring.session(MAIN).ok_or(Failure("no graph"))?;
    let ids: Vec<NodeId> = session.graph().nodes().map(|node| node.id()).collect();
    let pair = ids.get(..3).ok_or(Failure("no nodes"))?;
    let fragment =
        Fragment::capture(session.graph(), pair).map_err(|error| Failure(error.message()))?;
    let before = snapshot(&authoring)?;
    let version = authoring.version();
    let origin = authoring.id();
    assert_eq!(
        authoring.paste(MAIN, origin, &fragment, ORIGIN).err(),
        Some(GraphError::TooManyConnections)
    );
    assert_eq!(snapshot(&authoring)?, before);
    assert_eq!(authoring.version(), version);
    assert!(!authoring.can_undo());
    Ok(())
}

#[test]
fn a_promotion_that_needs_one_more_connection_is_refused_whole() -> Outcome {
    let mut authoring = open(&with_connections(MAX_EDGES))?;
    let free = MAX_EDGES / MAX_PORTS + 2;
    let session = authoring.session(MAIN).ok_or(Failure("no graph"))?;
    let target = session
        .graph()
        .nodes()
        .map(|node| node.id())
        .rfind(|id| id.number() == free);
    let endpoint = Endpoint {
        node: target.ok_or(Failure("no free call"))?,
        pin: parameter(0),
    };
    let before = snapshot(&authoring)?;
    let version = authoring.version();
    let plan = authoring
        .plan(&Refactor::Promote {
            graph: MAIN,
            endpoint,
            output: false,
        })
        .map_err(|error| Failure(error.message()))?;
    assert_eq!(
        authoring.commit(plan).err(),
        Some(StructureError::Graph(GraphError::TooManyConnections))
    );
    assert_eq!(snapshot(&authoring)?, before);
    assert_eq!(authoring.version(), version);
    assert!(!authoring.can_undo());
    Ok(())
}

#[test]
fn stored_content_beyond_the_budget_is_neither_opened_nor_written() {
    let data = with_connections(MAX_EDGES + 1);
    assert_eq!(Authoring::restore(&data).err(), Some(ImportError::Capacity));
    assert!(encode(&data).is_err());
}

fn text_of(characters: usize) -> Literal {
    let pattern = ['ñ', '"', '\\', '\n', '\t', '\u{1}', '🦀', 'a'];
    let text: String = pattern.into_iter().cycle().take(characters).collect();
    Literal::Text(text.into_boxed_str())
}

fn with_default(default: Literal) -> DocumentData {
    let mut data = DocumentData::new(
        DocumentId::new(9),
        Vec::from([graph(MAIN, "Event Graph", Vec::new(), Vec::new())]),
    );
    data.next_symbol = 1;
    data.symbols.variables.push(Variable {
        id: SymbolId::new(0),
        name: "value".into(),
        default,
        access: Access::ReadWrite,
        scope: Scope::Member,
        visibility: Visibility::Public,
        export: None,
        deprecated: None,
    });
    data
}

#[test]
fn text_is_limited_in_characters_at_every_boundary() -> Outcome {
    let longest = text_of(4_096);
    let beyond = text_of(4_097);

    let kept = with_default(longest.clone());
    assert_eq!(read(&written(&kept)?)?, kept);
    let refused = with_default(beyond.clone());
    assert_eq!(
        Authoring::restore(&refused).err(),
        Some(ImportError::Declarations(SymbolError::InvalidDefault(
            LiteralError::TextTooLong
        )))
    );
    assert!(encode(&refused).is_err());

    let literal = |value: &Literal| {
        let mut record = node(0, Kind::Literal(DataType::Text));
        record.literal = Some(value.clone());
        let main = graph(MAIN, "Event Graph", Vec::from([record]), Vec::new());
        DocumentData::new(DocumentId::new(9), Vec::from([main]))
    };
    let kept = literal(&longest);
    assert_eq!(read(&written(&kept)?)?, kept);
    assert_eq!(
        Authoring::restore(&literal(&beyond)).err(),
        Some(ImportError::Graph(GraphError::InvalidLiteral))
    );
    assert!(encode(&literal(&beyond)).is_err());
    Ok(())
}

#[test]
fn a_port_default_is_admitted_like_any_other_value() -> Outcome {
    let authoring = open(&with_connections(0))?;
    let port = |default| PortDraft {
        id: None,
        name: String::from("label"),
        default,
    };
    for outputs in [false, true] {
        let drafted = Vec::from([port(text_of(4_097))]);
        let (inputs, outputs) = if outputs {
            (Vec::new(), drafted)
        } else {
            (drafted, Vec::new())
        };
        let refactor = Refactor::SetSignature {
            id: FUNCTION,
            inputs,
            outputs,
        };
        let before = snapshot(&authoring)?;
        assert!(authoring.plan(&refactor).is_err());
        assert_eq!(snapshot(&authoring)?, before);
        assert!(!authoring.can_undo());
    }
    Ok(())
}

#[test]
fn numeric_extremes_and_negative_zero_round_trip_exactly() -> Outcome {
    let negative_zero = Float::new(-0.0).ok_or(Failure("finite"))?;
    let largest = Float::new(f64::MAX).ok_or(Failure("finite"))?;
    let smallest = Float::new(f64::from_bits(1)).ok_or(Failure("finite"))?;
    for value in [
        Literal::Integer(i64::MIN),
        Literal::Integer(i64::MAX),
        Literal::Float(negative_zero),
        Literal::Float(largest),
        Literal::Float(smallest),
    ] {
        let data = with_default(value);
        assert_eq!(read(&written(&data)?)?, data);
    }
    assert!(Float::new(f64::NAN).is_none());
    assert!(Float::new(f64::INFINITY).is_none());
    Ok(())
}

#[test]
fn a_value_of_another_type_is_refused_without_a_trace() -> Outcome {
    let main = graph(
        MAIN,
        "Event Graph",
        Vec::from([node(0, INTEGER)]),
        Vec::new(),
    );
    let mut authoring = open(&DocumentData::new(DocumentId::new(9), Vec::from([main])))?;
    let session = authoring.session(MAIN).ok_or(Failure("no graph"))?;
    let id = session.graph().nodes().next().map(|node| node.id());
    let version = authoring.version();
    let stamp = authoring.stamp();
    let change = Edit::Literal(id.ok_or(Failure("no node"))?, Literal::Boolean(true));
    assert_eq!(
        edit(&mut authoring, change),
        Err(GraphError::InvalidLiteral)
    );
    assert_eq!(authoring.version(), version);
    assert_eq!(authoring.stamp(), stamp);
    assert!(!authoring.can_undo());
    Ok(())
}

/// Two missing declarations wired to each other and into known nodes of two
/// different types.
fn with_lost_declarations() -> DocumentData {
    let lost = SymbolId::new(0);
    let other = SymbolId::new(1);
    let nodes = Vec::from([
        node(0, Kind::Get(lost)),
        node(1, Kind::SetHealth),
        node(2, Kind::Set(other)),
        node(3, Kind::Get(other)),
        node(4, Kind::Branch),
        node(5, Kind::SetHealth),
        node(6, Kind::Branch),
    ]);
    let edge = |id, from, to| EdgeRecord { id, from, to };
    let edges = Vec::from([
        edge(1, (0, Pin::Value), (1, Pin::Value)),
        edge(2, (0, Pin::Value), (2, Pin::Value)),
        edge(3, (3, Pin::Value), (4, Pin::Condition)),
        // The same missing output already feeds a float and a boolean.
        edge(4, (0, Pin::Value), (6, Pin::Condition)),
    ]);
    let mut data = DocumentData::new(
        DocumentId::new(11),
        Vec::from([graph(MAIN, "Event Graph", nodes, edges)]),
    );
    data.next_symbol = 2;
    data
}

#[test]
fn a_missing_declaration_keeps_its_connections_and_invents_no_type() -> Outcome {
    let data = with_lost_declarations();
    let authoring = open(&data)?;
    assert_eq!(snapshot(&authoring)?, data);
    assert_eq!(read(&written(&data)?)?, data);
    let session = authoring.session(MAIN).ok_or(Failure("no graph"))?;
    for node in session.graph().nodes() {
        if node.kind().symbol().is_none() {
            continue;
        }
        let ports = node.inputs().iter().chain(node.outputs());
        for port in ports {
            assert_eq!(port.ty, ValueType::Unknown);
            assert_eq!(port.ty.data(), None);
        }
    }
    let found = authoring.diagnostics();
    let missing = found
        .iter()
        .filter(|finding| finding.code == Code::MissingDeclaration);
    assert_eq!(missing.count(), 3);
    Ok(())
}

#[test]
fn a_missing_declaration_takes_no_new_connection_of_any_type() -> Outcome {
    let data = with_lost_declarations();
    let mut authoring = open(&data)?;
    let version = authoring.version();
    // Into a float input, into a free input, and between two lost nodes.
    for (from, to) in [
        ((0, Pin::Value), (5, Pin::Value)),
        ((3, Pin::Value), (5, Pin::Value)),
        ((3, Pin::Value), (2, Pin::Value)),
    ] {
        assert_eq!(
            connect(&mut authoring, from, to),
            Err(GraphError::Unresolved)
        );
    }
    assert_eq!(authoring.version(), version);
    assert_eq!(snapshot(&authoring)?, data);
    Ok(())
}

#[test]
fn an_unrelated_refactor_leaves_unresolved_connections_alone() -> Outcome {
    let data = with_lost_declarations();
    let mut authoring = open(&data)?;
    let scope = Scope::Member;
    let ty = DataType::Text;
    let plan = authoring
        .plan(&Refactor::CreateVariable { scope, ty })
        .map_err(|error| Failure(error.message()))?;
    assert!(!plan.impact().is_destructive());
    authoring
        .commit(plan)
        .map_err(|error| Failure(error.message()))?;
    let after = snapshot(&authoring)?;
    assert_eq!(after.graphs, data.graphs);
    assert_eq!(links(&authoring), 4);
    Ok(())
}

#[test]
fn a_missing_declaration_does_not_excuse_structural_corruption() {
    let mut occupied = with_lost_declarations();
    let mut mixed = with_lost_declarations();
    let mut ahead = with_lost_declarations();
    for graph in &mut occupied.graphs {
        graph.data.edges.push(EdgeRecord {
            id: 5,
            from: (3, Pin::Value),
            to: (1, Pin::Value),
        });
        graph.data.counters.edges = 5;
    }
    for graph in &mut mixed.graphs {
        graph.data.edges.push(EdgeRecord {
            id: 5,
            from: (3, Pin::Value),
            to: (5, Pin::Enter),
        });
        graph.data.counters.edges = 5;
    }
    ahead.next_symbol = 1;
    let refused = |data| Authoring::restore(data).err().map(ImportError::reason);
    assert_eq!(refused(&occupied), Some(ImportError::OccupiedInput));
    assert_eq!(
        refused(&mixed),
        Some(ImportError::Graph(GraphError::IncompatibleType))
    );
    assert!(encode(&ahead).is_err());
}
