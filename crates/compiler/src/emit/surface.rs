//! The names the engine sees: they are the names the author wrote, so two
//! of them must not be the same and none may be rewritten on the way.

use super::contract::auxiliaries;
use super::facade::exposed;
use super::names::{ident, is_snake};
use crate::ir::{Program, Variant};
use crate::origin::SiteId;
use crate::refusal::{Reason, Refusal, Unsupported};
use std::collections::BTreeSet;

/// What a generated class takes from the engine, or may, whatever the author
/// names. Its other methods are listed by `auxiliaries`.
const RESERVED: [&str; 3] = ["ready", "process", "resume_due"];

fn refuse(program: &Program, site: SiteId) -> Refusal {
    let reason = Reason::Unsupported(Unsupported::EngineName);
    match program.sites.get(site) {
        Some(origin) => Refusal::at(reason, origin.clone()),
        None => Refusal::new(reason),
    }
}

/// Claim `name` in `scope`; false when it is not an engine name as written
/// or is already taken.
fn claim(scope: &mut BTreeSet<String>, name: &str) -> bool {
    let plain = ident(name);
    let written = name == plain || plain.strip_suffix('_') == Some(name);
    written && scope.insert(plain)
}

pub(super) fn check(program: &Program) -> Result<(), Refusal> {
    let mut classes = BTreeSet::from([String::from("Functions")]);
    for class in &program.classes {
        if !claim(&mut classes, &class.name) {
            return Err(refuse(program, class.site));
        }
    }
    // The two methods the facade adds are names a function of the document
    // cannot take.
    let mut facade = BTreeSet::from([String::from("fault_kind"), String::from("fault_site")]);
    for function in program
        .functions
        .iter()
        .filter(|held| exposed(held, program))
    {
        if !claim(&mut facade, &function.name) {
            return Err(refuse(program, function.site));
        }
    }
    for class in &program.classes {
        let mut scope: BTreeSet<String> = RESERVED.iter().map(|name| String::from(*name)).collect();
        scope.extend(
            auxiliaries(program, class)
                .into_iter()
                .map(|held| held.name()),
        );
        for signal in &class.signals {
            // A signal is named in the engine by the name of its Rust function.
            if !is_snake(&ident(&signal.name)) || !claim(&mut scope, &signal.name) {
                return Err(refuse(program, class.site));
            }
        }
        let methods = program
            .functions
            .iter()
            .filter(|held| held.owner == Some(class.id) && held.variant == Variant::Plain);
        for function in methods {
            if !claim(&mut scope, &function.name) {
                return Err(refuse(program, function.site));
            }
        }
    }
    Ok(())
}
