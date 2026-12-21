//! Curve samples were taken from Godot 4.8; magnitude values are the ones
//! the original's tests assert.

use crate::attributes::fixture::{ATTACK, driver, set_base, term};
use gas_core::attributes::{AttributeError, AttributeRef, Attributes, ModifierOp, Profile};
use gas_core::effects::{
    CaptureActor, CaptureDefinition, CaptureLedger, CapturePolicy, CaptureValue,
};
use gas_core::identity::AttributeId;
use gas_core::magnitudes::{
    AttributeBased, Calculation, Curve, CurvePoint, Custom, Magnitude, MagnitudeCalculation,
    MagnitudeContext, MagnitudeError, Scalable, SetByCaller, Shape,
};
use gas_core::tags::{
    Operator, TagCounts, TagDeclarations, TagError, TagId, TagQuery, TagQueryExpression, TagTable,
};
use std::rc::Rc;

fn curve(points: &[[f32; 4]]) -> Curve {
    Curve::new(
        points
            .iter()
            .map(|&[offset, value, left_tangent, right_tangent]| CurvePoint {
                offset,
                value,
                left_tangent,
                right_tangent,
            })
            .collect(),
    )
}

#[test]
fn curve_samples_match_engine_table() {
    let flat = curve(&[[0.0, 1.0, 0.0, 0.0], [10.0, 3.0, 0.0, 0.0]]);
    let bent = curve(&[
        [1.0, 2.0, 0.0, 3.0],
        [4.0, 5.0, -2.0, 0.5],
        [9.0, 1.0, 1.5, 0.0],
    ]);
    let one = curve(&[[3.0, 7.0, 1.0, 1.0]]);
    // The engine holds two points of one offset in reverse order of adding.
    let twin = curve(&[[2.0, 8.0, 0.0, 0.0], [2.0, 1.0, 0.0, 0.0]]);
    let table: [(&Curve, &[(f64, f32)]); 5] = [
        (
            &flat,
            &[
                (-5.0, 1.0),
                (0.0, 1.0),
                (2.5, 1.3125),
                (3.3, 1.509_651_9),
                (5.0, 2.0),
                (7.7, 2.731_268),
                (10.0, 3.0),
                (25.0, 3.0),
            ],
        ),
        (
            &bent,
            &[
                (0.0, 2.0),
                (1.0, 2.0),
                (1.7, 3.898_555_5),
                (3.999, 5.001_999),
                (4.0, 5.0),
                (4.1, 5.040_344),
                (6.5, 2.375),
                (9.0, 1.0),
                (12.0, 1.0),
            ],
        ),
        (&one, &[(0.0, 7.0), (3.0, 7.0), (8.0, 7.0)]),
        (&Curve::default(), &[(5.0, 0.0)]),
        (&twin, &[(1.0, 8.0), (2.0, 8.0), (3.0, 1.0)]),
    ];
    for (curve, samples) in table {
        for &(offset, expected) in samples {
            assert_eq!(curve.sample(offset), f64::from(expected), "at {offset}");
        }
    }
}

/// The curve of the original's test bench.
fn bending() -> Rc<Curve> {
    Rc::new(curve(&[
        [0.0, 0.0, 0.0, 0.0],
        [40.0, 0.0, 0.0, 0.0],
        [50.0, 100.0, 0.0, 0.0],
        [100.0, 500.0, 0.0, 0.0],
        [1000.0, 2000.0, 0.0, 0.0],
    ]))
}

struct Bench {
    table: TagTable,
    ledger: CaptureLedger,
    callers: Vec<(TagId, f64)>,
    source_tags: Vec<TagId>,
    source: Attributes,
    target: Attributes,
    held: TagCounts,
}

impl Bench {
    fn new() -> Result<Self, AttributeError> {
        let Ok(table) = TagTable::build(&TagDeclarations::default()) else {
            return Err(AttributeError::Full);
        };
        Ok(Self {
            table,
            ledger: CaptureLedger::default(),
            callers: Vec::new(),
            source_tags: Vec::new(),
            source: driver()?,
            target: driver()?,
            held: TagCounts::with_capacity(4),
        })
    }

