//! Division, conversions and lazy choices: what is refused, what only warns
//! and what is emitted without a check (ADR decisions 1 to 4).

use super::support::{Fixture, Function, Made, Outcome, port};
use compiler::{Generated, Input, Origin, Reason, Refusals, compile};
use visual::authoring::Refactor;
use visual::graph::{DataType, Float, Kind, Literal, NodeId, Pin};

fn int(name: &str) -> visual::authoring::PortDraft {
    port(name, Literal::Integer(0))
}

fn compiled(fixture: &Fixture) -> Made<Result<Generated, Refusals>> {
    let input = Input::capture(&fixture.authoring, |_| None)?;
    Ok(compile(&input))
}

fn functions(generated: &Generated) -> Made<&str> {
    let file = generated
        .files
        .iter()
        .find(|file| file.path == "src/functions.rs");
    Ok(file.ok_or("no functions file")?.text.as_str())
}

/// A function that takes a flag and an integer and returns an integer, with
/// the flag and the integer as the ports of its entry.
struct Body {
    fixture: Fixture,
    function: Function,
    flag: Pin,
    number: Pin,
    result: Pin,
    ret: NodeId,
}

impl Body {
    fn new() -> Made<Self> {
        let mut fixture = Fixture::new(11)?;
        let inputs = vec![port("flag", Literal::Boolean(false)), int("number")];
        let mut function = fixture.function("body", inputs, vec![int("out")])?;
        let ret = fixture.returns(&mut function)?;
        let flag = fixture.port_of(function.id, true, 0)?;
        let number = fixture.port_of(function.id, true, 1)?;
        let result = fixture.port_of(function.id, false, 0)?;
        fixture.connect_in(
            function.graph,
            (function.entry, Pin::Next),
            (ret, Pin::Enter),
        )?;
        Ok(Self {
            fixture,
            function,
            flag,
            number,
            result,
            ret,
        })
    }

    fn node(&mut self, kind: Kind) -> Made<NodeId> {
        self.fixture.place_in(self.function.graph, kind)
    }

    fn value(&mut self, value: Literal) -> Made<NodeId> {
        // A literal already holds its type's default; setting it is no change.
        if value == Literal::default_of(value.data_type()) {
            let kind = Kind::Literal(value.data_type());
            return self.node(kind);
        }
        self.fixture.literal_in(self.function.graph, value)
    }

    fn link(&mut self, from: (NodeId, Pin), to: (NodeId, Pin)) -> Outcome {
        self.fixture.connect_in(self.function.graph, from, to)
    }

    fn returns(&mut self, from: NodeId) -> Outcome {
        self.link((from, Pin::Result), (self.ret, self.result))
    }

    /// `left <kind> right`, both constants, handed back as the result.
    fn operate(&mut self, kind: Kind, left: Literal, right: Literal) -> Made<NodeId> {
        let (left, right) = (self.value(left)?, self.value(right)?);
        let node = self.node(kind)?;
        self.link((left, Pin::Value), (node, Pin::Left))?;
        self.link((right, Pin::Value), (node, Pin::Right))?;
        Ok(node)
    }

    /// `Select(condition, then, otherwise)` handed back as the result.
    fn select(
        &mut self,
        condition: (NodeId, Pin),
        then: (NodeId, Pin),
        otherwise: (NodeId, Pin),
    ) -> Made<NodeId> {
        let select = self.node(Kind::Select(visual::graph::DataType::Integer))?;
        self.link(condition, (select, Pin::Condition))?;
        self.link(then, (select, Pin::True))?;
        self.link(otherwise, (select, Pin::False))?;
        Ok(select)
    }
}

fn refusal_at(result: Made<Result<Generated, Refusals>>) -> Made<(Reason, Option<Origin>)> {
    let told = result?.err().ok_or("it compiled")?;
    let refusal = told.all().first().ok_or("nothing was said")?.clone();
    Ok((refusal.reason, refusal.origin))
}

#[test]
fn a_literal_zero_divisor_is_refused_at_the_division() -> Outcome {
    let mut body = Body::new()?;
    let divide = body.operate(
        Kind::DivideInteger,
        Literal::Integer(7),
        Literal::Integer(0),
    )?;
    body.returns(divide)?;
    let (reason, origin) = refusal_at(compiled(&body.fixture))?;
    assert_eq!(reason, Reason::AlwaysFaults);
    assert!(matches!(origin, Some(Origin::Node { node, .. }) if node == divide));
    Ok(())
}

