//! Functions that divide, convert and choose lazily, for the engine to call.

use super::{End, Wire, int};
use crate::support::{Fixture, Made, Outcome, port};
use visual::authoring::PortDraft;
use visual::graph::{DataType, Float, Kind, Literal, NodeId, Pin, Relation};

fn real(name: &str) -> PortDraft {
    port(name, Literal::Float(Float::default()))
}

fn flag(name: &str) -> PortDraft {
    port(name, Literal::Boolean(false))
}

fn literal(w: &mut Wire<'_>, value: Literal) -> Made<NodeId> {
    // A literal already holds its type's default; setting it is no change.
    if value == Literal::default_of(value.data_type()) {
        return w.node(Kind::Literal(value.data_type()));
    }
    w.fixture.literal_in(w.graph, value)
}

/// A function of `inputs` whose only result is what `build` ends with. The
/// pins of the entry are handed to `build` in the order of the inputs.
fn pure(
    fixture: &mut Fixture,
    name: &str,
    inputs: Vec<PortDraft>,
    output: PortDraft,
    build: impl FnOnce(&mut Wire<'_>, &[End]) -> Made<End>,
) -> Outcome {
    let count = inputs.len();
    let mut f = fixture.function(name, inputs, vec![output])?;
    let ret = fixture.returns(&mut f)?;
    let out = fixture.port_of(f.id, false, 0)?;
    let mut pins = Vec::new();
    for at in 0..count {
        pins.push((f.entry, fixture.port_of(f.id, true, at)?));
    }
    let mut w = Wire {
        graph: f.graph,
        fixture,
    };
    let result = build(&mut w, &pins)?;
    w.link(result, (ret, out))?;
    w.then(f.entry, ret)
}

/// The pin of the input at `at`.
fn pin(pins: &[End], at: usize) -> Made<End> {
    Ok(*pins.get(at).ok_or("no such input")?)
}

fn binary(w: &mut Wire<'_>, kind: Kind, left: End, right: End) -> Made<End> {
    let node = w.node(kind)?;
    w.link(left, (node, Pin::Left))?;
    w.link(right, (node, Pin::Right))?;
    Ok((node, Pin::Result))
}

fn named(result: Outcome, what: &str) -> Outcome {
    result.map_err(|error| [what, ": ", &error.to_string()].concat().into())
}

pub fn add_to(fixture: &mut Fixture) -> Outcome {
    for (name, kind) in [
        ("divide", Kind::DivideInteger),
        ("rest", Kind::RemainderInteger),
    ] {
        let inputs = vec![int("a"), int("b")];
        let build = |w: &mut Wire<'_>, pins: &[End]| binary(w, kind, pin(pins, 0)?, pin(pins, 1)?);
        named(pure(fixture, name, inputs, int("out"), build), name)?;
    }
    let inputs = vec![int("a"), int("b"), int("fallback")];
    let build = |w: &mut Wire<'_>, pins: &[End]| {
        let node = w.node(Kind::DivideOrInteger)?;
        w.link(pin(pins, 0)?, (node, Pin::Left))?;
        w.link(pin(pins, 1)?, (node, Pin::Right))?;
        w.link(pin(pins, 2)?, (node, Pin::Fallback))?;
        Ok((node, Pin::Result))
    };
    named(
        pure(fixture, "divide_or", inputs, int("out"), build),
        "divide_or",
    )?;
    let build =
        |w: &mut Wire<'_>, pins: &[End]| binary(w, Kind::Divide, pin(pins, 0)?, pin(pins, 1)?);
    let inputs = vec![real("a"), real("b")];
    named(pure(fixture, "ratio", inputs, real("out"), build), "ratio")?;
    for (name, kind) in [
        ("truncate", Kind::Truncate),
        ("floor", Kind::Floor),
        ("ceiling", Kind::Ceiling),
        ("round", Kind::Round),
    ] {
        let build = |w: &mut Wire<'_>, pins: &[End]| {
            let node = w.node(kind)?;
            w.link(pin(pins, 0)?, (node, Pin::Value))?;
            Ok((node, Pin::Result))
        };
        named(
            pure(fixture, name, vec![real("x")], int("out"), build),
            name,
        )?;
    }
    // `b != 0 ? a / b : -1`. The division is worked out only for a divisor
    // that is not zero, so a variable that holds zero does not fault.
    let build = |w: &mut Wire<'_>, pins: &[End]| {
        let zero = literal(w, Literal::Integer(0))?;
        let unless = binary(
            w,
            Kind::Relate(Relation::NotEqual, DataType::Integer),
            pin(pins, 1)?,
            (zero, Pin::Value),
        )?;
        let quotient = binary(w, Kind::DivideInteger, pin(pins, 0)?, pin(pins, 1)?)?;
        let missing = literal(w, Literal::Integer(-1))?;
        let select = w.node(Kind::Select(DataType::Integer))?;
        w.link(unless, (select, Pin::Condition))?;
        w.link(quotient, (select, Pin::True))?;
        w.link((missing, Pin::Value), (select, Pin::False))?;
        Ok((select, Pin::Result))
    };
    named(
        pure(
            fixture,
            "guarded",
            vec![int("a"), int("b")],
            int("out"),
            build,
        ),
        "guarded",
    )?;
    // `x == 0 or 10 / x == 5`: the division is the right operand of an `Or`.
    let build = |w: &mut Wire<'_>, pins: &[End]| {
        let zero = literal(w, Literal::Integer(0))?;
        let ten = literal(w, Literal::Integer(10))?;
        let five = literal(w, Literal::Integer(5))?;
        let equal = Kind::Relate(Relation::Equal, DataType::Integer);
        let first = binary(w, equal, pin(pins, 0)?, (zero, Pin::Value))?;
        let quotient = binary(w, Kind::DivideInteger, (ten, Pin::Value), pin(pins, 0)?)?;
        let second = binary(w, equal, quotient, (five, Pin::Value))?;
        let or = w.node(Kind::Or)?;
        w.link(first, (or, Pin::Left))?;
        w.link(second, (or, Pin::Right))?;
        Ok((or, Pin::Result))
    };
    named(
        pure(fixture, "lenient", vec![int("x")], flag("ok"), build),
        "lenient",
    )?;
    // `x != 0 and 10 / x == 5`: the right operand is not worked out for zero.
    let build = |w: &mut Wire<'_>, pins: &[End]| {
        let zero = literal(w, Literal::Integer(0))?;
        let ten = literal(w, Literal::Integer(10))?;
        let five = literal(w, Literal::Integer(5))?;
        let differs = Kind::Relate(Relation::NotEqual, DataType::Integer);
        let equal = Kind::Relate(Relation::Equal, DataType::Integer);
        let first = binary(w, differs, pin(pins, 0)?, (zero, Pin::Value))?;
        let quotient = binary(w, Kind::DivideInteger, (ten, Pin::Value), pin(pins, 0)?)?;
        let second = binary(w, equal, quotient, (five, Pin::Value))?;
        let and = w.node(Kind::And)?;
        w.link(first, (and, Pin::Left))?;
        w.link(second, (and, Pin::Right))?;
        Ok((and, Pin::Result))
    };
    named(
        pure(fixture, "strict", vec![int("x")], flag("ok"), build),
        "strict",
    )
}
