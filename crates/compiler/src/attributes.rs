//! The `Attribute` table: the numbered attributes of one set, and the bounds
//! that keep them in range. A row with `Clamp` on stays at or above `Min`, at or
//! below `Max` when it is not 0, and at or below the current value of the
//! attribute `MaxAttribute` names. The core lowers a pool when its limit drops.

use crate::dialogue::words::upper;
use crate::emit::quoted;
use crate::rows::{decimal, float, has, text, yes};
use visual::semantic::{Row, Structure};

const COLUMNS: &str = "An attribute has a base number and says whether it is meta.";
const WRONG: &str = "A bound of an attribute has the wrong kind of value.";

/// What keeps one attribute in range.
struct Bound<'a> {
    name: &'a str,
    min: f64,
    max: Option<f64>,
    /// The attribute it may not exceed; empty for none.
    ceiling: &'a str,
}

fn number(structure: &Structure, row: &Row, field: &str) -> Result<f64, &'static str> {
    if has(structure, field) {
        float(structure, &row.value, field, WRONG)
    } else {
        Ok(0.0)
    }
}

/// The bounds of a row; none while `Clamp` is off, and then none may be written.
fn bound<'a>(structure: &'a Structure, row: &'a Row) -> Result<Option<Bound<'a>>, &'static str> {
    let clamp = has(structure, "Clamp") && yes(structure, &row.value, "Clamp", WRONG)?;
    let min = number(structure, row, "Min")?;
    let max = number(structure, row, "Max")?;
    let ceiling = if has(structure, "MaxAttribute") {
        text(structure, &row.value, "MaxAttribute", WRONG)?
    } else {
        ""
    };
    if !clamp {
        let unused = min == 0.0 && max == 0.0 && ceiling.is_empty();
        return unused
            .then_some(None)
            .ok_or("Min, Max and MaxAttribute of an attribute need Clamp on.");
    }
    if max != 0.0 && max < min {
        return Err("Max of an attribute is 0 (no maximum) or at least Min.");
    }
    Ok(Some(Bound {
        name: &row.name,
        min,
        max: (max != 0.0).then_some(max),
        ceiling,
    }))
}

/// Every limit names an attribute of the table, and none leads back to itself.
fn limits(bounds: &[Bound<'_>], rows: &[Row]) -> Result<(), &'static str> {
    for held in bounds {
        let mut at = held.ceiling;
        let mut hops = 0;
        while !at.is_empty() {
            if !rows.iter().any(|row| &*row.name == at) {
                return Err(
                    "MaxAttribute names an attribute that is not in the table of attributes.",
                );
            }
            hops += 1;
            if at == held.name || hops > rows.len() {
                return Err("MaxAttribute of an attribute may not lead back to it.");
            }
            at = bounds
                .iter()
                .find(|other| other.name == at)
                .map_or("", |other| other.ceiling);
        }
    }
    Ok(())
}

/// The type that keeps the values of the set: `Free` when no row is clamped.
fn rules(bounds: &[Bound<'_>]) -> (String, &'static str) {
    if bounds.is_empty() {
        let free = "    #[derive(Debug)]\n    struct Free;\n    impl gas_core::attributes::AttributeRules for Free {}\n";
        return (free.to_string(), "Free");
    }
    let mut arms = String::new();
    let mut ceilings = String::new();
    for held in bounds {
        let kept = match held.max {
            Some(max) => ["clamp(", &decimal(held.min), ", ", &decimal(max), ")"].concat(),
            None => ["max(", &decimal(held.min), ")"].concat(),
        };
        arms.push_str(
            &[
                "                    ",
                &upper(held.name),
                " => proposed.",
                &kept,
                ",\n",
            ]
            .concat(),
        );
        if !held.ceiling.is_empty() {
            let pair = ["(", &upper(held.name), ", ", &upper(held.ceiling), "), "].concat();
            ceilings.push_str(&pair);
        }
    }
    let change = |name: &str| {
        [
            "        fn ",
            name,
            "(&self, id: gas_core::identity::AttributeId, proposed: f64, _: &gas_core::attributes::Attributes) -> f64 {\n            Self::kept(id, proposed)\n        }\n",
        ]
        .concat()
    };
    let mut out = [
        "    #[derive(Debug)]\n    struct Bounded;\n    impl Bounded {\n        fn kept(id: gas_core::identity::AttributeId, proposed: f64) -> f64 {\n            match id {\n",
        &arms,
        "                    _ => proposed,\n            }\n        }\n    }\n    impl gas_core::attributes::AttributeRules for Bounded {\n",
        &change("pre_attribute_base_change"),
        &change("pre_attribute_change"),
    ]
    .concat();
    if let Some(pairs) = ceilings.strip_suffix(", ") {
        out.push_str(&[
            "        fn dependent_upper_bounds(&self) -> &[(gas_core::identity::AttributeId, gas_core::identity::AttributeId)] {\n            &[",
            pairs,
            "]\n        }\n",
        ]
        .concat());
    }
    out.push_str("    }\n");
    (out, "Bounded")
}

/// The lines that declare the attributes of the table as the set `set`.
pub(crate) fn attribute_set(
    structure: &Structure,
    rows: &[Row],
    set: &str,
) -> Result<String, &'static str> {
    let mut out = String::new();
    let mut declared = String::new();
    let mut bounds = Vec::new();
    for row in rows {
        let id = upper(&row.name);
        let base = decimal(float(structure, &row.value, "Base", COLUMNS)?);
        let meta = yes(structure, &row.value, "Meta", COLUMNS)?;
        bounds.extend(bound(structure, row)?);
        out.push_str(
            &[
                "    library.attribute(",
                &quoted(&row.name),
                ", ",
                &id,
                ").ok()?;\n",
            ]
            .concat(),
        );
        declared.push_str(
            &[
                "            gas_core::attributes::AttributeDeclaration { id: ",
                &id,
                ", base: ",
                &base,
                ", meta: ",
                if meta { "true" } else { "false" },
                " },\n",
            ]
            .concat(),
        );
    }
    if rows.is_empty() {
        return Ok(out);
    }
    if set.is_empty() {
        return Err("An attribute, tag or effect needs a name.");
    }
    limits(&bounds, rows)?;
    let (kept, named) = rules(&bounds);
    out.push_str(&kept);
    out.push_str(
        &[
            "    let set = gas_core::attributes::SetDefinition {\n",
            "        name: gas_core::attributes::SetId::new(1),\n",
            "        attributes: vec![\n",
            &declared,
            "        ],\n",
            "        rules: std::rc::Rc::new(",
            named,
            "),\n    };\n",
            "    library.set(",
            &quoted(set),
            ", set.into()).ok()?;\n",
        ]
        .concat(),
    );
    Ok(out)
}