#[test]
fn a_zero_divisor_makes_the_division_fault_whatever_it_divides() -> Outcome {
    let mut body = Body::new()?;
    let zero = body.value(Literal::Integer(0))?;
    let divide = body.node(Kind::RemainderInteger)?;
    body.link((zero, Pin::Value), (divide, Pin::Right))?;
    body.link((body.function.entry, body.number), (divide, Pin::Left))?;
    body.returns(divide)?;
    let (reason, _) = refusal_at(compiled(&body.fixture))?;
    assert_eq!(reason, Reason::AlwaysFaults);
    Ok(())
}

#[test]
fn constants_that_overflow_are_refused_at_the_operation() -> Outcome {
    let mut body = Body::new()?;
    let add = body.operate(
        Kind::AddInteger,
        Literal::Integer(i64::MAX),
        Literal::Integer(1),
    )?;
    body.returns(add)?;
    let (reason, origin) = refusal_at(compiled(&body.fixture))?;
    assert_eq!(reason, Reason::AlwaysFaults);
    assert!(matches!(origin, Some(Origin::Node { node, .. }) if node == add));
    Ok(())
}

#[test]
fn the_minimum_divided_by_minus_one_is_refused_and_its_remainder_is_not() -> Outcome {
    let mut body = Body::new()?;
    let divide = body.operate(
        Kind::DivideInteger,
        Literal::Integer(i64::MIN),
        Literal::Integer(-1),
    )?;
    body.returns(divide)?;
    assert_eq!(refusal_at(compiled(&body.fixture))?.0, Reason::AlwaysFaults);

    let mut body = Body::new()?;
    let rest = body.operate(
        Kind::RemainderInteger,
        Literal::Integer(i64::MIN),
        Literal::Integer(-1),
    )?;
    body.returns(rest)?;
    let generated = compiled(&body.fixture)?.map_err(|refusal| refusal.to_string())?;
    assert!(functions(&generated)?.contains("support::remainder("));
    Ok(())
}

#[test]
fn a_float_division_by_either_zero_is_refused() -> Outcome {
    for zero in [0.0_f64, -0.0] {
        let mut body = Body::new()?;
        let one = Literal::Float(Float::new(1.0).ok_or("finite")?);
        let zero = Literal::Float(Float::new(zero).ok_or("finite")?);
        let divide = body.operate(Kind::Divide, one, zero)?;
        // A float result cannot feed an integer return: truncate it first.
        let whole = body.node(Kind::Truncate)?;
        body.link((divide, Pin::Result), (whole, Pin::Value))?;
        body.returns(whole)?;
        assert_eq!(refusal_at(compiled(&body.fixture))?.0, Reason::AlwaysFaults);
    }
    Ok(())
}

#[test]
fn a_constant_that_does_not_fit_in_i64_is_refused_and_one_that_does_is_not() -> Outcome {
    let big = Literal::Float(Float::new(9.3e18).ok_or("finite")?);
    let mut body = Body::new()?;
    let source = body.value(big)?;
    let whole = body.node(Kind::Truncate)?;
    body.link((source, Pin::Value), (whole, Pin::Value))?;
    body.returns(whole)?;
    assert_eq!(refusal_at(compiled(&body.fixture))?.0, Reason::AlwaysFaults);

    for (kind, value) in [
        (Kind::Truncate, -1.9_f64),
        (Kind::Floor, -1.9),
        (Kind::Ceiling, 1.1),
        (Kind::Round, -0.0),
    ] {
        let mut body = Body::new()?;
        let source = body.value(Literal::Float(Float::new(value).ok_or("finite")?))?;
        let whole = body.node(kind)?;
        body.link((source, Pin::Value), (whole, Pin::Value))?;
        body.returns(whole)?;
        let generated = compiled(&body.fixture)?.map_err(|refusal| refusal.to_string())?;
        assert!(functions(&generated)?.contains("support::to_int("));
    }
    Ok(())
}

#[test]
fn a_divisor_that_is_zero_only_at_run_time_compiles_and_a_fallback_never_faults() -> Outcome {
    let mut body = Body::new()?;
    let zero = body.value(Literal::Integer(0))?;
    let seven = body.value(Literal::Integer(7))?;
    let one = body.value(Literal::Integer(1))?;
    let divide = body.node(Kind::DivideOrInteger)?;
    body.link((seven, Pin::Value), (divide, Pin::Left))?;
    body.link((zero, Pin::Value), (divide, Pin::Right))?;
    body.link((one, Pin::Value), (divide, Pin::Fallback))?;
    body.returns(divide)?;
    let generated = compiled(&body.fixture)?.map_err(|refusal| refusal.to_string())?;
    assert!(functions(&generated)?.contains("support::divide_or("));
    Ok(())
}

