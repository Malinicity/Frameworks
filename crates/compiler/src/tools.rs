//! What belongs to the Godot editor and what belongs to the game.
//!
//! A game has nothing of the editor, so code of the game that reaches it is
//! refused with the way that leads there. A tool of the editor changes what
//! the author is working on, so it may only do what can be undone: what would
//! change a node, a resource or a file at once is refused.

use crate::aid::Aid;
use crate::ir::{Callee, Function, Program, Qual, Stmt, Ty};
use crate::native::{Act, Native, NativeClass};
use crate::origin::{Origin, SiteId};
use crate::refusal::{Reason, Refusal, Unsupported};
use std::collections::VecDeque;
use visual::semantic::NativeSort;

/// What a tool leaves as it is, apart from the properties it plans.
const KEPT: [&str; 3] = ["Node", "Resource", "DirAccess"];

pub(crate) fn check(program: &Program) -> Result<(), Refusal> {
    let finds = if program.tools { undone } else { edits };
    for (at, function) in program.functions.iter().enumerate() {
        let Some((why, site)) = finds(program, function) else {
            continue;
        };
        let origin = program.sites.get(site).cloned();
        let origin = origin.ok_or(Refusal::internal("a site that does not exist"))?;
        let refused = Refusal::at(Reason::Unsupported(why), origin);
        return Err(refused.and(way(program, at)));
    }
    for class in program.classes.iter().filter(|_| !program.tools) {
        let known = |name: &String| {
            let mut natives = program.natives.iter();
            natives.any(|held| held.editor && held.name == *name)
        };
        if class.engine.iter().any(known) {
            let origin = program.sites.get(class.site).cloned();
            let why = Reason::Unsupported(Unsupported::EditorOnly);
            return Err(Refusal::new(why).found_at(origin.as_ref()));
        }
    }
    Ok(())
}

/// The calls that lead to the function at `place`, the nearest first, by the
/// shortest way from one that nothing calls.
fn way(program: &Program, place: usize) -> Vec<Origin> {
    let calls = |from: &Function, to: &Function| {
        let stmts = from.blocks.iter().flat_map(|block| &block.stmts);
        let mut sites = stmts.filter_map(|stmt| match stmt {
            Stmt::Call { callee, site, .. } if is(program, *callee, to) => Some(*site),
            _ => None,
        });
        sites.next()
    };
    let mut seen = vec![false; program.functions.len()];
    let mut next = VecDeque::from([(place, Vec::new())]);
    let mut longest: Vec<SiteId> = Vec::new();
    while let Some((at, way)) = next.pop_front() {
        let Some(to) = program.functions.get(at) else {
            break;
        };
        let mut called = false;
        for (from, function) in program.functions.iter().enumerate() {
            let Some(site) = calls(function, to) else {
                continue;
            };
            called = true;
            if let Some(seen) = seen.get_mut(from).filter(|seen| !**seen) {
                *seen = true;
                let mut way = way.clone();
                way.push(site);
                next.push_back((from, way));
            }
        }
        longest = way;
        if !called {
            break;
        }
    }
    let origins = longest.iter().filter_map(|site| program.sites.get(*site));
    origins.cloned().collect()
}

fn is(program: &Program, callee: Callee, function: &Function) -> bool {
    let called = program.called(callee);
    called.is_some_and(|called| std::ptr::eq(called, function))
}

/// Whether an object of `class` is part of what the author works on.
pub(crate) fn is_kept(class: &NativeClass) -> bool {
    let is = |name: &&str| class.name == **name || class.lineage.iter().any(|held| held == *name);
    matches!(class.sort, NativeSort::Class | NativeSort::Script { .. }) && KEPT.iter().any(is)
}

fn objects(ty: &Ty, held: &mut impl FnMut(Qual) -> bool) -> bool {
    match ty {
        Ty::Object(class, _) | Ty::Weak(class) | Ty::Stored(class) | Ty::Enum(class) => {
            held(*class)
        }
        Ty::List(of) | Ty::Set(of) | Ty::Maybe(of) => objects(of, held),
        Ty::Map(by, of) => objects(by, held) || objects(of, held),
        _ => false,
    }
}

/// What `function` of a game uses of the editor, and where.
fn edits(program: &Program, function: &Function) -> Option<(Unsupported, SiteId)> {
    let mut known = |class| program.native(class).is_some_and(|held| held.editor);
    let stmts = function.blocks.iter().flat_map(|block| &block.stmts);
    let mut sites = stmts.filter_map(|stmt| match stmt {
        Stmt::Native { what, site, .. } if known(what.owner) => Some(*site),
        Stmt::Serve { what, site, .. } if what.is_tool() => Some(*site),
        _ => None,
    });
    let used = sites.next().or_else(|| {
        let mut held = function.locals.iter();
        let held = held.any(|local| objects(&local.ty, &mut known));
        held.then_some(function.site)
    });
    used.map(|site| (Unsupported::EditorOnly, site))
}

/// What `function` of a tool does that could not be undone, and where.
fn undone(program: &Program, function: &Function) -> Option<(Unsupported, SiteId)> {
    let stmts = function.blocks.iter().flat_map(|block| &block.stmts);
    let mut sites = stmts.filter_map(|stmt| match stmt {
        Stmt::Native { what, site, .. } if changes(program, what) => Some(*site),
        Stmt::Serve { what, site, .. } if !leaves(*what) => Some(*site),
        _ => None,
    });
    sites.next().map(|site| (Unsupported::NotUndone, site))
}

/// Whether a use of the engine changes what the author works on at once.
/// Writing a property is planned instead, where it is one the engine names.
fn changes(program: &Program, what: &Native) -> bool {
    let Some(owner) = program.native(what.owner) else {
        return true;
    };
    if !matches!(owner.sort, NativeSort::Class | NativeSort::Script { .. }) {
        return false;
    }
    match what.act {
        Act::Read { .. } | Act::Write { .. } => false,
        Act::Call { .. } | Act::Invoke => !what.reads && is_kept(owner),
    }
}

/// Whether what the support code does leaves everything as it was.
const fn leaves(what: Aid) -> bool {
    matches!(
        what,
        Aid::Selected
            | Aid::Rename
            | Aid::Load
            | Aid::Make
            | Aid::Begin
            | Aid::End
            | Aid::Warn
            | Aid::Complain
            | Aid::Row
            | Aid::Rows
            | Aid::Save
            | Aid::Restore
    )
}
