//! The names the engine sees: they are the names the author wrote, so two
//! of them must not be the same and none may be rewritten on the way.

use super::contract::auxiliaries;
use super::exported::shown;
use super::facade::exposed;
use super::names::ident;
use crate::ir::{Program, Variant};
use crate::origin::SiteId;
use crate::refusal::{Reason, Refusal, Unsupported};
use std::collections::BTreeSet;
use visual::semantic::signal_name;

pub(super) const OBSERVERS: &str =
    "/// Why the last call from the engine on this thread returned the default of
/// its result without computing it, or an empty text when it did not fail.
#[func]
fn fault_kind() -> GString {
    match support::last_fault() {
        Some(fault) => GString::from(fault.kind.name()),
        None => GString::new(),
    }
}
/// The site of the graph that raised that fault, or -1.
#[func]
fn fault_site() -> i64 {
    support::last_fault().map_or(-1, |fault| i64::from(fault.site))
}";

/// What a tool planned since the last time, and the way the application gives it the selection.
pub(super) const PLANNED: &str = "#[func]\nfn take_plan() -> VarArray {\n    crate::plan::take()\n}\n\n/// The nodes the author chose, given by the application that runs the tool.\n#[func]\nfn frameworks_bind_selection(nodes: Array<Gd<Node>>) {\n    crate::plan::bind(nodes);\n}";

/// The methods every class of functions has.
const OBSERVING: [&str; 4] = [
    "fault_kind",
    "fault_site",
    "take_plan",
    "frameworks_bind_selection",
];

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
    let mut classes = BTreeSet::new();
    let libraries = program.libraries.iter().map(|held| (&held.name, held.site));
    let named = program.built().map(|held| (&held.name, held.site));
    let named = libraries.chain(named);
    for (name, site) in named.clone() {
        if !claim(&mut classes, name) {
            let mut same =
                named.filter(|(held, other)| ident(held) == ident(name) && *other != site);
            let other = same.next().and_then(|(_, other)| program.sites.get(other));
            return Err(refuse(program, site).and(other.cloned()));
        }
    }
    // The two methods the facade adds are names a function of the document
    // cannot take.
    for library in &program.libraries {
        let mut scope = BTreeSet::from(OBSERVING.map(String::from));
        for function in exposed(program, library) {
            if !claim(&mut scope, &function.name) {
                return Err(refuse(program, function.site));
            }
        }
    }
    for class in program.built() {
        let mut scope: BTreeSet<String> = RESERVED.iter().map(|name| String::from(*name)).collect();
        scope.extend(
            auxiliaries(program, class)
                .into_iter()
                .map(|held| held.name()),
        );
        for signal in &class.signals {
            // A signal is named in the engine by the name of its Rust function.
            if !signal_name(&signal.name) || !claim(&mut scope, &signal.name) {
                return Err(refuse(program, class.site));
            }
        }
        for (_, _, held) in shown(class) {
            if !claim(&mut scope, &held.name) {
                return Err(refuse(program, class.site));
            }
        }
        let methods = program
            .functions
            .iter()
            .filter(|held| held.owner == Some(class.id) || held.is_static_of(class.id))
            .filter(|held| held.variant == Variant::Plain)
            .filter(|held| !held.replaced && held.hook.is_none());
        for function in methods {
            if !claim(&mut scope, &function.name) {
                return Err(refuse(program, function.site));
            }
        }
    }
    Ok(())
}