#[test]
fn a_number_is_held_between_bounds_without_a_check() -> Outcome {
    let mut body = Body::new()?;
    let low = body.value(Literal::Float(Float::new(1.5).ok_or("finite")?))?;
    let high = body.value(Literal::Float(Float::new(9.0).ok_or("finite")?))?;
    let real = body.node(Kind::ToFloat)?;
    let clamp = body.node(Kind::Clamp)?;
    let least = body.node(Kind::Minimum)?;
    let most = body.node(Kind::Maximum)?;
    let whole = body.node(Kind::Truncate)?;
    body.link((body.function.entry, body.number), (real, Pin::Value))?;
    body.link((real, Pin::Result), (clamp, Pin::Value))?;
    body.link((low, Pin::Value), (clamp, Pin::Minimum))?;
    body.link((high, Pin::Value), (clamp, Pin::Maximum))?;
    body.link((clamp, Pin::Result), (least, Pin::Left))?;
    body.link((high, Pin::Value), (least, Pin::Right))?;
    body.link((least, Pin::Result), (most, Pin::Left))?;
    body.link((low, Pin::Value), (most, Pin::Right))?;
    body.link((most, Pin::Result), (whole, Pin::Value))?;
    body.returns(whole)?;
    let generated = compiled(&body.fixture)?.map_err(|refusal| refusal.to_string())?;
    let text = functions(&generated)?;
    assert_eq!(text.matches("f64::max(").count(), 2, "{text}");
    assert_eq!(text.matches("f64::min(").count(), 2, "{text}");
    Ok(())
}

#[test]
fn a_nonzero_constant_divisor_needs_no_check() -> Outcome {
    let mut body = Body::new()?;
    let two = body.value(Literal::Integer(2))?;
    let divide = body.node(Kind::DivideInteger)?;
    body.link((two, Pin::Value), (divide, Pin::Right))?;
    body.link((body.function.entry, body.number), (divide, Pin::Left))?;
    body.returns(divide)?;
    let generated = compiled(&body.fixture)?.map_err(|refusal| refusal.to_string())?;
    let text = functions(&generated)?;
    assert!(!text.contains("support::divide("));
    assert!(
        text.contains(" = p1 / 2_i64;") || text.contains(" / 2_i64;"),
        "{text}"
    );
    Ok(())
}

#[test]
fn a_side_a_constant_choice_does_not_take_is_never_worked_out() -> Outcome {
    let mut body = Body::new()?;
    let five = body.value(Literal::Integer(5))?;
    let divide = body.operate(
        Kind::DivideInteger,
        Literal::Integer(1),
        Literal::Integer(0),
    )?;
    let yes = body.value(Literal::Boolean(true))?;
    let select = body.select((yes, Pin::Value), (five, Pin::Value), (divide, Pin::Result))?;
    body.returns(select)?;
    let generated = compiled(&body.fixture)?.map_err(|refusal| refusal.to_string())?;
    assert!(generated.warnings.is_empty());
    assert!(!functions(&generated)?.contains("support::divide("));
    Ok(())
}

#[test]
fn a_side_a_run_time_choice_may_not_take_compiles_and_warns_at_the_operation() -> Outcome {
    let mut body = Body::new()?;
    let five = body.value(Literal::Integer(5))?;
    let divide = body.operate(
        Kind::DivideInteger,
        Literal::Integer(1),
        Literal::Integer(0),
    )?;
    let flag = (body.function.entry, body.flag);
    let select = body.select(flag, (five, Pin::Value), (divide, Pin::Result))?;
    body.returns(select)?;
    let generated = compiled(&body.fixture)?.map_err(|refusal| refusal.to_string())?;
    assert_eq!(generated.warnings.len(), 1);
    let warning = generated.warnings.first().ok_or("no warning")?;
    assert!(matches!(warning.origin, Origin::Node { node, .. } if node == divide));
    // The fault is still emitted: it happens if the flag is false.
    assert!(functions(&generated)?.contains("support::divide("));
    Ok(())
}

