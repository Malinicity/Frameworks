//! The rows of the `Change` table: what an effect does to an attribute, by a
//! flat amount, by one read from an attribute of the source, by a number that
//! the caller of the effect brings under a tag or by a function of the documents.

use crate::dialogue::words::upper;
use crate::emit::quoted;
use crate::rows::{decimal, float, has, text, whole};
use visual::semantic::{Row, Structure};

pub(super) const CHANGE: &str = "fn change(attribute: gas_core::identity::AttributeId, operation: gas_core::attributes::ModifierOp, amount: f64) -> gas_core::effects::Modifier {
    gas_core::effects::Modifier {
        attribute: gas_core::attributes::AttributeRef { set: None, attribute },
        operation,
        magnitude: gas_core::magnitudes::Magnitude::Scalable(gas_core::magnitudes::Scalable::flat(amount)),
        channel: 0,
        source_requirements: gas_core::tags::TagQuery::default(),
        target_requirements: gas_core::tags::TagQuery::default(),
    }
}
";

/// A change read from an attribute of the source, taken when the effect is made:
/// `coefficient * attribute + amount`.
pub(super) const SOURCED: &str = "fn sourced(attribute: gas_core::identity::AttributeId, operation: gas_core::attributes::ModifierOp, source: gas_core::identity::AttributeId, coefficient: f64, amount: f64) -> gas_core::effects::Modifier {
    let magnitude = gas_core::magnitudes::Magnitude::AttributeBased(Box::new(gas_core::magnitudes::AttributeBased {
        capture: gas_core::effects::CaptureDefinition {
            actor: gas_core::effects::CaptureActor::Source,
            attribute: gas_core::attributes::AttributeRef { set: None, attribute: source },
            value: gas_core::effects::CaptureValue::Current,
            policy: gas_core::effects::CapturePolicy::Snapshot,
        },
        calculation: gas_core::magnitudes::Calculation::Magnitude,
        shape: gas_core::magnitudes::Shape {
            coefficient: Some(gas_core::magnitudes::Scalable::flat(coefficient)),
            pre_add: None,
            post_add: Some(gas_core::magnitudes::Scalable::flat(amount)),
        },
        curve: None,
        source_requirements: gas_core::tags::TagQuery::default(),
        target_requirements: gas_core::tags::TagQuery::default(),
    }));
    gas_core::effects::Modifier { magnitude, ..change(attribute, operation, 0.0) }
}
";

/// A change by the number the caller of the effect brings under `tag`, as a worn
/// item does with a number of its state; `amount` stands when nothing brings one.
pub(super) const CALLED: &str = "fn called(attribute: gas_core::identity::AttributeId, operation: gas_core::attributes::ModifierOp, tag: gas_core::tags::TagId, amount: f64) -> gas_core::effects::Modifier {
    let magnitude = gas_core::magnitudes::Magnitude::SetByCaller(gas_core::magnitudes::SetByCaller { tag, default: amount, required: false });
    gas_core::effects::Modifier { magnitude, ..change(attribute, operation, 0.0) }
}
";

/// The same with a coefficient: `coefficient * number`, or `amount` when nothing
/// brings one.
pub(super) const SCALED: &str = "#[derive(Debug)]
struct Scaled {
    tag: gas_core::tags::TagId,
    coefficient: f64,
    amount: f64,
}

impl gas_core::magnitudes::MagnitudeCalculation for Scaled {
    fn calculate(&self, context: &gas_core::magnitudes::MagnitudeContext<'_>) -> Result<f64, gas_core::magnitudes::MagnitudeError> {
        let brought = context.callers.iter().find(|(tag, _)| *tag == self.tag);
        Ok(brought.map_or(self.amount, |(_, number)| number * self.coefficient))
    }
}

fn scaled(attribute: gas_core::identity::AttributeId, operation: gas_core::attributes::ModifierOp, tag: gas_core::tags::TagId, coefficient: f64, amount: f64) -> gas_core::effects::Modifier {
    let magnitude = gas_core::magnitudes::Magnitude::Custom(gas_core::magnitudes::Custom {
        calculation: std::rc::Rc::new(Scaled { tag, coefficient, amount }),
        shape: gas_core::magnitudes::Shape::default(),
        curve: None,
    });
    gas_core::effects::Modifier { magnitude, ..change(attribute, operation, 0.0) }
}
";

/// A change by the number a function of the documents gives:
/// `coefficient * number + amount`.
pub(super) const CALCULATED: &str = "fn calculated(attribute: gas_core::identity::AttributeId, operation: gas_core::attributes::ModifierOp, calculation: std::rc::Rc<dyn gas_core::magnitudes::MagnitudeCalculation>, coefficient: f64, amount: f64) -> gas_core::effects::Modifier {
    let magnitude = gas_core::magnitudes::Magnitude::Custom(gas_core::magnitudes::Custom {
        calculation,
        shape: gas_core::magnitudes::Shape {
            coefficient: Some(gas_core::magnitudes::Scalable::flat(coefficient)),
            pre_add: None,
            post_add: Some(gas_core::magnitudes::Scalable::flat(amount)),
        },
        curve: None,
    });
    gas_core::effects::Modifier { magnitude, ..change(attribute, operation, 0.0) }
}
";

