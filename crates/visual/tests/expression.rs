//! A formula typed as text becomes the operator nodes that compute it.

use visual::authoring::{Authoring, FormulaError, PortDraft, Refactor, StructureError};
use visual::document::{DocumentId, FormatError, GraphId, decode, encode};
use visual::graph::{DataType, GraphError, Kind, Literal, Pin, Position};
use visual::semantic::Scope;

/// Why a step of a test could not run, in the words the product uses.
struct Failure(&'static str);

impl std::fmt::Debug for Failure {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str(self.0)
    }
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

type Outcome = Result<(), Failure>;

const MISSING: Failure = Failure("an expected item was absent");

const ORIGIN: Position = Position::new(40, 80);

/// A function that takes a whole `amount` and a real `rate`.
fn function() -> Result<(Authoring, GraphId), Failure> {
    let mut authoring = Authoring::new(DocumentId::new(7), [])?;
    authoring.create_graph("Event Graph")?;
    let plan = authoring.plan(&Refactor::CreateFunction)?;
    let made = authoring.commit(plan)?;
    let id = made.symbol.ok_or(MISSING)?;
    let port = |name: &str, ty| PortDraft {
        id: None,
        name: name.into(),
        default: Literal::default_of(ty),
    };
    let inputs = vec![
        port("amount", DataType::Integer),
        port("rate", DataType::Float),
    ];
    let drafted = Refactor::SetSignature {
        id,
        inputs,
        outputs: Vec::new(),
    };
    let plan = authoring.plan(&drafted)?;
    authoring.commit(plan)?;
    let graph = authoring.symbols().function(id).ok_or(MISSING)?.graph;
    Ok((authoring, graph))
}

fn express(authoring: &mut Authoring, graph: GraphId, formula: &str) -> Result<(), StructureError> {
    let refactor = Refactor::Express {
        graph,
        formula: formula.into(),
        position: ORIGIN,
    };
    let plan = authoring.plan(&refactor)?;
    authoring.commit(plan)?;
    Ok(())
}

fn kinds(authoring: &Authoring, graph: GraphId) -> Vec<Kind> {
    let nodes = authoring.session(graph).into_iter();
    let nodes = nodes.flat_map(|session| session.graph().nodes());
    nodes.map(|node| node.kind()).collect()
}

fn count(authoring: &Authoring, graph: GraphId, wanted: Kind) -> usize {
    let held = kinds(authoring, graph);
    held.into_iter().filter(|kind| *kind == wanted).count()
}

#[test]
fn a_formula_becomes_wired_operators_and_is_taken_back_at_once() -> Outcome {
    let (mut authoring, graph) = function()?;
    let before = kinds(&authoring, graph).len();
    express(&mut authoring, graph, "(amount + 2 * amount) % 10 - -1")?;
    assert_eq!(count(&authoring, graph, Kind::MultiplyInteger), 1);
    assert_eq!(count(&authoring, graph, Kind::AddInteger), 1);
    assert_eq!(count(&authoring, graph, Kind::RemainderInteger), 1);
    assert_eq!(count(&authoring, graph, Kind::SubtractInteger), 1);
    assert_eq!(
        kinds(&authoring, graph).len(),
        before + 4,
        "literals sit on the nodes"
    );

    let session = authoring.session(graph).ok_or(MISSING)?;
    let graph_now = session.graph();
    let found = graph_now
        .nodes()
        .find(|node| node.kind() == Kind::SubtractInteger);
    let root = found.ok_or(MISSING)?;
    assert_eq!(root.given(Pin::Right), Some(&Literal::Integer(-1)));
    assert!(root.incoming_from(Pin::Left).is_some());
    // Each use of the parameter comes from the entry node itself.
    let entry = graph_now
        .nodes()
        .find(|node| matches!(node.kind(), Kind::Entry(_)));
    let entry = entry.ok_or(MISSING)?.id();
    let from_entry = graph_now.edges().filter(|link| link.from.node == entry);
    assert_eq!(from_entry.count(), 2);

    let text = encode(&authoring.snapshot()?)?;
    assert_eq!(encode(&decode(&text)?)?, text);

    assert_eq!(authoring.undo()?, Some(graph));
    assert_eq!(kinds(&authoring, graph).len(), before);
    Ok(())
}

#[test]
fn a_whole_number_used_with_a_real_one_is_converted() -> Outcome {
    let (mut authoring, graph) = function()?;
    express(&mut authoring, graph, "amount * rate / 2")?;
    assert_eq!(count(&authoring, graph, Kind::ToFloat), 1);
    assert_eq!(count(&authoring, graph, Kind::Multiply), 1);
    assert_eq!(count(&authoring, graph, Kind::Divide), 1);
    Ok(())
}

#[test]
fn a_formula_that_cannot_be_read_changes_nothing() -> Outcome {
    let (mut authoring, graph) = function()?;
    let before = encode(&authoring.snapshot()?)?;
    for (formula, expected) in [
        ("amount +", FormulaError::Syntax),
        ("(amount", FormulaError::Syntax),
        ("amount amount", FormulaError::Syntax),
        ("missing + 1", FormulaError::Unknown),
        ("2.5", FormulaError::Nothing),
        ("-amount_", FormulaError::Unknown),
    ] {
        let refused = express(&mut authoring, graph, formula);
        assert_eq!(refused, Err(StructureError::Formula(expected)), "{formula}");
    }
    assert_eq!(encode(&authoring.snapshot()?)?, before);
    Ok(())
}

#[test]
fn a_variable_is_read_once_however_often_it_is_named() -> Outcome {
    let (mut authoring, graph) = function()?;
    let refactor = Refactor::CreateVariable {
        scope: Scope::Member,
        ty: DataType::Float,
    };
    let plan = authoring.plan(&refactor)?;
    let bonus = authoring.commit(plan)?.symbol.ok_or(MISSING)?;
    let name = authoring.symbols().variable(bonus).ok_or(MISSING)?;
    let formula = [&name.name, " * ", &name.name].concat();
    express(&mut authoring, graph, &formula)?;
    assert_eq!(count(&authoring, graph, Kind::Get(bonus)), 1);
    assert_eq!(count(&authoring, graph, Kind::Multiply), 1);
    Ok(())
}

#[test]
fn a_whole_number_keeps_every_digit_to_the_limits_of_its_type() -> Outcome {
    for (formula, stored) in [
        ("9223372036854775807 + 0", i64::MAX),
        ("-9223372036854775808 + 0", i64::MIN),
        ("- 9223372036854775807 + 0", -i64::MAX),
    ] {
        let (mut authoring, graph) = function()?;
        express(&mut authoring, graph, formula)?;
        let session = authoring.session(graph).ok_or(MISSING)?;
        let mut nodes = session.graph().nodes();
        let sum = nodes.find(|node| node.kind() == Kind::AddInteger);
        let written = sum.ok_or(MISSING)?.given(Pin::Left);
        assert_eq!(written, Some(&Literal::Integer(stored)), "{formula}");
    }
    // Each is a whole number; their sum overflows where it runs.
    let (mut authoring, graph) = function()?;
    express(&mut authoring, graph, "9223372036854775807 + 1")?;
    assert_eq!(count(&authoring, graph, Kind::AddInteger), 1);
    Ok(())
}

#[test]
fn a_number_outside_the_whole_range_is_refused_and_a_point_asks_for_a_real() -> Outcome {
    let (mut authoring, graph) = function()?;
    let before = encode(&authoring.snapshot()?)?;
    for (formula, expected) in [
        ("9223372036854775808 + 0", FormulaError::IntegerRange),
        ("-9223372036854775809 + 0", FormulaError::IntegerRange),
        ("--9223372036854775808 + 0", FormulaError::IntegerRange),
        ("(9223372036854775808) + 0", FormulaError::IntegerRange),
        ("1e + 0", FormulaError::Syntax),
        ("1e+ + 0", FormulaError::Syntax),
        ("-5", FormulaError::Nothing),
    ] {
        let refused = express(&mut authoring, graph, formula);
        assert_eq!(refused, Err(StructureError::Formula(expected)), "{formula}");
    }
    assert_eq!(encode(&authoring.snapshot()?)?, before);
    for formula in [
        "2.0 + 0",
        "2e3 + 0",
        "2E-3 + 0",
        "9223372036854775808.0 + 0",
    ] {
        let (mut authoring, graph) = function()?;
        express(&mut authoring, graph, formula)?;
        assert_eq!(count(&authoring, graph, Kind::Add), 1, "{formula}");
    }
    Ok(())
}