#[test]
fn or_with_a_true_left_operand_never_works_out_the_right_one() -> Outcome {
    let mut body = Body::new()?;
    let divide = body.operate(
        Kind::DivideInteger,
        Literal::Integer(1),
        Literal::Integer(0),
    )?;
    let zero = body.value(Literal::Integer(0))?;
    let same = body.node(Kind::Relate(
        visual::graph::Relation::Equal,
        visual::graph::DataType::Integer,
    ))?;
    body.link((divide, Pin::Result), (same, Pin::Left))?;
    body.link((zero, Pin::Value), (same, Pin::Right))?;
    let yes = body.value(Literal::Boolean(true))?;
    let or = body.node(Kind::Or)?;
    body.link((yes, Pin::Value), (or, Pin::Left))?;
    body.link((same, Pin::Result), (or, Pin::Right))?;
    let none = body.value(Literal::Integer(0))?;
    let one = body.value(Literal::Integer(1))?;
    let select = body.select((or, Pin::Result), (one, Pin::Value), (none, Pin::Value))?;
    body.returns(select)?;
    let generated = compiled(&body.fixture)?.map_err(|refusal| refusal.to_string())?;
    assert!(generated.warnings.is_empty());
    assert!(!functions(&generated)?.contains("support::divide("));
    Ok(())
}

#[test]
fn the_conversion_refuses_exactly_from_two_to_the_63_up_and_not_before() -> Outcome {
    let limit = 2.0_f64.powi(63);
    let below = f64::from_bits(limit.to_bits() - 1);
    for (value, refused) in [(below, false), (limit, true), (-limit, false)] {
        let mut body = Body::new()?;
        let source = body.value(Literal::Float(Float::new(value).ok_or("finite")?))?;
        let whole = body.node(Kind::Truncate)?;
        body.link((source, Pin::Value), (whole, Pin::Value))?;
        body.returns(whole)?;
        let result = compiled(&body.fixture)?;
        assert_eq!(result.is_err(), refused, "{value}");
    }
    Ok(())
}

/// `if <condition> { return number / 0 } return number`.
fn branching(constant: Option<bool>) -> Made<(Body, NodeId)> {
    let mut body = Body::new()?;
    let zero = body.value(Literal::Integer(0))?;
    let divide = body.node(Kind::DivideInteger)?;
    body.link((body.function.entry, body.number), (divide, Pin::Left))?;
    body.link((zero, Pin::Value), (divide, Pin::Right))?;
    let branch = body.node(Kind::Branch)?;
    match constant {
        Some(value) => {
            let literal = body.value(Literal::Boolean(value))?;
            body.link((literal, Pin::Value), (branch, Pin::Condition))?;
        }
        None => body.link((body.function.entry, body.flag), (branch, Pin::Condition))?,
    }
    body.link((body.function.entry, Pin::Next), (branch, Pin::Enter))?;
    let faulty = body.node(Kind::Return(body.function.id))?;
    body.link((branch, Pin::True), (faulty, Pin::Enter))?;
    body.link((divide, Pin::Result), (faulty, body.result))?;
    body.link((branch, Pin::False), (body.ret, Pin::Enter))?;
    body.link((body.function.entry, body.number), (body.ret, body.result))?;
    Ok((body, divide))
}

#[test]
fn a_path_a_constant_branch_never_takes_is_not_lowered() -> Outcome {
    let (body, _) = branching(Some(false))?;
    let generated = compiled(&body.fixture)?.map_err(|refusal| refusal.to_string())?;
    assert!(generated.warnings.is_empty());
    assert!(!functions(&generated)?.contains("support::divide("));
    for constant in [Some(true), None] {
        let (body, divide) = branching(constant)?;
        let (reason, origin) = refusal_at(compiled(&body.fixture))?;
        assert_eq!(reason, Reason::AlwaysFaults, "{constant:?}");
        assert!(matches!(origin, Some(Origin::Node { node, .. }) if node == divide));
    }
    Ok(())
}

#[test]
fn a_choice_between_one_wire_and_itself_always_needs_it() -> Outcome {
    let mut body = Body::new()?;
    let zero = body.value(Literal::Integer(0))?;
    let divide = body.node(Kind::DivideInteger)?;
    body.link((body.function.entry, body.number), (divide, Pin::Left))?;
    body.link((zero, Pin::Value), (divide, Pin::Right))?;
    let condition = (body.function.entry, body.flag);
    let select = body.select(condition, (divide, Pin::Result), (divide, Pin::Result))?;
    body.returns(select)?;
    assert_eq!(refusal_at(compiled(&body.fixture))?.0, Reason::AlwaysFaults);
    Ok(())
}

