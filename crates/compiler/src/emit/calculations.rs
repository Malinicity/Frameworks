//! The functions the tables of the rules name, as the calculations of the core:
//! what the rows of an effect hand to the world, chosen by name when the rules
//! are declared and never again.

mod arguments;

use super::SourceFile;
use super::frame::Needs;
use super::names::Names;
use super::ty;
use crate::calculations::{Calculation, Read, Role, Write};
use crate::dialogue::words::upper;
use crate::ir::{Function, Program, Variant};
use crate::refusal::Refusal;
use arguments::arguments;

const HEAD: &str = "//! The functions of the documents that the tables of the rules name.
";

const CAPTURE: &str = "
/// An attribute of the source as it was when the effect was made, or of the
/// target as it is when the number is asked for.
fn capture(actor: gas_core::effects::CaptureActor, attribute: gas_core::identity::AttributeId) -> gas_core::effects::CaptureDefinition {
    let policy = match actor {
        gas_core::effects::CaptureActor::Source => gas_core::effects::CapturePolicy::Snapshot,
        gas_core::effects::CaptureActor::Target => gas_core::effects::CapturePolicy::Live,
    };
    gas_core::effects::CaptureDefinition {
        actor,
        attribute: gas_core::attributes::AttributeRef { set: None, attribute },
        value: gas_core::effects::CaptureValue::Current,
        policy,
    }
}
";

