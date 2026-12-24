//! Statements around what is lent (see `lend`): one that reads it borrows it
//! first, and one that would have copied it does only what else it does.

use super::imports::Need;
use super::lend::{Place, statement_at};
use super::shown::Planned;
use super::stmt::{Cx, statement};
use super::ty;
use super::writer::Writer;
use crate::ir::{LocalId, Rvalue, Stmt, Ty};
use crate::live::{Set, atoms_of, defs_of, local_of};
use crate::origin::SiteId;
use crate::refusal::Refusal;
use std::collections::BTreeSet;
use visual::graph::Operation;

/// Write the statement at `place`. What it borrows lives for it alone.
pub(super) fn write(
    w: &mut Writer,
    cx: &Cx<'_>,
    shown: &Planned,
    place: Place,
    (stmt, live): (&Stmt, &Set),
) -> Result<(), Refusal> {
    let defs = defs_of(stmt);
    if let Some(id) = defs.iter().find(|id| cx.lent.is_def(**id, place)) {
        return defined(w, cx, shown, (*id, stmt), live);
    }
    let atoms = atoms_of(stmt).into_iter().filter_map(local_of);
    let borrowed: Vec<LocalId> = atoms.filter(|id| cx.lent.contains(*id)).collect();
    if !borrowed.is_empty() {
        w.open("{");
        bind(w, cx, &borrowed)?;
    }
    statement(w, cx, stmt, live)?;
    // A local nothing reads again was not assigned.
    for local in defs {
        if live.contains(&local) {
            shown.stored(w, local);
        }
    }
    if !borrowed.is_empty() {
        w.close("}");
    }
    Ok(())
}

/// Borrow each of `wanted`, after what it is borrowed through.
fn bind(w: &mut Writer, cx: &Cx<'_>, wanted: &[LocalId]) -> Result<(), Refusal> {
    let mut bound = BTreeSet::new();
    for id in wanted {
        for each in cx.lent.through(*id).iter().chain([id]) {
            if bound.insert(*each) {
                borrow(w, cx, *each)?;
            }
        }
    }
    Ok(())
}

fn source<'p>(cx: &Cx<'p>, id: LocalId) -> Result<&'p Stmt, Refusal> {
    let place = cx.lent.def(id);
    let found = place.and_then(|place| statement_at(cx.function, place));
    found.ok_or(Refusal::internal("a lent value without a source"))
}

fn borrow(w: &mut Writer, cx: &Cx<'_>, id: LocalId) -> Result<(), Refusal> {
    let stmt = source(cx, id)?;
    let atoms = atoms_of(stmt);
    let name = cx.local(id);
    let found = match stmt {
        Stmt::Assign { value, site, .. } => match value {
            Rvalue::Member(class, field, _) => {
                w.require(Need::Support);
                let object = match cx.own(*class, &atoms) {
                    Some(own) => String::from(own),
                    None => cx.object(*class, &atoms, site.number()),
                };
                w.line(&["let object = ", &object, ";"].concat());
                w.line("let held = object.bind();");
                ["&held.", &cx.names.member(*class, *field)].concat()
            }
            Rvalue::Field(of, field, whole) => {
                ["&", &cx.seen(*whole), ".", &cx.names.field(*of, *field)].concat()
            }
            Rvalue::Item(..) => item(w, cx, stmt, *site)?,
            _ => return Err(Refusal::internal("a lent value that is made")),
        },
        Stmt::Collect { missing, .. } => {
            let other = [&name, "_missing"].concat();
            let default = missing.as_ref().map_or_else(
                || String::from("Default::default()"),
                |value| ty::constant(cx.names, value),
            );
            w.line(&["let ", &other, ";"].concat());
            let lookup = lookup(w, cx, stmt)?;
            let none = ["None => { ", &other, " = ", &default, "; &", &other, " }"].concat();
            ["match ", &lookup, " { Some(found) => found, ", &none, " }"].concat()
        }
        _ => return Err(Refusal::internal("a lent value that is made")),
    };
    w.line(&["let ", &name, " = ", &found, ";"].concat());
    Ok(())
}

/// The item of a list at a place it is known to have, borrowed.
fn item(w: &mut Writer, cx: &Cx<'_>, stmt: &Stmt, site: SiteId) -> Result<String, Refusal> {
    let Stmt::Assign {
        value: Rvalue::Item(_, place),
        ..
    } = stmt
    else {
        return Err(Refusal::internal("an item of no list"));
    };
    w.require(Need::Support);
    w.require(Need::Collections);
    let list = cx.borrow(&atoms_of(stmt), 0);
    Ok([
        "collections::list_at(",
        &list,
        ", &",
        &cx.seen(*place),
        ").ok_or(support::Fault { site: ",
        &site.number().to_string(),
        ", kind: support::FaultKind::Invariant })?",
    ]
    .concat())
}

/// What a lookup finds, borrowed, when it finds it.
fn lookup(w: &mut Writer, cx: &Cx<'_>, stmt: &Stmt) -> Result<String, Refusal> {
    let Stmt::Collect { op, ty, args, .. } = stmt else {
        return Err(Refusal::internal("a lookup that is none"));
    };
    let atoms = atoms_of(stmt);
    let whole = args.first().map(|list| cx.seen(*list));
    let whole = whole.ok_or(Refusal::internal("a lookup in nothing"))?;
    Ok(match op {
        Operation::First => [&whole, ".first()"].concat(),
        Operation::Last => [&whole, ".last()"].concat(),
        _ => {
            w.require(Need::Collections);
            let kind = match ty {
                Ty::List(_) => "collections::list_at(",
                _ => "collections::map_at(",
            };
            let (whole, key) = (cx.borrow(&atoms, 0), cx.borrow(&atoms, 1));
            [kind, &whole, ", ", &key, ")"].concat()
        }
    })
}

/// The statement that would have copied `id`: it still faults where it did and
/// says whether it found it, and a Debug build still tells of the value.
fn defined(
    w: &mut Writer,
    cx: &Cx<'_>,
    shown: &Planned,
    (id, stmt): (LocalId, &Stmt),
    live: &Set,
) -> Result<(), Refusal> {
    let atoms = atoms_of(stmt);
    let site = stmt.site();
    match stmt {
        Stmt::Assign {
            value: Rvalue::Member(class, ..),
            ..
        } => {
            if cx.own(*class, &atoms).is_none() {
                let object = cx.object(*class, &atoms, site.number());
                w.site_line(site, &["let _ = ", &object, ";"].concat());
            }
        }
        Stmt::Assign {
            value: Rvalue::Item(..),
            ..
        } => {
            w.open("{");
            bind(w, cx, cx.lent.through(id))?;
            let found = item(w, cx, stmt, site)?;
            w.site_line(site, &["let _ = ", &found, ";"].concat());
            w.close("}");
        }
        Stmt::Collect { dsts, .. } => {
            if let Some(found) = dsts
                .get(1)
                .copied()
                .flatten()
                .filter(|at| live.contains(at))
            {
                w.open("{");
                bind(w, cx, cx.lent.through(id))?;
                let lookup = lookup(w, cx, stmt)?;
                let line = [&cx.local(found), " = ", &lookup, ".is_some();"].concat();
                w.site_line(site, &line);
                shown.stored(w, found);
                w.close("}");
            }
        }
        _ => {}
    }
    let told: Vec<String> = shown.lent(id).collect();
    if !told.is_empty() {
        w.line("#[cfg(debug_assertions)]");
        w.open("{");
        bind(w, cx, &[id])?;
        for line in told {
            w.site_line(site, &line);
        }
        w.close("}");
    }
    Ok(())
}