#[test]
fn a_division_blames_its_divisor_and_an_addition_the_node() -> Outcome {
    let mut body = Body::new()?;
    let sum = body.operate(Kind::AddInteger, Literal::Integer(3), Literal::Integer(4))?;
    let seven = body.value(Literal::Integer(7))?;
    let divide = body.node(Kind::DivideInteger)?;
    body.link((seven, Pin::Value), (divide, Pin::Left))?;
    body.link((sum, Pin::Result), (divide, Pin::Right))?;
    body.returns(divide)?;
    let generated = compiled(&body.fixture)??;
    let text: String = generated
        .files
        .iter()
        .map(|file| file.text.as_str())
        .collect();
    let blamed = |verb: &str| {
        let (_, call) = text.split_once(verb)?;
        let (args, _) = call.split_once(")?")?;
        let site = args.rsplit(", ").next()?.parse().ok()?;
        match generated.map.origin(site)? {
            Origin::Node { node, pin, .. } => Some((*node, *pin)),
            _ => None,
        }
    };
    assert_eq!(
        blamed("= support::divide("),
        Some((divide, Some(Pin::Right)))
    );
    assert_eq!(blamed("= support::add("), Some((sum, None)));
    Ok(())
}

#[test]
fn an_input_takes_the_value_written_in_its_node() -> Outcome {
    let mut body = Body::new()?;
    let add = body.node(Kind::AddInteger)?;
    let graph = body.function.graph;
    for (pin, value) in [(Pin::Left, 4021), (Pin::Right, 17)] {
        let input = visual::graph::Endpoint { node: add, pin };
        let value = Some(Literal::Integer(value));
        let session = body.fixture.authoring.session(graph);
        let revision = session.ok_or("no graph")?.revision();
        let edit = visual::graph::Edit::Give(input, value);
        let given = body.fixture.authoring.edit(graph).apply(revision, edit);
        given.map_err(visual::graph::GraphError::message)?;
    }
    body.returns(add)?;
    let generated = compiled(&body.fixture)??;
    let text = functions(&generated)?;
    assert!(text.contains("4021") && text.contains("17"), "{text}");
    Ok(())
}

#[test]
fn the_warning_of_a_deprecated_member_carries_what_its_author_says() -> Outcome {
    let mut fixture = Fixture::new(0x46)?;
    let class = fixture.class("Hero")?;
    let ty = DataType::Integer;
    let rank = fixture.member(class, "rank", ty, Literal::Integer(2))?;
    let note = Some("Use stance instead".into());
    fixture.commit(&Refactor::SetDeprecated { id: rank, note })?;
    let out = vec![int("out")];
    let mut read = fixture.method(class, "read", Vec::new(), out)?;
    let ret = fixture.returns(&mut read)?;
    let result = fixture.port_of(read.id, false, 0)?;
    let get = fixture.place_in(read.graph, Kind::Get(rank))?;
    fixture.connect_in(read.graph, (read.entry, Pin::Next), (ret, Pin::Enter))?;
    fixture.connect_in(read.graph, (get, Pin::Value), (ret, result))?;

    let generated = compiled(&fixture)?.map_err(|refusal| refusal.to_string())?;
    let mut said = generated.warnings.iter().filter(|held| held.id == "FW0046");
    let warning = said.next().ok_or("no warning")?;
    assert_eq!(warning.note.as_deref(), Some("Use stance instead"));
    Ok(())
}

/// An integer a graph hands back is the literal of its node in the Rust that is generated, the
/// smallest one is spelled so that a signed parser takes it, and the same graph gives the same
/// source and the same map every time.
#[test]
fn a_returned_integer_is_the_literal_of_its_node_and_is_generated_the_same_every_time() -> Outcome {
    for (value, spelled) in [(42, "42"), (i64::MIN, "i64::MIN")] {
        let mut body = Body::new()?;
        let literal = body.value(Literal::Integer(value))?;
        body.link((literal, Pin::Value), (body.ret, body.result))?;
        let first = compiled(&body.fixture)?.map_err(|refusal| refusal.to_string())?;
        let again = compiled(&body.fixture)?.map_err(|refusal| refusal.to_string())?;
        assert!(functions(&first)?.contains(spelled), "{spelled}");
        assert_eq!(functions(&first)?, functions(&again)?);
        assert_eq!(first.map, again.map);
        // A constant is folded into what uses it: where it is written leads to
        // the node that returns it.
        let text = functions(&first)?;
        let offset = u32::try_from(text.find(spelled).ok_or("not written")?)?;
        let origin = first.origin_at("src/functions.rs", offset);
        assert!(
            matches!(origin, Some(Origin::Node { node, .. }) if *node == body.ret),
            "{spelled} {origin:?}\n{text}"
        );
    }
    Ok(())
}