const LACKING: &str = "
fn lacking(site: u32) {
    crate::support::report(crate::support::failed(\"An execution could not read what it takes.\", site));
}
";

/// What one calculation is written from.
struct Held<'a> {
    calculation: &'a Calculation,
    /// The name of its type.
    name: String,
    program: &'a Program,
    function: &'a Function,
    /// The room its function asks for, and where a lack of it is told.
    probe: String,
}

/// Add the module of calculations to the files of the game, when it has one.
pub(super) fn add(
    files: &mut Vec<SourceFile>,
    program: &Program,
    names: &Names<'_>,
    needs: &Needs,
) -> Result<(), Refusal> {
    if let Some(text) = write(program, names, needs)? {
        let path = String::from("src/calculations.rs");
        files.push(SourceFile { path, text });
    }
    Ok(())
}

/// The root of the crate, with the module declared when there is one.
pub(super) fn declared(program: &Program, root: String) -> String {
    if program.calculations.is_empty() {
        return root;
    }
    root.replacen("mod classes;", "mod calculations;\nmod classes;", 1)
}

/// The source of the module of calculations; none when the tables name no
/// function.
fn write(program: &Program, names: &Names<'_>, needs: &Needs) -> Result<Option<String>, Refusal> {
    if program.calculations.is_empty() {
        return Ok(None);
    }
    let mut all = Vec::new();
    for (at, calculation) in program.calculations.iter().enumerate() {
        let function = program.functions.iter().find(|held| {
            held.variant == Variant::Plain
                && held.owner.is_none()
                && held.id == calculation.function
        });
        let function = function.ok_or(Refusal::internal("a calculation without a function"))?;
        let need = needs.of(names, function)?;
        let site = function.site.number();
        all.push(Held {
            calculation,
            name: ["Calculation", &at.to_string()].concat(),
            program,
            function,
            probe: [&need.to_string(), ", ", &site.to_string()].concat(),
        });
    }
    let mut out = String::from(HEAD);
    let captured = |held: &Held<'_>| !captures(held.calculation).is_empty();
    if all.iter().any(captured) {
        out.push_str(CAPTURE);
    }
    let lacks = |held: &Held<'_>| captured(held) || rolls(held.calculation) > 0;
    if all
        .iter()
        .any(|held| held.calculation.role == Role::Execution && lacks(held))
    {
        out.push_str(LACKING);
    }
    for role in [Role::Magnitude, Role::Execution] {
        dispatch(&mut out, &all, role);
    }
    for held in &all {
        declare(&mut out, held);
        match held.calculation.role {
            Role::Magnitude => magnitude(&mut out, names, held),
            Role::Execution => execution(&mut out, names, held),
        }
    }
    Ok(Some(out))
}

/// The function that gives the calculation of a role by the name a row says.
fn dispatch(out: &mut String, all: &[Held<'_>], role: Role) {
    let mut held = all.iter().filter(|h| h.calculation.role == role).peekable();
    if held.peek().is_none() {
        return;
    }
    let (function, of) = match role {
        Role::Magnitude => ("magnitude", "gas_core::magnitudes::MagnitudeCalculation"),
        Role::Execution => ("execution", "gas_core::effects::ExecutionCalculation"),
    };
    out.push_str(
        &[
            "\npub fn ",
            function,
            "(name: &str, table: &gas_core::tags::TagTable) -> Option<std::rc::Rc<dyn ",
            of,
            ">> {\n    let _ = table;\n    match name {\n",
        ]
        .concat(),
    );
    for held in held {
        out.push_str(
            &[
                "        ",
                &ty::quoted(&held.calculation.name),
                " => Some(std::rc::Rc::new(",
                &held.name,
                " {\n",
            ]
            .concat(),
        );
        let captures = captures(held.calculation);
        if !captures.is_empty() {
            let captures = captures.join(", ");
            out.push_str(&["            captured: [", &captures, "],\n"].concat());
        }
        for (at, tag) in tags(held.calculation) {
            out.push_str(
                &[
                    "            t",
                    &at.to_string(),
                    ": table.find(",
                    &ty::quoted(tag),
                    ")?,\n",
                ]
                .concat(),
            );
        }
        for (at, effect) in effects(held.calculation) {
            out.push_str(
                &[
                    "            e",
                    &at.to_string(),
                    ": gas_core::identity::DefinitionId::from_path(",
                    &ty::quoted(effect),
                    ")?,\n",
                ]
                .concat(),
            );
        }
        out.push_str("        })),\n");
    }
    out.push_str("        _ => None,\n    }\n}\n");
}

fn captures(calculation: &Calculation) -> Vec<String> {
    let captured = calculation.reads.iter().filter_map(|read| match read {
        Read::Captured { target, attribute } => {
            let actor = if *target { "Target" } else { "Source" };
            Some(
                [
                    "capture(gas_core::effects::CaptureActor::",
                    actor,
                    ", crate::content::",
                    &upper(attribute),
                    ")",
                ]
                .concat(),
            )
        }
        _ => None,
    });
    captured.collect()
}

/// The tags the inputs ask for, each with the place of its input.
fn tags(calculation: &Calculation) -> impl Iterator<Item = (usize, &str)> {
    let reads = calculation.reads.iter().enumerate();
    reads.filter_map(|(at, read)| match read {
        Read::Brought { tag, .. } | Read::Tagged { tag, .. } => Some((at, tag.as_str())),
        _ => None,
    })
}

/// The effects the outputs apply, each with the place of its output.
fn effects(calculation: &Calculation) -> impl Iterator<Item = (usize, &str)> {
    let writes = calculation.writes.iter().enumerate();
    writes.filter_map(|(at, write)| match write {
        Write::Apply(effect) => Some((at, effect.as_str())),
        Write::Add(_) => None,
    })
}

fn rolls(calculation: &Calculation) -> usize {
    let reads = calculation.reads.iter();
    reads.filter(|read| **read == Read::Roll).count()
}

fn declare(out: &mut String, held: &Held<'_>) {
    out.push_str(&["\n#[derive(Debug)]\nstruct ", &held.name, " {\n"].concat());
    let count = captures(held.calculation).len();
    if count > 0 {
        let count = count.to_string();
        out.push_str(
            &[
                "    captured: [gas_core::effects::CaptureDefinition; ",
                &count,
                "],\n",
            ]
            .concat(),
        );
    }
    for (at, _) in tags(held.calculation) {
        out.push_str(&["    t", &at.to_string(), ": gas_core::tags::TagId,\n"].concat());
    }
    for (at, _) in effects(held.calculation) {
        let at = at.to_string();
        out.push_str(&["    e", &at, ": gas_core::identity::DefinitionId,\n"].concat());
    }
    out.push_str("}\n");
}

fn call(names: &Names<'_>, held: &Held<'_>, arguments: &[String]) -> String {
    let values = arguments.to_vec();
    let arguments = super::packed::arguments(held.program, held.function, Vec::new(), values);
    [
        "crate::support::probe(",
        &held.probe,
        ").and_then(|()| crate::functions::",
        &names.of(held.function),
        "(",
        &arguments,
        "))",
    ]
    .concat()
}

fn required(out: &mut String, held: &Held<'_>) {
    if !captures(held.calculation).is_empty() {
        out.push_str("    fn required_captures(&self) -> &[gas_core::effects::CaptureDefinition] {\n        &self.captured\n    }\n\n");
    }
}

fn magnitude(out: &mut String, names: &Names<'_>, held: &Held<'_>) {
    out.push_str(
        &[
            "\nimpl gas_core::magnitudes::MagnitudeCalculation for ",
            &held.name,
            " {\n",
        ]
        .concat(),
    );
    required(out, held);
    out.push_str("    fn calculate(&self, context: &gas_core::magnitudes::MagnitudeContext<'_>) -> Result<f64, gas_core::magnitudes::MagnitudeError> {\n        let _ = context;\n");
    let arguments = arguments(out, held, "context", None);
    let call = call(names, held, &arguments);
    out.push_str(&[
        "        match ",
        &call,
        " {\n            Ok(made) => Ok(made),\n            Err(fault) => {\n                crate::support::report(fault);\n                Err(gas_core::magnitudes::MagnitudeError::CalculationFailed)\n            }\n        }\n    }\n}\n",
    ]
    .concat());
}

fn execution(out: &mut String, names: &Names<'_>, held: &Held<'_>) {
    out.push_str(
        &[
            "\nimpl gas_core::effects::ExecutionCalculation for ",
            &held.name,
            " {\n",
        ]
        .concat(),
    );
    required(out, held);
    let writes = &held.calculation.writes;
    let attribute = |name: &str| ["crate::content::", &upper(name)].concat();
    let attributes: Vec<String> = writes
        .iter()
        .filter_map(|write| match write {
            Write::Add(name) => Some(attribute(name)),
            Write::Apply(_) => None,
        })
        .collect();
    let count = rolls(held.calculation);
    if count > 0 {
        let count = count.to_string();
        let said = [
            "    fn rolls(&self) -> usize {\n        ",
            &count,
            "\n    }\n\n",
        ];
        out.push_str(&said.concat());
    }
    out.push_str(&[
        "    fn declared_outputs(&self) -> &[gas_core::identity::AttributeId] {\n        &[",
        &attributes.join(", "),
        "]\n    }\n\n    fn execute(&self, context: &gas_core::effects::ExecutionContext<'_>, output: &mut gas_core::effects::ExecutionOutput) {\n        let _ = context;\n",
    ]
    .concat());
    let site = Some(held.function.site.number());
    let arguments = arguments(out, held, "context.reading", site);
    let made: Vec<String> = (0..writes.len())
        .map(|at| ["r", &at.to_string()].concat())
        .collect();
    let pattern = match made.as_slice() {
        [only] => only.clone(),
        several => ["(", &several.join(", "), ")"].concat(),
    };
    let call = call(names, held, &arguments);
    out.push_str(
        &[
            "        match ",
            &call,
            " {\n            Ok(",
            &pattern,
            ") => {\n",
        ]
        .concat(),
    );
    for (at, (write, value)) in writes.iter().zip(&made).enumerate() {
        let line = match write {
            Write::Add(name) => [
                "                output.add(",
                &attribute(name),
                ", ",
                value,
                ");\n",
            ]
            .concat(),
            Write::Apply(_) => [
                "                if ",
                value,
                " != 0.0 {\n                    output.conditional.push(gas_core::effects::EffectLink::Named(self.e",
                &at.to_string(),
                "));\n                }\n",
            ]
            .concat(),
        };
        out.push_str(&line);
    }
    if held.calculation.reads.contains(&Read::Stacks) {
        out.push_str("                output.stacks_handled = true;\n");
    }
    out.push_str("            }\n            Err(fault) => crate::support::report(fault),\n        }\n    }\n}\n");
}
