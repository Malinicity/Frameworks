//! How much native stack a generated function is taken to need, so that a
//! caller can refuse to enter it before its frame exists. A guard inside the
//! function would run after the frame was already claimed.
//!
//! This is an estimate from the typed program with a wide margin, not a bound
//! rustc promises.

use super::names::Names;
use super::stores::Plan;
use crate::ir::{Atom, Const, Function, LocalId, Program, Qual, Term, Ty};
use crate::limits::Bound;
use crate::live::{atoms_of, defs_of};
use crate::refusal::{Reason, Refusal};
use std::collections::BTreeMap;

/// A function that needs more than this is kept out of its callers: inlined,
/// its frame would be claimed before they asked for room.
pub(super) const LARGE: usize = 32 * 1024;

/// What any frame is taken to use besides its values.
const BASE: usize = 16 * 1024;

/// How many bytes are asked for each byte of values the model counts.
const SPREAD: usize = 8;

/// The most a function may be taken to need. A quarter of the margin compiled
/// code leaves on the stack, and enough for a function that keeps 400 texts
/// alive (221 KiB by this model).
const MOST: usize = 256 * 1024;

fn too_large() -> Refusal {
    Refusal::new(Reason::TooLarge(Bound::Frame))
}

fn sum(total: usize, more: usize) -> Result<usize, Refusal> {
    total.checked_add(more).ok_or_else(too_large)
}

/// What a text or a list held by a structure is counted as: what its Rust type
/// takes. A variable of its own counts 64, for what the statement that makes it
/// keeps beside it; a field has no statement of its own, and counting it as
/// one refused functions that hold a few large structures, such as saved games.
const FIELD: usize = 24;

/// The bytes a value of `ty` is counted as. `inside` holds the structures
/// being measured, so that one holding itself by value is refused.
fn size(program: &Program, ty: &Ty, inside: &mut Vec<Qual>) -> Result<usize, Refusal> {
    Ok(match ty {
        Ty::Int | Ty::Float | Ty::Bool | Ty::Enum(_) => 8,
        Ty::Object(..) | Ty::Weak(_) => 16,
        Ty::Builtin(_) => 64,
        Ty::Stored(_) => 128,
        Ty::Text | Ty::List(_) if !inside.is_empty() => FIELD,
        Ty::Text | Ty::List(_) | Ty::Set(_) | Ty::Map(..) => 64,
        Ty::Maybe(held) => sum(size(program, held, inside)?, 16)?,
        Ty::Struct(of) => {
            if inside.contains(of) {
                return Err(too_large());
            }
            let declared = program.structure(*of);
            let declared = declared.ok_or(Refusal::internal("an unknown structure"))?;
            inside.push(*of);
            let mut total = 0;
            for field in &declared.fields {
                total = sum(total, size(program, &field.ty, inside)?)?;
                // Past the limit nothing more has to be measured, which
                // keeps structures of structures from being walked for ever.
                if total > MOST {
                    return Err(too_large());
                }
            }
            inside.pop();
            sum(total, 15)? / 16 * 16
        }
    })
}

fn local_size(program: &Program, function: &Function, id: LocalId) -> Result<usize, Refusal> {
    let local = function.local(id);
    let local = local.ok_or(Refusal::internal("an unknown local"))?;
    size(program, &local.ty, &mut Vec::new())
}

fn atom_size(program: &Program, function: &Function, atom: &Atom) -> Result<usize, Refusal> {
    match atom {
        Atom::Local(id) => local_size(program, function, *id),
        Atom::Int(_) | Atom::Float(_) | Atom::Bool(_) | Atom::Development => Ok(8),
    }
}

/// What entering each generated function is taken to need, and how its body
/// is written.
pub(super) struct Needs(BTreeMap<String, usize>);

impl Needs {
    pub fn of(&self, names: &Names<'_>, function: &Function) -> Result<usize, Refusal> {
        let need = self.0.get(&names.of(function)).copied();
        need.ok_or(Refusal::internal("a function without a frame estimate"))
    }
}

/// What one body is emitted from.
pub(super) struct Prepared {
    pub folded: BTreeMap<LocalId, Vec<Const>>,
    pub texts: BTreeMap<LocalId, super::fold::Text>,
    pub plan: Plan,
}

/// Plan every body before any is written, so that each call knows what the
/// function it enters needs.
pub(super) fn prepare(
    program: &Program,
    names: &Names<'_>,
) -> Result<(Vec<Prepared>, Needs), Refusal> {
    let mut all = Vec::with_capacity(program.functions.len());
    let mut needs = BTreeMap::new();
    for function in &program.functions {
        let folded = super::fold::constants(function);
        let found_at = |refusal: Refusal| refusal.found_at(program.sites.get(function.site));
        let plan = Plan::of(program, function, &folded).map_err(found_at)?;
        let bytes = need(program, function, &plan, &folded).map_err(found_at)?;
        needs.insert(names.of(function), bytes);
        let texts = super::fold::texts(program, function);
        all.push(Prepared {
            folded,
            texts,
            plan,
        });
    }
    Ok((all, Needs(needs)))
}

/// The bytes to ask for before entering `function`.
fn need(
    program: &Program,
    function: &Function,
    plan: &Plan,
    folded: &BTreeMap<LocalId, Vec<Const>>,
) -> Result<usize, Refusal> {
    let mut total = 0;
    for id in &function.params {
        total = sum(total, local_size(program, function, *id)?)?;
    }
    for ty in &function.results {
        total = sum(total, size(program, ty, &mut Vec::new())?)?;
    }
    for number in 0..function.locals.len() {
        let id = LocalId(crate::origin::number(number));
        // What is lent may still need room, for what stands in when it is not found.
        let used = plan.stored.contains(&id) || plan.read.contains(&id) || plan.lent.contains(id);
        if used && !function.params.contains(&id) && !folded.contains_key(&id) {
            total = sum(total, local_size(program, function, id)?)?;
        }
    }
    // The widest statement: its operands and results may all be copied once
    // more on their way into a call or a conversion.
    let mut widest = 0;
    for block in &function.blocks {
        for stmt in &block.stmts {
            let mut held = 0;
            for atom in atoms_of(stmt) {
                held = sum(held, atom_size(program, function, &atom)?)?;
            }
            for dst in defs_of(stmt) {
                held = sum(held, local_size(program, function, dst)?)?;
            }
            widest = widest.max(held);
        }
        if let Term::Wait { captured, .. } = &block.term {
            for id in captured {
                total = sum(total, local_size(program, function, *id)?)?;
            }
        }
    }
    total = sum(total, widest)?;
    let need = total.checked_mul(SPREAD).ok_or_else(too_large)?;
    let need = sum(need, BASE)?;
    if need > MOST {
        return Err(too_large());
    }
    Ok(need)
}
