//! Declarations and typed literals in the document format.

use visual::authoring::{
    Authoring, CaseDraft, Code, PortDraft, Refactor, StructureError, TunnelDraft,
};
use visual::document::{DocumentId, FormatError, GraphId, Problem, decode, encode, explain};
use visual::graph::{
    DataType, Edit, Endpoint, Float, GraphError, ImportError, Kind, Literal, NodeId, Pin, Position,
    Relation, SymbolId,
};
use visual::semantic::{Access, Carries, Held, Scope, SymbolError, Track, TrackSort};

/// Why a step of a test could not run, in the words the product uses.
#[derive(Debug, Eq, PartialEq)]
struct Failure(&'static str);

impl Failure {
    const MISSING: Self = Self("An expected item was absent");
}

impl From<StructureError> for Failure {
    fn from(error: StructureError) -> Self {
        Self(error.message())
    }
}

impl From<FormatError> for Failure {
    fn from(error: FormatError) -> Self {
        Self(error.problem.message())
    }
}

impl From<GraphError> for Failure {
    fn from(error: GraphError) -> Self {
        Self(error.message())
    }
}

impl From<ImportError> for Failure {
    fn from(error: ImportError) -> Self {
        Self(error.message())
    }
}

type Outcome = Result<(), Failure>;

const MAIN: GraphId = GraphId::new(0);
const ORIGIN: Position = Position::new(0, 0);

fn run(authoring: &mut Authoring, refactor: Refactor) -> Result<SymbolId, Failure> {
    let plan = authoring.plan(&refactor)?;
    authoring.commit(plan)?.symbol.ok_or(Failure::MISSING)
}

fn place(authoring: &mut Authoring, graph: GraphId, kind: Kind) -> Result<NodeId, Failure> {
    let placed = authoring.place(graph, kind, ORIGIN)?;
    placed.ok_or(Failure::MISSING)
}

fn text(authoring: &Authoring) -> Result<String, Failure> {
    Ok(encode(&authoring.snapshot()?)?)
}

/// Every construct schema 3 adds, in one document.
fn authored() -> Result<Authoring, Failure> {
    let mut authoring = Authoring::new(DocumentId::new(0xab), [])?;
    authoring.create_graph("Event Graph")?;
    let score = run(
        &mut authoring,
        Refactor::CreateVariable {
            scope: Scope::Member,
            ty: DataType::Integer,
        },
    )?;
    run(
        &mut authoring,
        Refactor::SetAccess {
            id: score,
            access: Access::ReadOnly,
        },
    )?;
    let plan = authoring.plan(&Refactor::CreateFunction)?;
    let created = authoring.commit(plan)?;
    let (Some(function), Some(body)) = (created.symbol, created.graph) else {
        return Err(Failure::MISSING);
    };
    run(
        &mut authoring,
        Refactor::SetSignature {
            id: function,
            inputs: Vec::from([PortDraft {
                id: None,
                name: String::from("delta"),
                default: Literal::Integer(-7),
            }]),
            outputs: Vec::from([PortDraft {
                id: None,
                name: String::from("label"),
                default: Literal::Text("two words \"quoted\"".into()),
            }]),
        },
    )?;
    let local = run(
        &mut authoring,
        Refactor::CreateVariable {
            scope: Scope::Local(function),
            ty: DataType::Boolean,
        },
    )?;
    place(&mut authoring, body, Kind::Get(local))?;
    place(&mut authoring, body, Kind::Return(function))?;
    let literal = place(&mut authoring, MAIN, Kind::Literal(DataType::Integer))?;
    let edit = Edit::Literal(literal, Literal::Integer(9_000_000_000));
    let revision = authoring
        .session(MAIN)
        .map_or(visual::graph::Revision::default(), |session| {
            session.revision()
        });
    authoring.edit(MAIN).apply(revision, edit)?;
    let call = place(&mut authoring, MAIN, Kind::Call(function))?;
    let delta = authoring
        .symbols()
        .function(function)
        .and_then(|found| found.inputs.first().map(|port| port.id))
        .ok_or(Failure::MISSING)?;
    let link = Edit::Connect(
        Endpoint {
            node: literal,
            pin: Pin::Value,
        },
        Endpoint {
            node: call,
            pin: Pin::Port(delta),
        },
    );
    let revision = authoring
        .session(MAIN)
        .map_or(visual::graph::Revision::default(), |session| {
            session.revision()
        });
    authoring.edit(MAIN).apply(revision, link)?;
    place(&mut authoring, MAIN, Kind::Get(score))?;
    Ok(authoring)
}

#[test]
fn declarations_survive_saving_and_reopening() -> Outcome {
    let authoring = authored()?;
    let written = text(&authoring)?;
    assert!(written.starts_with("frameworks-document 3\n"));
    let data = decode(&written)?;
    let reopened = Authoring::restore(&data)?;
    assert_eq!(reopened.symbols(), authoring.symbols());
    assert_eq!(reopened.snapshot()?, authoring.snapshot()?);
    assert_eq!(text(&reopened)?, written);
    assert_eq!(reopened.diagnostics(), authoring.diagnostics());
    Ok(())
}

#[test]
fn content_without_declarations_keeps_its_older_schema() -> Outcome {
    let mut authoring = Authoring::new(DocumentId::new(1), [])?;
    authoring.create_graph("Event Graph")?;
    place(&mut authoring, MAIN, Kind::Health)?;
    assert!(text(&authoring)?.starts_with("frameworks-document 1\n"));
    let second = authoring.create_graph("Scratch")?;
    authoring.delete_graph(second)?;
    assert!(text(&authoring)?.starts_with("frameworks-document 2\n"));
    place(&mut authoring, MAIN, Kind::Literal(DataType::Boolean))?;
    assert!(text(&authoring)?.starts_with("frameworks-document 3\n"));
    Ok(())
}

#[test]
fn older_schemas_do_not_admit_newer_records() -> Outcome {
    let mut authoring = Authoring::new(DocumentId::new(1), [])?;
    authoring.create_graph("Event Graph")?;
    place(&mut authoring, MAIN, Kind::Health)?;
    let plain = text(&authoring)?;
    let problem = |text: String| decode(&text).err().map(|error| error.problem);
    let typed = plain.replacen(" health ", " add-i64 ", 1);
    assert_eq!(problem(typed), Some(Problem::UnknownName));
    let referring = plain.replacen(" health ", " get=0 ", 1);
    assert_eq!(problem(referring), Some(Problem::UnknownName));
    let declared = plain.replacen(
        "graph 0",
        "variable 0 member mutable \"a\" i64 0\ngraph 0",
        1,
    );
    assert_eq!(problem(declared), Some(Problem::UnknownRecord));
    Ok(())
}

#[test]
fn a_reference_to_a_missing_declaration_is_kept_and_diagnosed() -> Outcome {
    let authoring = authored()?;
    let score = authoring
        .symbols()
        .members()
        .next()
        .map(|variable| variable.id.number())
        .ok_or(Failure::MISSING)?;
    let written = text(&authoring)?;
    let mut declaration = String::from("variable ");
    declaration.push_str(&score.to_string());
    declaration.push(' ');
    let kept: Vec<&str> = written
        .split('\n')
        .filter(|line| !line.starts_with(&declaration))
        .collect();
    let orphaned = kept.join("\n");
    let reopened = Authoring::restore(&decode(&orphaned)?)?;
    let found = reopened.diagnostics();
    assert!(
        found
            .iter()
            .any(|finding| finding.code == Code::MissingDeclaration && finding.graph == MAIN)
    );
    assert_eq!(text(&reopened)?, orphaned);
    Ok(())
}

#[test]
fn a_counter_below_a_referenced_identity_is_refused() -> Outcome {
    let authoring = authored()?;
    let written = text(&authoring)?;
    let dangling = written.replacen(" call=", " call=9", 1);
    assert_eq!(
        decode(&dangling).err().map(|error| error.problem),
        Some(Problem::Import(ImportError::Declarations(
            SymbolError::CounterTooLow
        )))
    );
    Ok(())
}

#[test]
fn invalid_declarations_are_refused() -> Outcome {
    let authoring = authored()?;
    let written = text(&authoring)?;
    let refused = |from: &str, to: &str| {
        let altered = written.replacen(from, to, 1);
        assert_ne!(altered, written);
        decode(&altered).err().map(|error| error.problem)
    };
    let declaration = |error| Some(Problem::Import(ImportError::Declarations(error)));
    assert_eq!(
        refused("\"delta\"", "\"two words\""),
        declaration(SymbolError::InvalidName)
    );
    assert_eq!(
        refused("\"delta\"", "\"label\""),
        declaration(SymbolError::NameTaken)
    );
    assert_eq!(refused(" i64 -7", " i64 seven"), Some(Problem::Malformed));
    assert_eq!(refused(" value 9000000000", ""), Some(Problem::Malformed));
    assert_eq!(
        refused(" graph=1", " graph=7"),
        declaration(SymbolError::MissingGraph)
    );
    Ok(())
}

#[test]
fn a_number_of_an_older_document_is_what_its_author_typed() -> Outcome {
    let mut authoring = Authoring::new(DocumentId::new(1), [])?;
    authoring.create_graph("Event Graph")?;
    for kind in [
        Kind::ToFloat,
        Kind::Select(DataType::Float),
        Kind::Relate(Relation::Less, DataType::Float),
    ] {
        place(&mut authoring, MAIN, kind)?;
        assert!(text(&authoring)?.starts_with("frameworks-document 8\n"));
        authoring.undo()?;
    }
    let literal = place(&mut authoring, MAIN, Kind::Literal(DataType::Float))?;
    let tenth = Float::new(0.1).map(Literal::Float);
    let edit = Edit::Literal(literal, tenth.ok_or(Failure::MISSING)?);
    let revision = authoring.session(MAIN).map(|session| session.revision());
    let revision = revision.ok_or(Failure::MISSING)?;
    authoring.edit(MAIN).apply(revision, edit)?;
    place(&mut authoring, MAIN, Kind::Truncate)?;
    let written = text(&authoring)?;
    let older = written
        .replacen("document 8", "document 4", 1)
        .replace("f64", "f32");
    // Read with 64 bits: the nearest single to 0.1 is another number.
    assert_eq!(decode(&older)?, authoring.snapshot()?);
    let problem = |text: String| decode(&text).err().map(|error| error.problem);
    let mixed = written.replacen("document 8", "document 4", 1);
    assert_eq!(problem(mixed), Some(Problem::UnknownName));
    // The word of an older document is one this schema does not know.
    let kept = decode(&written.replace("f64", "f32"))?;
    assert_ne!(kept.symbols.unknown, authoring.symbols().unknown);
    Ok(())
}

#[test]
fn a_refused_document_says_which_names_repeat_and_which_graph_is_wrong() -> Outcome {
    let mut authoring = Authoring::new(DocumentId::new(5), [])?;
    authoring.create_graph("Main")?;
    let class = run(&mut authoring, Refactor::CreateClass)?;
    let rename = Refactor::Rename {
        id: class,
        name: "Bird".into(),
    };
    run(&mut authoring, rename)?;
    let variable = run(
        &mut authoring,
        Refactor::CreateVariable {
            scope: Scope::Member,
            ty: DataType::Integer,
        },
    )?;
    let rename = Refactor::RenameVariable {
        id: variable,
        name: "puffin".into(),
    };
    run(&mut authoring, rename)?;
    let value = place(&mut authoring, MAIN, Kind::Literal(DataType::Integer))?;
    let negate = place(&mut authoring, MAIN, Kind::AddInteger)?;
    let link = Edit::Connect(
        Endpoint {
            node: value,
            pin: Pin::Value,
        },
        Endpoint {
            node: negate,
            pin: Pin::Left,
        },
    );
    let session = authoring.session(MAIN).ok_or(Failure::MISSING)?;
    let revision = session.revision();
    authoring.edit(MAIN).apply(revision, link)?;
    let saved = text(&authoring)?;
    assert_eq!(explain(&saved), None);

    let clashing = saved.replace("puffin", "bird");
    let refused = decode(&clashing).err().map(|error| error.problem);
    let taken = ImportError::Declarations(SymbolError::NameTaken);
    assert_eq!(refused, Some(Problem::Import(taken)));
    assert_eq!(
        explain(&clashing).as_deref(),
        Some("variable \"bird\" and class \"Bird\"")
    );

    let short = decode(&saved.replace("edges=1", "edges=0"))?;
    let error = Authoring::restore(&short).err().ok_or(Failure::MISSING)?;
    assert_eq!(error, ImportError::CounterTooLow);
    assert_eq!(short.about(error).as_deref(), Some("graph \"Main\""));
    Ok(())
}

/// The count of a structure's changes is read back, alone in an older document.
#[test]
fn a_structure_whose_fields_changed_is_read_back() -> Outcome {
    let mut authoring = Authoring::new(DocumentId::new(0x72), [])?;
    authoring.create_graph("Main")?;
    let row = run(&mut authoring, Refactor::CreateStructure)?;
    let wide = PortDraft {
        id: None,
        name: String::from("wide"),
        default: Literal::Integer(0),
    };
    let fields = vec![wide];
    run(&mut authoring, Refactor::SetFields { id: row, fields })?;
    let saved = text(&authoring)?;
    let held = authoring.snapshot()?;
    assert_eq!(decode(&saved)?, held);

    // A build that wrote the count under an older schema left a file that
    // has to open all the same.
    let older = saved.replacen("frameworks-document 8", "frameworks-document 4", 1);
    assert_ne!(older, saved);
    assert_eq!(decode(&older)?, held);
    Ok(())
}

#[test]
fn a_repeated_name_says_what_declares_it_whatever_it_is() -> Outcome {
    let mut authoring = Authoring::new(DocumentId::new(0x71), [])?;
    authoring.create_graph("Main")?;
    let named = |authoring: &mut Authoring, made: Refactor, name: &str| {
        let id = run(authoring, made)?;
        let name = String::from(name);
        run(authoring, Refactor::Rename { id, name }).map(|_| id)
    };
    let bird = named(&mut authoring, Refactor::CreateClass, "Bird")?;
    let seed = run(&mut authoring, Refactor::CreateConstant(DataType::Integer))?;
    let name = String::from("seed");
    run(&mut authoring, Refactor::RenameVariable { id: seed, name })?;
    named(&mut authoring, Refactor::CreateInterface, "flies")?;
    let row = named(&mut authoring, Refactor::CreateStructure, "row")?;
    let port = |name: &str| PortDraft {
        id: None,
        name: String::from(name),
        default: Literal::Integer(0),
    };
    let fields = vec![port("wide"), port("tall")];
    run(&mut authoring, Refactor::SetFields { id: row, fields })?;
    named(&mut authoring, Refactor::CreateTable(row), "rows")?;
    let flight = named(&mut authoring, Refactor::CreateTimeline(bird), "flight")?;
    let held = authoring.snapshot()?;
    let content = held.symbols.contents.iter().find(|held| held.id == flight);
    let mut what = content.ok_or(Failure::MISSING)?.what.clone();
    let Held::Timeline(timeline) = &mut what else {
        return Err(Failure::MISSING);
    };
    for name in ["near_track", "far_track"] {
        timeline.tracks.push(Track {
            id: timeline.next_track,
            name: name.into(),
            sort: TrackSort::Event,
            keys: Vec::new(),
        });
        timeline.next_track += 1;
    }
    let what = Box::new(what);
    run(&mut authoring, Refactor::SetContent { id: flight, what })?;
    let ways = named(&mut authoring, Refactor::CreateEnumeration, "ways")?;
    let case = |name: &str| CaseDraft {
        id: None,
        name: String::from(name),
    };
    let cases = vec![case("upward"), case("downward")];
    run(&mut authoring, Refactor::SetCases { id: ways, cases })?;
    let made = Refactor::CreateSignal { owner: None };
    let sung = named(&mut authoring, made, "sung")?;
    let parameters = vec![port("loud"), port("soft")];
    let set = Refactor::SetParameters {
        id: sung,
        parameters,
    };
    run(&mut authoring, set)?;
    let steer = run(&mut authoring, Refactor::CreateMacro)?;
    let tunnel = |name: &str| TunnelDraft {
        id: None,
        name: String::from(name),
        carries: Carries::Execution,
    };
    let set = Refactor::SetTunnels {
        id: steer,
        inputs: vec![tunnel("lefty"), tunnel("righty")],
        outputs: vec![tunnel("ahead"), tunnel("astern")],
    };
    run(&mut authoring, set)?;

    let saved = text(&authoring)?;
    assert_eq!(explain(&saved), None);
    let repeated = [
        ("seed", "Bird", "constant \"Bird\" and class \"Bird\""),
        ("flies", "Bird", "class \"Bird\" and interface \"Bird\""),
        ("rows", "Bird", "table \"Bird\" and class \"Bird\""),
        ("flight", "Bird", "class \"Bird\" and timeline \"Bird\""),
        (
            "tall",
            "wide",
            "field \"wide\" of row and field \"wide\" of row",
        ),
        (
            "downward",
            "upward",
            "case \"upward\" of ways and case \"upward\" of ways",
        ),
        (
            "soft",
            "loud",
            "parameter \"loud\" of sung and parameter \"loud\" of sung",
        ),
        (
            "far_track",
            "near_track",
            "track \"near_track\" and track \"near_track\"",
        ),
        (
            "righty",
            "lefty",
            "input \"lefty\" of macro and input \"lefty\" of macro",
        ),
        (
            "astern",
            "ahead",
            "output \"ahead\" of macro and output \"ahead\" of macro",
        ),
    ];
    for (name, taken, said) in repeated {
        let [from, to] = [name, taken].map(|word| ["\"", word, "\""].concat());
        let clashing = saved.replace(&from, &to);
        assert_eq!(explain(&clashing).as_deref(), Some(said), "{name}");
    }
    Ok(())
}