/// The function that gives the amount of a change; empty for none.
pub(super) fn calculation_of<'a>(
    structure: &'a Structure,
    row: &'a Row,
) -> Result<&'a str, &'static str> {
    if !has(structure, "Calculation") {
        return Ok("");
    }
    text(
        structure,
        &row.value,
        "Calculation",
        "Calculation of a change is text.",
    )
}

/// The tag under which the caller brings the amount of a change; empty for none.
pub(super) fn caller_of<'a>(
    structure: &'a Structure,
    row: &'a Row,
) -> Result<&'a str, &'static str> {
    if !has(structure, "Caller") {
        return Ok("");
    }
    text(
        structure,
        &row.value,
        "Caller",
        "Caller of a change is text.",
    )
}

/// What multiplies an amount that is read, 1 when the table has no such column.
pub(super) fn coefficient_of(structure: &Structure, row: &Row) -> Result<f64, &'static str> {
    if !has(structure, "Coefficient") {
        return Ok(1.0);
    }
    float(
        structure,
        &row.value,
        "Coefficient",
        "Coefficient of a change is a number.",
    )
}

/// The source attribute a change reads; empty for a flat amount.
pub(super) fn source_of<'a>(
    structure: &'a Structure,
    row: &'a Row,
) -> Result<&'a str, &'static str> {
    if !has(structure, "SourceAttribute") {
        return Ok("");
    }
    text(
        structure,
        &row.value,
        "SourceAttribute",
        "SourceAttribute of a change is text.",
    )
}

/// The line that adds what one row of `Change` does.
pub(super) fn modifier(structure: &Structure, row: &Row) -> Result<String, &'static str> {
    let wrong = "A field of a change has the wrong kind of value.";
    let name = text(structure, &row.value, "Attribute", wrong)?;
    let operation = match whole(structure, &row.value, "Operation", wrong)? {
        0 => "Add",
        1 => "Multiply",
        2 => "Divide",
        3 => "Override",
        _ => {
            return Err(
                "Operation of a change is 0 (add), 1 (multiply), 2 (divide) or 3 (override).",
            );
        }
    };
    let amount = decimal(float(structure, &row.value, "Amount", wrong)?);
    let operation = ["gas_core::attributes::ModifierOp::", operation].concat();
    let source = source_of(structure, row)?;
    let caller = caller_of(structure, row)?;
    let calculation = calculation_of(structure, row)?;
    if !calculation.is_empty() {
        if !source.is_empty() || !caller.is_empty() {
            return Err(
                "A change takes its amount from a Calculation, a Caller or a SourceAttribute: only one of them.",
            );
        }
        let coefficient = coefficient_of(structure, row)?;
        if coefficient == 0.0 {
            return Err("A change with a Calculation needs a Coefficient other than 0.");
        }
        return Ok([
            "    effect.modifiers.push(calculated(",
            &upper(name),
            ", ",
            &operation,
            ", crate::calculations::magnitude(",
            &quoted(calculation),
            ", table)?, ",
            &decimal(coefficient),
            ", ",
            &amount,
            "));\n",
        ]
        .concat());
    }
    if !caller.is_empty() {
        if !source.is_empty() {
            return Err(
                "A change takes its amount from a Caller or from a SourceAttribute, not both.",
            );
        }
        let coefficient = coefficient_of(structure, row)?;
        if coefficient == 0.0 {
            return Err("A change with a Caller needs a Coefficient other than 0.");
        }
        let (made, factor) = if coefficient == 1.0 {
            ("called", String::new())
        } else {
            ("scaled", [&decimal(coefficient), ", "].concat())
        };
        return Ok([
            "    effect.modifiers.push(",
            made,
            "(",
            &upper(name),
            ", ",
            &operation,
            ", table.find(",
            &quoted(caller),
            ")?, ",
            &factor,
            &amount,
            "));\n",
        ]
        .concat());
    }
    if source.is_empty() {
        return Ok([
            "    effect.modifiers.push(change(",
            &upper(name),
            ", ",
            &operation,
            ", ",
            &amount,
            "));\n",
        ]
        .concat());
    }
    let coefficient = coefficient_of(structure, row)?;
    if coefficient == 0.0 {
        return Err("A change with a SourceAttribute needs a Coefficient other than 0.");
    }
    Ok([
        "    effect.modifiers.push(sourced(",
        &upper(name),
        ", ",
        &operation,
        ", ",
        &upper(source),
        ", ",
        &decimal(coefficient),
        ", ",
        &amount,
        "));\n",
    ]
    .concat())
}
