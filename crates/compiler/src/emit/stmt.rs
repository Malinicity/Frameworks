//! Statements as Rust.

use super::frame::Needs;
use super::imports::Need;
use super::names::{self, Names};
use super::ty;
use super::values::assign;
use super::writer::Writer;
use crate::ir::{Atom, Callee, Const, Function, LocalId, Program, Stmt, Ty};
use crate::live::{Set, atoms_of};
use crate::origin::SiteId;
use crate::refusal::Refusal;
use std::collections::BTreeMap;
use visual::graph::Operation;

pub(super) struct Cx<'p> {
    pub program: &'p Program,
    pub names: &'p Names<'p>,
    pub function: &'p Function,
    /// Constant collections that are read, not built (see `fold`).
    pub folded: BTreeMap<LocalId, Vec<Const>>,
    /// What entering each function needs.
    pub needs: &'p Needs,
}

impl Cx<'_> {
    pub fn local(&self, id: LocalId) -> String {
        names::local(self.function, id)
    }

    pub(super) fn ty_of(&self, id: LocalId) -> Option<&Ty> {
        self.function.local(id).map(|held| &held.ty)
    }

    /// The text that reads `atoms[at]`: moved when nothing reads it again,
    /// copied otherwise.
    pub fn read(&self, atoms: &[Atom], at: usize, live: &Set) -> String {
        let Some(atom) = atoms.get(at).copied() else {
            return String::new();
        };
        match atom {
            Atom::Int(value) => ty::int(value),
            Atom::Float(value) => ty::float(value),
            Atom::Bool(value) => value.to_string(),
            Atom::Local(id) => {
                let name = self.local(id);
                let plain = self.ty_of(id).is_some_and(Ty::is_plain);
                let later = atoms
                    .iter()
                    .skip(at + 1)
                    .any(|rest| *rest == Atom::Local(id));
                if plain || (!live.contains(&id) && !later) {
                    name
                } else {
                    [&name, ".clone()"].concat()
                }
            }
        }
    }

    /// A local to look at without taking it.
    fn borrow(&self, atoms: &[Atom], at: usize) -> String {
        match atoms.get(at) {
            Some(Atom::Local(id)) => ["&", &self.local(*id)].concat(),
            Some(Atom::Int(value)) => ["&", &ty::int(*value)].concat(),
            Some(Atom::Float(value)) => ["&", &ty::float(*value)].concat(),
            Some(Atom::Bool(value)) => ["&", &value.to_string()].concat(),
            None => String::new(),
        }
    }

    /// After code that may have freed it, check that the instance this
    /// activation belongs to is still there. The line belongs to no node.
    fn outlived(&self, w: &mut Writer, site: SiteId) -> Result<(), Refusal> {
        if self.function.owner.is_none() {
            return Ok(());
        }
        let receiver = self.function.params.first().copied();
        let receiver = receiver.ok_or(Refusal::internal("a method without its receiver"))?;
        w.require(Need::Support);
        let check = [
            "support::still_alive(",
            &self.local(receiver),
            ", ",
            &site.number().to_string(),
            ")?;",
        ];
        w.line(&check.concat());
        Ok(())
    }

    /// Where a result goes: nowhere when nothing reads it afterwards.
    fn target(&self, dst: Option<LocalId>, live: &Set) -> String {
        match dst {
            Some(id) if live.contains(&id) => self.local(id),
            _ => String::from("_"),
        }
    }
}

