//! Which function of a project can be the calculation that a rule names, and what
//! each of its inputs reads. This is the one judgement of it: the compiler refuses by
//! it what a table names, and the editor offers by it what a cell can name.

use super::relations::{APPLY_PORT, CALLER_PORT, CalculationRole, ROLL_PORT, caller_form};
use super::relations::{SOURCE_CELL_PORT, TARGET_CELL_PORT};
use super::relations::{SOURCE_PORT, SOURCE_TAG_PORT, TARGET_PORT, TARGET_TAG_PORT};
use super::{CellRef, Function, Port, Purity, Symbols};
use crate::graph::Literal;

/// What one input of the function is given.
#[derive(Clone, Debug, PartialEq)]
pub enum Read {
    Level,
    /// The count of the stack, which the execution then answers for.
    Stacks,
    /// An attribute of the source as it was when the effect was made, or of
    /// the target as it is when the number is asked for.
    Captured {
        target: bool,
        attribute: String,
    },
    /// The number the caller of the effect brings under a tag.
    Brought {
        tag: String,
        otherwise: f64,
    },
    /// 1 when the source, or the target, has the tag, and 0 when not.
    Tagged {
        target: bool,
        tag: String,
    },
    /// A number from 0 to 1 drawn for this run of the execution.
    Roll,
}

/// What one output of an execution does.
#[derive(Clone, Debug, PartialEq)]
pub enum Write {
    /// It is added to the attribute.
    Add(String),
    /// When not 0 the effect is applied to the target.
    Apply(String),
}

/// What the inputs of a calculation read and its outputs write.
#[derive(Clone, Debug, PartialEq)]
pub struct Signature {
    pub reads: Vec<Read>,
    /// What the outputs of an execution do, one for each in their order.
    pub writes: Vec<Write>,
}

/// Why a name is that of no calculation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Unfit {
    /// No function, or several, has the name, or the one that has it is not pure.
    Unknown,
    /// An input or an output is not a number.
    Numbers,
    /// A magnitude does not give one number.
    One,
    /// An execution has no outputs, or one that names no attribute and no effect.
    Writes,
    /// An input says nothing that can be read.
    Reads,
    /// An input reads a table cell that is not there, or that names no attribute.
    Cell,
}

/// The names of the rows that the ports of a calculation can name.
#[derive(Clone, Copy, Debug)]
pub struct PortRows<'a> {
    pub attributes: &'a [&'a str],
    pub tags: &'a [&'a str],
    pub effects: &'a [&'a str],
    /// The documents whose tables hold the cells a port can read.
    pub documents: &'a [&'a Symbols],
}

/// The attribute that the cell written `wanted` names, in the one table that has it.
fn in_cell<'a>(rows: PortRows<'a>, wanted: &str) -> Option<&'a str> {
    let cell = CellRef::of_port(wanted)?;
    let mut found = rows.documents.iter().flat_map(|symbols| {
        symbols.contents.iter().filter_map(|content| {
            let table = content.table().filter(|table| table.source.is_here())?;
            let row = table.rows.iter().find(|row| row.name == cell.row)?;
            let fields = &symbols.structure(table.of)?.fields;
            let field = fields.iter().find(|field| field.name == cell.column)?;
            (content.name == cell.table).then(|| row.cell(field))
        })
    });
    let (Some(Literal::Text(said)), None) = (found.next(), found.next()) else {
        return None;
    };
    rows.attributes
        .iter()
        .copied()
        .find(|name| **name == **said)
}

/// The calculation `name` of `role` among the functions of the documents of a project,
/// each given with its name.
pub fn calculation<'a>(
    functions: impl IntoIterator<Item = (&'a str, &'a Function)>,
    (name, role): (&str, CalculationRole),
    rows: PortRows<'_>,
) -> Result<Signature, Unfit> {
    // Only what is called by its name alone: a function of no class that does not wait.
    let mut named = functions.into_iter().filter(|(called, function)| {
        *called == name && function.owner.is_none() && function.purity != Purity::Waits
    });
    let (Some((_, function)), None) = (named.next(), named.next()) else {
        return Err(Unfit::Unknown);
    };
    signature(function, role, rows)
}

