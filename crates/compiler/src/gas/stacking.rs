//! The optional columns of `Effect` that say how its applications stack and
//! how likely one is. A table without them keeps the effects it had.

use crate::emit::quoted;
use crate::rows::{decimal, float, has, text, whole, yes};
use visual::semantic::{Row, Structure};

const WRONG: &str = "A stacking column or Chance of an effect has the wrong kind of value.";

fn number(structure: &Structure, row: &Row, field: &str) -> Result<i64, &'static str> {
    if has(structure, field) {
        whole(structure, &row.value, field, WRONG)
    } else {
        Ok(0)
    }
}

fn flag(structure: &Structure, row: &Row, field: &str, absent: bool) -> Result<bool, &'static str> {
    if has(structure, field) {
        yes(structure, &row.value, field, WRONG)
    } else {
        Ok(absent)
    }
}

/// The component of a chance below 1; none when the effect always applies.
pub(super) fn chance(structure: &Structure, row: &Row) -> Result<Option<String>, &'static str> {
    if !has(structure, "Chance") {
        return Ok(None);
    }
    let chance = float(structure, &row.value, "Chance", WRONG)?;
    if !(0.0..=1.0).contains(&chance) {
        return Err("Chance of an effect is a number from 0 to 1.");
    }
    Ok((chance < 1.0).then(|| {
        [
            "gas_core::effects::Component::Chance(",
            &decimal(chance),
            ")",
        ]
        .concat()
    }))
}

fn said(value: bool) -> &'static str {
    if value { "true" } else { "false" }
}

fn on_reapplication(restart: bool) -> &'static str {
    if restart { "Restart" } else { "Never" }
}

/// The statement that sets the stacking of a row; empty when it does not stack.
pub(super) fn stacking(
    structure: &Structure,
    row: &Row,
    lasting: bool,
) -> Result<String, &'static str> {
    let kind = number(structure, row, "Stacking")?;
    let limit = u32::try_from(number(structure, row, "StackLimit")?)
        .map_err(|_| "StackLimit of an effect is 0 (no limit) or a whole number of stacks.")?;
    let magnitude = flag(structure, row, "StackMagnitude", true)?;
    let refresh = flag(structure, row, "RefreshDuration", false)?;
    let reset = flag(structure, row, "ResetPeriod", false)?;
    let expiration = number(structure, row, "Expiration")?;
    let deny = flag(structure, row, "DenyOverflow", false)?;
    let clear = flag(structure, row, "ClearOnOverflow", false)?;
    let overflow = if has(structure, "Overflow") {
        text(structure, &row.value, "Overflow", WRONG)?
    } else {
        ""
    };
    let kind = match kind {
        0 => {
            let unused = limit == 0
                && magnitude
                && !refresh
                && !reset
                && expiration == 0
                && !deny
                && !clear
                && overflow.is_empty();
            return unused.then(String::new).ok_or(
                "The stacking columns of an effect need Stacking set to 1 (by source) or 2 (by target).",
            );
        }
        1 => "AggregateBySource",
        2 => "AggregateByTarget",
        _ => return Err("Stacking of an effect is 0 (none), 1 (by source) or 2 (by target)."),
    };
    if !lasting {
        return Err("An instant effect does not stay, so it cannot stack.");
    }
    let expiration = match expiration {
        0 => "ClearEntireStack",
        1 => "RemoveSingleStackAndRefreshDuration",
        2 => "RefreshDuration",
        _ => {
            return Err(
                "Expiration of an effect is 0 (whole stack), 1 (one stack) or 2 (refresh duration).",
            );
        }
    };
    if limit == 0 && (deny || clear || !overflow.is_empty()) {
        return Err("DenyOverflow, ClearOnOverflow and Overflow need a StackLimit of 1 or more.");
    }
    if clear && !deny {
        return Err("ClearOnOverflow of an effect needs DenyOverflow.");
    }
    let mut links = Vec::new();
    for name in overflow
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
    {
        links.push(
            [
                "gas_core::effects::EffectLink::Named(gas_core::identity::DefinitionId::from_path(",
                &quoted(name),
                ")?)",
            ]
            .concat(),
        );
    }
    let overflow = if links.is_empty() {
        "Vec::new()".to_owned()
    } else {
        ["vec![", &links.join(", "), "]"].concat()
    };
    Ok([
        "    effect.stacking = gas_core::effects::Stacking {\n        kind: gas_core::effects::StackingType::",
        kind,
        ",\n        limit: ",
        &limit.to_string(),
        ",\n        factor_in_stack_count: ",
        said(magnitude),
        ",\n        deny_overflow: ",
        said(deny),
        ",\n        clear_on_overflow: ",
        said(clear),
        ",\n        overflow: ",
        &overflow,
        ",\n        duration_refresh: gas_core::effects::OnReapplication::",
        on_reapplication(refresh),
        ",\n        period_reset: gas_core::effects::OnReapplication::",
        on_reapplication(reset),
        ",\n        expiration: gas_core::effects::StackExpiration::",
        expiration,
        ",\n    };\n",
    ]
    .concat())
}
