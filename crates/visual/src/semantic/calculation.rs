//! Which function of a project can be the calculation that a rule names, and what
//! each of its inputs reads. This is the one judgement of it: the compiler refuses by
//! it what a table names, and the editor offers by it what a cell can name.

use super::relations::{CALLER_PORT, CalculationRole, SOURCE_PORT, TARGET_PORT, caller_form};
use super::{Function, Port, Purity};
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
}

/// What the inputs of a calculation read and its outputs write.
#[derive(Clone, Debug, PartialEq)]
pub struct Signature {
    pub reads: Vec<Read>,
    /// The attributes the outputs of an execution are added to.
    pub writes: Vec<String>,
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
    /// An execution has no outputs, or one that is no attribute.
    Writes,
    /// An input says nothing that can be read.
    Reads,
}

/// The names of the rows that the ports of a calculation can name.
#[derive(Clone, Copy, Debug)]
pub struct PortRows<'a> {
    pub attributes: &'a [&'a str],
    pub tags: &'a [&'a str],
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
    let writes: Vec<String> = match role {
        CalculationRole::Magnitude if function.outputs.len() == 1 => Vec::new(),
        CalculationRole::Magnitude => return Err(Unfit::One),
        CalculationRole::Execution => {
            let names = function.outputs.iter().map(|port| &*port.name);
            let all = !function.outputs.is_empty()
                && names.clone().all(|name| rows.attributes.contains(&name));
            if !all {
                return Err(Unfit::Writes);
            }
            names.map(String::from).collect()
        }
    };
    let reads = function.inputs.iter();
    let reads = reads.map(|port| reading(port, role, rows));
    let reads = reads.collect::<Result<_, _>>()?;
    Ok(Signature { reads, writes })
}

fn reading(port: &Port, role: CalculationRole, rows: PortRows<'_>) -> Result<Read, Unfit> {
    let name = &*port.name;
    if name == "Level" {
        return Ok(Read::Level);
    }
    if name == "Stacks" && role == CalculationRole::Execution {
        return Ok(Read::Stacks);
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
    let mut matching = rows.tags.iter().filter(|tag| caller_form(tag) == wanted);
    let (Some(tag), None) = (matching.next(), matching.next()) else {
        return Err(Unfit::Reads);
    };
    let Literal::Float(otherwise) = port.default else {
        return Err(Unfit::Numbers);
    };
    let tag = String::from(*tag);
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
        };
        let wanted = ("half", CalculationRole::Magnitude);
        let one = [("half", &function)];
        assert!(calculation(one, wanted, rows).is_ok());
        let two = [("half", &function), ("half", &function)];
        assert_eq!(calculation(two, wanted, rows), Err(Unfit::Unknown));
    }
}