    fn context(&self) -> MagnitudeContext<'_> {
        MagnitudeContext {
            level: 1.0,
            captures: &self.ledger,
            callers: &self.callers,
            source_tags: &self.source_tags,
            table: &self.table,
            source: Some(&self.source),
            target: Some(&self.target),
            target_tags: Some(&self.held),
        }
    }

    fn resolve(&mut self, magnitude: &Magnitude) -> Result<f64, MagnitudeError> {
        magnitude.required_captures(|definition| self.ledger.register(definition));
        magnitude.resolve(&self.context())
    }

    fn buff_source(&mut self, amount: f64) -> Result<(), AttributeError> {
        self.source
            .add_contributions(&[term(ATTACK, ModifierOp::Add, amount, 1)])?;
        self.source.recompose(ATTACK)?;
        Ok(())
    }
}

fn source_attack(calculation: Calculation, shape: Shape) -> AttributeBased {
    AttributeBased {
        capture: CaptureDefinition {
            actor: CaptureActor::Source,
            attribute: AttributeRef {
                set: None,
                attribute: ATTACK,
            },
            value: CaptureValue::Current,
            policy: CapturePolicy::Live,
        },
        calculation,
        shape,
        curve: None,
        source_requirements: TagQuery::default(),
        target_requirements: TagQuery::default(),
    }
}

fn flat(value: f64) -> Option<Scalable> {
    Some(Scalable::flat(value))
}

fn shaped(pre_add: f64, coefficient: f64, post_add: f64) -> Shape {
    Shape {
        coefficient: flat(coefficient),
        pre_add: flat(pre_add),
        post_add: flat(post_add),
    }
}

fn attribute(made: AttributeBased) -> Magnitude {
    Magnitude::AttributeBased(Box::new(made))
}

#[test]
fn scalable_without_curve_is_flat() {
    assert_eq!(Scalable::flat(42.0).evaluate(99.0), 42.0);
    let scaled = Scalable {
        value: 10.0,
        curve: Some(Rc::new(curve(&[
            [1.0, 1.0, 0.0, 0.0],
            [2.0, 2.0, 0.0, 0.0],
        ]))),
    };
    assert_eq!((scaled.evaluate(1.0), scaled.evaluate(2.0)), (10.0, 20.0));
}

#[test]
fn attribute_based_coefficient_order() -> Result<(), AttributeError> {
    let mut bench = Bench::new()?;
    let made = source_attack(Calculation::Magnitude, shaped(2.0, 3.0, 1.0));
    assert_eq!(
        bench.resolve(&attribute(made)),
        Ok(37.0),
        "((10 + 2) * 3) + 1"
    );
    set_base(&mut bench.source, ATTACK, 40.0)?;
    let mut made = source_attack(Calculation::Magnitude, shaped(10.0, 2.0, 0.0));
    made.curve = Some(bending());
    assert_eq!(
        bench.resolve(&attribute(made)),
        Ok(500.0),
        "bent after the arithmetic"
    );
    Ok(())
}

#[test]
fn a_calculation_picks_which_reading_is_taken() -> Result<(), AttributeError> {
    let mut bench = Bench::new()?;
    set_base(&mut bench.source, ATTACK, 20.0)?;
    bench.buff_source(12.0)?;
    let table = [
        (Calculation::Magnitude, 32.0),
        (Calculation::BaseValue, 20.0),
        (Calculation::Bonus, 12.0),
    ];
    for (calculation, expected) in table {
        let made = source_attack(calculation, Shape::default());
        assert_eq!(
            bench.resolve(&attribute(made)),
            Ok(expected),
            "{calculation:?}"
        );
    }
    Ok(())
}

#[test]
fn a_frozen_bonus_keeps_both_readings() -> Result<(), AttributeError> {
    let mut bench = Bench::new()?;
    bench.buff_source(5.0)?;
    let mut made = source_attack(Calculation::Bonus, shaped(1.0, 2.0, 3.0));
    made.capture.policy = CapturePolicy::Snapshot;
    let made = attribute(made);
    made.required_captures(|definition| bench.ledger.register(definition));
    assert!(
        bench
            .ledger
            .snapshot(CaptureActor::Source, Some(&bench.source))
    );
    bench.buff_source(100.0)?;
    assert_eq!(made.resolve(&bench.context()), Ok(15.0), "(5 + 1) * 2 + 3");
    Ok(())
}

#[test]
fn reading_up_to_a_channel_stops_before_the_later_ones() -> Result<(), AttributeError> {
    let mut bench = Bench::new()?;
    bench.source.set_profile(Profile::ChannelFolded);
    set_base(&mut bench.source, ATTACK, 100.0)?;
    let mut late = term(ATTACK, ModifierOp::Add, 1000.0, 1);
    late.channel = 3;
    bench
        .source
        .add_contributions(&[term(ATTACK, ModifierOp::Add, 10.0, 1), late])?;
    let made = source_attack(Calculation::UpToChannel(1), Shape::default());
    assert_eq!(bench.resolve(&attribute(made)), Ok(110.0));
    Ok(())
}

