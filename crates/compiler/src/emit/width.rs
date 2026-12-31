//! How many values a method the engine calls can take.
//!
//! The binding carries at most `WIDEST` values into a method (godot-rust
//! `ParamTuple`), so a function of more cannot stand behind `#[func]`. It stays
//! a Rust function, which graphs and handwritten Rust call, and the author is
//! told, unless the rules of the game call it. One that other peers ask for, or
//! that a Callable names, is reached through the engine alone: it is refused.

use super::facade::crossing;
use super::names::ident;
use crate::ir::{Atom, Function, Program, Rvalue, Stmt, Ty, Variant};
use crate::origin::SiteId;
use crate::refusal::{Gathered, Reason, Refusal, Unsupported, Warning};
use std::collections::BTreeSet;

const WIDEST: usize = 14;

/// Whether the engine can carry what `function` takes, past its receiver.
pub(super) fn fits(function: &Function) -> bool {
    let skip = usize::from(function.owner.is_some());
    function.params.len().saturating_sub(skip) <= WIDEST
}

/// Refuse what only the engine could reach and cannot.
pub(crate) fn check(program: &Program, found: &mut Gathered) {
    let mut refuse = |site: SiteId| {
        let refusal = Refusal::new(Reason::Unsupported(Unsupported::EngineInputs));
        found.add(refusal.found_at(program.sites.get(site)));
    };
    for function in &program.functions {
        if function.remote.is_some() && !fits(function) {
            refuse(function.site);
        }
        let stmts = function.blocks.iter().flat_map(|block| &block.stmts);
        for stmt in stmts {
            let Stmt::Assign {
                value: Rvalue::Callable(Atom::Local(object), method),
                site,
                ..
            } = stmt
            else {
                continue;
            };
            let Some(Ty::Object(class, _)) = function.local(*object).map(|held| &held.ty) else {
                continue;
            };
            let named = |held: &Function| {
                held.owner == Some(*class) && ident(&held.name) == ident(method) && !fits(held)
            };
            if program.functions.iter().any(named) {
                refuse(*site);
            }
        }
    }
}

/// What the author is told of each function the engine was not given.
pub(super) fn warnings(program: &Program) -> Vec<Warning> {
    let ruled = |function: &Function| {
        let mut named = program.calculations.iter();
        named.any(|held| held.function == function.id)
    };
    let mut told = BTreeSet::new();
    program
        .functions
        .iter()
        .filter(|held| held.variant == Variant::Plain && held.hook.is_none() && !held.replaced)
        .filter(|held| !fits(held) && crossing(held) && !ruled(held))
        // A function a class inherits is said once.
        .filter(|held| told.insert(held.id))
        .filter_map(|held| program.sites.get(held.site).cloned())
        .map(Warning::not_in_engine)
        .collect()
}