pub(super) fn statement(
    w: &mut Writer,
    cx: &Cx<'_>,
    stmt: &Stmt,
    live: &Set,
) -> Result<(), Refusal> {
    let atoms = atoms_of(stmt);
    let site = match stmt {
        Stmt::Assign { site, .. }
        | Stmt::Collect { site, .. }
        | Stmt::Call { site, .. }
        | Stmt::SetMember { site, .. }
        | Stmt::Emit { site, .. }
        | Stmt::CancelWaits { site, .. }
        | Stmt::Print { site, .. } => *site,
    };
    if matches!(
        stmt,
        Stmt::SetMember { .. } | Stmt::CancelWaits { .. } | Stmt::Emit { .. } | Stmt::Print { .. }
    ) {
        w.require(Need::Support);
    }
    match stmt {
        Stmt::Assign { dst, value, .. } => {
            if cx.folded.contains_key(dst) {
                return Ok(());
            }
            let text = assign(cx, w.uses(), (value, &atoms), live, site.number());
            // A result nobody reads is still computed when computing it can fault.
            let line = if live.contains(dst) {
                [&cx.local(*dst), " = ", ty::bare(&text), ";"].concat()
            } else {
                ["let _ = ", ty::bare(&text), ";"].concat()
            };
            w.site_line(site, &line);
        }
        Stmt::SetMember { class, field, .. } => {
            let object = [
                "support::resolve::<",
                &cx.names.class_path(*class),
                ">(",
                &cx.read(&atoms, 0, live),
                ", ",
                &site.number().to_string(),
                ")?",
            ]
            .concat();
            let write = [
                "object.bind_mut().",
                &cx.names.member(*class, *field),
                " = ",
                &cx.read(&atoms, 1, live),
                ";",
            ]
            .concat();
            w.site_line(
                site,
                &["{ let mut object = ", &object, "; ", &write, " }"].concat(),
            );
        }
        Stmt::CancelWaits { class, .. } => {
            let object = [
                "support::resolve::<",
                &cx.names.class_path(*class),
                ">(",
                &cx.read(&atoms, 0, live),
                ", ",
                &site.number().to_string(),
                ")?",
            ]
            .concat();
            let text = [
                "{ let mut object = ",
                &object,
                "; object.bind_mut().cancel_waits(); }",
            ];
            w.site_line(site, &text.concat());
        }
        Stmt::Emit { class, signal, .. } => {
            let object = [
                "support::resolve::<",
                &cx.names.class_path(*class),
                ">(",
                &cx.read(&atoms, 0, live),
                ", ",
                &site.number().to_string(),
                ")?",
            ]
            .concat();
            let declared = cx
                .program
                .class(*class)
                .and_then(|item| item.signals.iter().find(|held| held.id == *signal));
            let mut sent = Vec::new();
            for (at, (_, ty)) in declared
                .iter()
                .flat_map(|held| held.params.iter())
                .enumerate()
            {
                let value = cx.read(&atoms, at + 1, live);
                sent.push(match ty {
                    Ty::Text => ["GString::from(", &value, ".as_str()).to_variant()"].concat(),
                    Ty::Enum(_) => ["(", &value, " as i64).to_variant()"].concat(),
                    _ => [&value, ".to_variant()"].concat(),
                });
            }
            // An argument is handed over as the engine's own value.
            if !sent.is_empty() {
                w.require(Need::Godot);
            }
            let emit = [
                "object.emit_signal(\"",
                &cx.names.signal(*class, *signal),
                "\", &[",
                &sent.join(", "),
                "]);",
            ]
            .concat();
            let number = site.number().to_string();
            // The engine refuses an emission only while signals are blocked; one that
            // nobody listens to answers `ERR_UNAVAILABLE`, which is not a refusal.
            // And whatever the handlers did,
            // the emitter may no longer exist: then the activation ends, quietly.
            let refused = [
                " if sent != godot::global::Error::OK && sent != godot::global::Error::ERR_UNAVAILABLE { return Err(support::Fault { site: ",
                &number,
                ", kind: support::FaultKind::Signal }); }",
            ]
            .concat();
            let gone = [
                " if !object.is_instance_valid() { return Err(support::Fault { site: ",
                &number,
                ", kind: support::FaultKind::Gone }); }",
            ]
            .concat();
            w.site_line(
                site,
                &[
                    "{ let mut object = ",
                    &object,
                    "; let sent = ",
                    &emit,
                    &refused,
                    &gone,
                    " }",
                ]
                .concat(),
            );
            cx.outlived(w, site)?;
        }
        Stmt::Print { .. } => {
            let text = cx.borrow(&atoms, 0);
            w.site_line(site, &["support::print(", &text, ");"].concat());
        }
        Stmt::Call { dsts, callee, .. } => {
            let Callee::Function(target) = callee;
            let name = ["crate::functions::", &cx.names.function(*target)].concat();
            let args: Vec<String> = (0..atoms.len())
                .map(|at| cx.read(&atoms, at, live))
                .collect();
            let targets: Vec<String> = dsts.iter().map(|dst| cx.target(*dst, live)).collect();
            let binding = match targets.len() {
                0 => String::new(),
                1 => [targets.join(""), String::from(" = ")].concat(),
                _ => ["(", &targets.join(", "), ") = "].concat(),
            };
            let call = [&name, "(", &args.join(", "), ")?;"].concat();
            // Depth and room for the callee's frame are asked before it is
            // entered, at the site of its declaration. The line belongs to no
            // node, so the first line of the node is the call itself.
            let held = cx.program.function(*target);
            let held = held.ok_or(Refusal::internal("a call of an unknown function"))?;
            let probe = [
                "_activation.probe(",
                &cx.needs.of(cx.names, held)?.to_string(),
                ", ",
                &held.site.number().to_string(),
                ")?;",
            ];
            w.line(&probe.concat());
            // The receiver is what it claims to be before anything runs.
            if let Some(owner) = held.owner {
                w.require(Need::Support);
                let reference = args.first();
                let reference =
                    reference.ok_or(Refusal::internal("a call without its receiver"))?;
                let check = [
                    "drop(support::resolve::<",
                    &cx.names.class_path(owner),
                    ">(",
                    reference,
                    ", ",
                    &site.number().to_string(),
                    ")?);",
                ];
                w.line(&check.concat());
            }
            w.site_line(site, &[binding.as_str(), call.as_str()].concat());
            cx.outlived(w, site)?;
        }
        Stmt::Collect {
            dsts,
            op,
            ty: collection,
            missing,
            ..
        } => {
            if let Some(Atom::Local(id)) = atoms.first()
                && let Some(items) = cx.folded.get(id)
            {
                let first = cx.target(dsts.first().copied().flatten(), live);
                let value = if *op == Operation::Length {
                    let set = matches!(collection, Ty::Set(_));
                    [&super::fold::length(items, set).to_string(), "_i64"].concat()
                } else {
                    super::fold::contains(cx.names, items, &cx.borrow(&atoms, 1))
                };
                w.site_line(site, &format_assign(&first, &value));
                return Ok(());
            }
            w.require(Need::Collections);
            let first = cx.target(dsts.first().copied().flatten(), live);
            let second = cx.target(dsts.get(1).copied().flatten(), live);
            let flat = |name: &str, args: &[String]| {
                ["collections::", name, "(", &args.join(", "), ")"].concat()
            };
            let kind = match collection {
                Ty::List(_) => "list",
                Ty::Set(_) => "set",
                _ => "map",
            };
            let call = |verb: &str, args: &[String]| flat(&[kind, "_", verb].concat(), args);
            let owned = |at: usize| cx.read(&atoms, at, live);
            let seen = |at: usize| cx.borrow(&atoms, at);
            let text = match op {
                Operation::Length => format_assign(&first, &call("length", &[seen(0)])),
                Operation::Contains => {
                    format_assign(&first, &call("contains", &[seen(0), seen(1)]))
                }
                Operation::Get => {
                    let default = match missing {
                        Some(value) => ty::constant(cx.names, value),
                        None => String::from("Default::default()"),
                    };
                    let looked = call("get", &[seen(0), seen(1)]);
                    [
                        "match ",
                        &looked,
                        " { Some(found) => { ",
                        &first,
                        " = found; ",
                        &second,
                        " = true; } None => { ",
                        &first,
                        " = ",
                        &default,
                        "; ",
                        &second,
                        " = false; } }",
                    ]
                    .concat()
                }
                Operation::Append
                | Operation::Insert
                | Operation::Union
                | Operation::Intersection
                | Operation::Difference => {
                    let verb = match op {
                        Operation::Append => "append",
                        Operation::Insert => "insert",
                        Operation::Union => "union",
                        Operation::Intersection => "intersection",
                        _ => "difference",
                    };
                    let args: Vec<String> = (0..atoms.len()).map(owned).collect();
                    format_assign(&first, &call(verb, &args))
                }
                Operation::Replace | Operation::Remove => {
                    let verb = if *op == Operation::Replace {
                        "replace"
                    } else {
                        "remove"
                    };
                    let args: Vec<String> = (0..atoms.len()).map(owned).collect();
                    ["(", &first, ", ", &second, ") = ", &call(verb, &args), ";"].concat()
                }
            };
            w.site_line(site, &text);
        }
    }
    Ok(())
}

fn format_assign(target: &str, value: &str) -> String {
    [target, " = ", value, ";"].concat()
}