fn signature(
    function: &Function,
    role: CalculationRole,
    rows: PortRows<'_>,
) -> Result<Signature, Unfit> {
    if function.purity != Purity::Pure {
        return Err(Unfit::Unknown);
    }
    let number = |port: &Port| matches!(port.default, Literal::Float(_));
    if !function.inputs.iter().chain(&function.outputs).all(number) {
        return Err(Unfit::Numbers);
    }
    let writes: Vec<Write> = match role {
        CalculationRole::Magnitude if function.outputs.len() == 1 => Vec::new(),
        CalculationRole::Magnitude => return Err(Unfit::One),
        CalculationRole::Execution if function.outputs.is_empty() => return Err(Unfit::Writes),
        CalculationRole::Execution => {
            let outputs = function.outputs.iter();
            let outputs = outputs.map(|port| writing(&port.name, rows));
            outputs.collect::<Result<_, _>>()?
        }
    };
    let reads = function.inputs.iter();
    let reads = reads.map(|port| reading(port, role, rows));
    let reads = reads.collect::<Result<_, _>>()?;
    Ok(Signature { reads, writes })
}

/// The one row that a port writes as `wanted`, with _ for each dot.
fn row<'a>(names: &[&'a str], wanted: &str) -> Option<&'a str> {
    let mut matching = names.iter().filter(|name| caller_form(name) == wanted);
    let (first, None) = (matching.next(), matching.next()) else {
        return None;
    };
    first.copied()
}

fn writing(name: &str, rows: PortRows<'_>) -> Result<Write, Unfit> {
    if rows.attributes.contains(&name) {
        return Ok(Write::Add(String::from(name)));
    }
    let effect = name.strip_prefix(APPLY_PORT);
    let effect = effect.and_then(|wanted| row(rows.effects, wanted));
    let effect = effect.ok_or(Unfit::Writes)?;
    Ok(Write::Apply(String::from(effect)))
}

fn reading(port: &Port, role: CalculationRole, rows: PortRows<'_>) -> Result<Read, Unfit> {
    let name = &*port.name;
    if name == "Level" {
        return Ok(Read::Level);
    }
    if role == CalculationRole::Execution {
        if name == "Stacks" {
            return Ok(Read::Stacks);
        }
        let rest = name.strip_prefix(ROLL_PORT);
        if rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('_')) {
            return Ok(Read::Roll);
        }
        for (prefix, target) in [(SOURCE_TAG_PORT, false), (TARGET_TAG_PORT, true)] {
            if let Some(wanted) = name.strip_prefix(prefix) {
                let tag = String::from(row(rows.tags, wanted).ok_or(Unfit::Reads)?);
                return Ok(Read::Tagged { target, tag });
            }
        }
    }
    for (prefix, target) in [(SOURCE_CELL_PORT, false), (TARGET_CELL_PORT, true)] {
        if let Some(wanted) = name.strip_prefix(prefix) {
            let attribute = String::from(in_cell(rows, wanted).ok_or(Unfit::Cell)?);
            return Ok(Read::Captured { target, attribute });
        }
    }
    for (prefix, target) in [(SOURCE_PORT, false), (TARGET_PORT, true)] {
        if let Some(attribute) = name.strip_prefix(prefix)
            && rows.attributes.contains(&attribute)
        {
            let attribute = String::from(attribute);
            return Ok(Read::Captured { target, attribute });
        }
    }
    let wanted = name.strip_prefix(CALLER_PORT).ok_or(Unfit::Reads)?;
    let tag = row(rows.tags, wanted).ok_or(Unfit::Reads)?;
    let Literal::Float(otherwise) = port.default else {
        return Err(Unfit::Numbers);
    };
    let tag = String::from(tag);
    let otherwise = otherwise.get();
    Ok(Read::Brought { tag, otherwise })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::GraphId;
    use crate::graph::SymbolId;

    #[test]
    fn a_name_that_two_functions_have_is_no_calculation() {
        let mut function = Function::new(SymbolId::new(1), GraphId::new(1));
        function.purity = Purity::Pure;
        function.outputs = vec![Port {
            id: SymbolId::new(2),
            name: "amount".into(),
            default: Literal::Float(Default::default()),
        }];
        let rows = PortRows {
            attributes: &[],
            tags: &[],
            effects: &[],
            documents: &[],
        };
        let wanted = ("half", CalculationRole::Magnitude);
        let one = [("half", &function)];
        assert!(calculation(one, wanted, rows).is_ok());
        let two = [("half", &function), ("half", &function)];
        assert_eq!(calculation(two, wanted, rows), Err(Unfit::Unknown));
    }
}