#[test]
fn unmet_requirements_are_worth_nothing() -> Result<(), TagError> {
    let Ok(mut bench) = Bench::new() else {
        return Err(TagError::Full);
    };
    let burning = bench.table.intern("Status.Burning")?;
    let wants = |tag| {
        TagQuery::new(TagQueryExpression {
            operator: Operator::AllOf,
            tags: vec![tag],
            expressions: Vec::new(),
        })
    };
    let mut made = source_attack(Calculation::Magnitude, Shape::default());
    made.target_requirements = wants(burning);
    let made = attribute(made);
    assert_eq!(bench.resolve(&made), Ok(0.0));
    bench.held.add(&bench.table, burning);
    assert_eq!(bench.resolve(&made), Ok(10.0));
    let mut made = source_attack(Calculation::Magnitude, Shape::default());
    made.source_requirements = wants(burning);
    let made = attribute(made);
    assert_eq!(bench.resolve(&made), Ok(0.0), "judged on the captured tags");
    bench
        .source_tags
        .push(bench.table.intern("Status.Burning.Deep")?);
    assert_eq!(bench.resolve(&made), Ok(10.0));
    Ok(())
}

#[test]
fn a_reading_says_why_it_failed() -> Result<(), AttributeError> {
    let mut bench = Bench::new()?;
    let mut missing = source_attack(Calculation::Magnitude, Shape::default());
    missing.capture.attribute.attribute = AttributeId::new(40);
    assert_eq!(
        bench.resolve(&attribute(missing)),
        Err(MagnitudeError::AttributeNotFound)
    );
    for calculation in [Calculation::Magnitude, Calculation::UpToChannel(0)] {
        let made = attribute(source_attack(calculation, Shape::default()));
        let mut context = bench.context();
        context.source = None;
        assert_eq!(made.resolve(&context), Err(MagnitudeError::MissingCapture));
    }
    let huge = attribute(source_attack(
        Calculation::Magnitude,
        shaped(0.0, f64::MAX, 0.0),
    ));
    assert_eq!(bench.resolve(&huge), Err(MagnitudeError::NonFinite));
    Ok(())
}

#[test]
fn missing_caller_value_is_refused() -> Result<(), TagError> {
    let Ok(mut bench) = Bench::new() else {
        return Err(TagError::Full);
    };
    let damage = bench.table.intern("Data.Damage")?;
    let caller = |required| {
        Magnitude::SetByCaller(SetByCaller {
            tag: damage,
            default: 4.0,
            required,
        })
    };
    assert_eq!(
        bench.resolve(&caller(true)),
        Err(MagnitudeError::MissingSetByCaller)
    );
    assert_eq!(bench.resolve(&caller(false)), Ok(4.0));
    bench.callers.push((damage, 25.0));
    assert_eq!(bench.resolve(&caller(true)), Ok(25.0));
    assert_eq!(bench.resolve(&caller(false)), Ok(25.0));
    Ok(())
}

#[derive(Debug)]
struct Doubled(Result<f64, MagnitudeError>);

impl MagnitudeCalculation for Doubled {
    fn calculate(&self, context: &MagnitudeContext<'_>) -> Result<f64, MagnitudeError> {
        let attack = context
            .source
            .and_then(|source| source.current(ATTACK))
            .ok_or(MagnitudeError::CalculationFailed)?;
        self.0.map(|factor| attack * factor)
    }
}

#[test]
fn custom_final_curve_applies_last() -> Result<(), AttributeError> {
    let mut bench = Bench::new()?;
    let custom = |factor| {
        Magnitude::Custom(Custom {
            calculation: Rc::new(Doubled(factor)),
            shape: shaped(5.0, 2.0, 7.0),
            curve: Some(bending()),
        })
    };
    assert_eq!(
        bench.resolve(&custom(Ok(2.0))),
        Ok(107.0),
        "raw, pre, coefficient, curve, post"
    );
    assert_eq!(
        bench.resolve(&custom(Err(MagnitudeError::CalculationFailed))),
        Err(MagnitudeError::CalculationFailed)
    );
    assert_eq!(
        bench.resolve(&custom(Ok(f64::INFINITY))),
        Err(MagnitudeError::NonFinite)
    );
    Ok(())
}
