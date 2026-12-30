//! What each input of a calculation reads, written as the lines that take it.

use super::{Held, captures};
use crate::calculations::Read;

/// The lines that leave in `a0`, `a1`, ... what each input reads. `context` is
/// holds the level and the numbers brought, and `lacking` the site an execution
/// tells a capture it cannot read at; a magnitude gives the error to the core.
pub(super) fn arguments(
    out: &mut String,
    held: &Held<'_>,
    context: &str,
    lacking: Option<u32>,
) -> Vec<String> {
    let count = captures(held.calculation).len();
    if count > 0 {
        let each: Vec<String> = (0..count)
            .map(|at| ["c", &at.to_string()].concat())
            .collect();
        let each = each.join(", ");
        out.push_str(&["        let [", &each, "] = &self.captured;\n"].concat());
    }
    let mut capture = 0;
    let mut arguments = Vec::new();
    // Every roll at once: the world draws as many as `rolls` says.
    let drawn: Vec<String> = held
        .calculation
        .reads
        .iter()
        .enumerate()
        .filter(|(_, read)| **read == Read::Roll)
        .map(|(at, _)| ["a", &at.to_string()].concat())
        .collect();
    if let Some(site) = lacking
        && !drawn.is_empty()
    {
        let (drawn, site) = (drawn.join(", "), site.to_string());
        out.push_str(
            &[
                "        let &[",
                &drawn,
                "] = context.rolls else {\n            return lacking(",
                &site,
                ");\n        };\n",
            ]
            .concat(),
        );
    }
    for (at, read) in held.calculation.reads.iter().enumerate() {
        let name = ["a", &at.to_string()].concat();
        let value = match read {
            // Named by the destructuring above; only an execution rolls.
            Read::Roll => {
                arguments.push(name);
                continue;
            }
            Read::Tagged { target, .. } => {
                let side = if *target { "target" } else { "source" };
                let at = at.to_string();
                [
                    "f64::from(u8::from(context.",
                    side,
                    "_has(self.t",
                    &at,
                    ")))",
                ]
                .concat()
            }
            Read::Level => [context, ".level"].concat(),
            Read::Stacks => String::from("f64::from(context.stacks)"),
            Read::Captured { .. } => {
                let taken = ["context.captured(c", &capture.to_string(), ")"].concat();
                capture += 1;
                taken
            }
            Read::Brought { otherwise, .. } => [
                context,
                ".callers.iter().find(|(tag, _)| *tag == self.t",
                &at.to_string(),
                ").map_or(",
                &crate::rows::decimal(*otherwise),
                ", |(_, number)| *number)",
            ]
            .concat(),
        };
        let line = match (read, lacking) {
            (Read::Captured { .. }, Some(site)) => {
                let site = site.to_string();
                [
                    "        let Ok(",
                    &name,
                    ") = ",
                    &value,
                    " else {\n            return lacking(",
                    &site,
                    ");\n        };\n",
                ]
                .concat()
            }
            (Read::Captured { .. }, None) => {
                ["        let ", &name, " = ", &value, "?;\n"].concat()
            }
            _ => ["        let ", &name, " = ", &value, ";\n"].concat(),
        };
        out.push_str(&line);
        arguments.push(name);
    }
    arguments
}
