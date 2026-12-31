//! What an assignment computes, as Rust.

use super::imports::{Imports, Need};
use super::stmt::Cx;
use super::ty;
use crate::ir::{Atom, Const, Rvalue, Ty};
use crate::live::Set;
use visual::semantic::Holding;

pub(super) fn assign(
    cx: &Cx<'_>,
    uses: &mut Imports,
    (value, atoms): (&Rvalue, &[Atom]),
    live: &Set,
    site: u32,
) -> String {
    if matches!(value, Rvalue::ReadPresent(_) | Rvalue::Member(..)) {
        uses.require(Need::Support);
    }
    if let Some(text) = super::number::number(cx, uses, (value, atoms), live, site) {
        return text;
    }
    if let Some(text) = super::engine::value(cx, uses, (value, atoms), live, site) {
        return text;
    }
    let read = |at: usize| cx.read(atoms, at, live);
    match value {
        Rvalue::Recast(from, Ty::Object(_, Holding::Identity) | Ty::Weak(_))
            if !cx.is_plain(*from) =>
        {
            uses.require(Need::Support);
            ["support::Ref::to(&", &cx.seen(*from), ")"].concat()
        }
        // What a weak reference names may be gone, which is no fault to hold.
        Rvalue::Recast(from, Ty::Object(_, Holding::Counted))
            if matches!(cx.atom_ty(*from), Some(Ty::Weak(_))) =>
        {
            uses.require(Need::Support);
            ["support::Held::found(", &cx.seen(*from), ")"].concat()
        }
        Rvalue::Recast(from, Ty::Object(_, Holding::Counted)) if cx.is_plain(*from) => {
            uses.require(Need::Support);
            let held = [&cx.seen(*from), ", ", &site.to_string()].concat();
            ["support::Held::gained(", &held, ")?"].concat()
        }
        Rvalue::Recast(..) => read(0),
        Rvalue::Is(class, of) | Rvalue::Only(class, of) => {
            uses.require(Need::Support);
            let sign = if cx.is_plain(*of) { "" } else { "&" };
            let place = [sign, &cx.seen(*of)].concat();
            match value {
                Rvalue::Only(..) => cx.names.is_only(*class, &place),
                _ => cx.names.is(*class, &place),
            }
        }
        // Nodes push into a list made empty: `vec![]` before them is the lint
        // `vec_init_then_push`.
        Rvalue::Const(Const::List(_, items)) if items.is_empty() => String::from("Vec::from([])"),
        Rvalue::Const(held) => ty::constant(cx.names, held),
        Rvalue::Use(_) => read(0),
        Rvalue::Empty(_) => String::from("None"),
        Rvalue::Wrap(_) => ["Some(", &read(0), ")"].concat(),
        Rvalue::Present(cell) => match cell {
            Atom::Local(id) => [&cx.local(*id), ".is_some()"].concat(),
            _ => String::new(),
        },
        Rvalue::ReadPresent(_) => [
            &read(0),
            ".ok_or(support::Fault { site: ",
            &site.to_string(),
            ", kind: support::FaultKind::Invariant })?",
        ]
        .concat(),
        Rvalue::Int(..)
        | Rvalue::Within(..)
        | Rvalue::Float(..)
        | Rvalue::DivideOr(..)
        | Rvalue::ToFloat(_)
        | Rvalue::ToInt(..)
        | Rvalue::Not(_)
        | Rvalue::Compare(..)
        | Rvalue::Same(..)
        | Rvalue::Compose(..)
        | Rvalue::Component(..)
        | Rvalue::Turns(..)
        | Rvalue::Route(..)
        | Rvalue::Routed(_)
        | Rvalue::Operate(..) => String::new(),
        Rvalue::Item(list, place) => {
            uses.require(Need::Support);
            uses.require(Need::Collections);
            [
                "collections::list_get(",
                &cx.borrow(&[*list], 0),
                ", &",
                &cx.seen(*place),
                ").ok_or(support::Fault { site: ",
                &site.to_string(),
                ", kind: support::FaultKind::Invariant })?",
            ]
            .concat()
        }
        Rvalue::Arrange(..) => {
            uses.require(Need::Collections);
            ["collections::list_arrange(", &read(0), ", ", &read(1), ")"].concat()
        }
        Rvalue::Callable(object, method) => {
            uses.require(Need::Support);
            uses.require(Need::Godot);
            let class = match cx.atom_ty(*object) {
                Some(Ty::Object(class, _)) => *class,
                _ => return String::new(),
            };
            let object = cx.shared(class, atoms, site);
            let name = ["\"", &super::names::ident(method), "\")"].concat();
            ["Callable::from_object_method(&", &object, ", ", &name].concat()
        }
        Rvalue::EnumEqual(_, _) => [&read(0), " == ", &read(1)].concat(),
        Rvalue::Make(of, fields) => {
            let mut out = cx.names.structure_path(*of);
            out.push_str(" { ");
            for (at, field) in cx
                .names
                .fields_of(*of)
                .iter()
                .enumerate()
                .take(fields.len())
            {
                out.push_str(&cx.names.field(*of, *field));
                out.push_str(": ");
                out.push_str(&read(at));
                out.push_str(", ");
            }
            out.push('}');
            out
        }
        Rvalue::Field(of, field, _) => {
            let name = cx.names.field(*of, *field);
            let plain = cx
                .program
                .structure(*of)
                .and_then(|item| item.fields.iter().find(|held| held.id == *field))
                .is_some_and(|held| held.ty.is_plain());
            let whole = match atoms.first() {
                Some(Atom::Local(id)) => cx.local(*id),
                _ => read(0),
            };
            // What is lent is never taken: it is only borrowed here.
            let moved = match atoms.first() {
                Some(Atom::Local(id)) => !live.contains(id) && !cx.lent.contains(*id),
                _ => true,
            };
            if plain || moved {
                [&whole, ".", &name].concat()
            } else {
                [&whole, ".", &name, ".clone()"].concat()
            }
        }
        Rvalue::Member(class, field, _) => {
            let object = match cx.own(*class, atoms) {
                Some(own) => String::from(own),
                None => cx.object(*class, atoms, site),
            };
            let name = cx.names.member(*class, *field);
            let mut members = cx.program.classes.iter().flat_map(|held| &held.members);
            let plain = members.any(|held| held.id == *field && held.ty.is_plain());
            let copy = if plain { "" } else { ".clone()" };
            // The borrow ends before the object it is of goes (edition 2024).
            [
                "{ let object = ",
                &object,
                "; object.bind().",
                &name,
                copy,
                " }",
            ]
            .concat()
        }
        Rvalue::With(of, field, _, _) => {
            let name = cx.names.field(*of, *field);
            [
                "{ let mut whole = ",
                &read(0),
                "; whole.",
                &name,
                " = ",
                &read(1),
                "; whole }",
            ]
            .concat()
        }
    }
}
