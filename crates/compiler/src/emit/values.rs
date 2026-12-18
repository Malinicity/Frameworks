//! What an assignment computes, as Rust.

use super::imports::{Imports, Need};
use super::stmt::Cx;
use super::ty;
use crate::ir::{Atom, Rvalue};
use crate::live::Set;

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
    let read = |at: usize| cx.read(atoms, at, live);
    match value {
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
        | Rvalue::Float(..)
        | Rvalue::DivideOr(..)
        | Rvalue::ToFloat(_)
        | Rvalue::ToInt(..)
        | Rvalue::Not(_)
        | Rvalue::Compare(..) => String::new(),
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
            let moved = match atoms.first() {
                Some(Atom::Local(id)) => !live.contains(id),
                _ => true,
            };
            if plain || moved {
                [&whole, ".", &name].concat()
            } else {
                [&whole, ".", &name, ".clone()"].concat()
            }
        }
        Rvalue::Member(class, field, _) => {
            let object = [
                "support::resolve::<",
                &cx.names.class_path(*class),
                ">(",
                &read(0),
                ", ",
                &site.to_string(),
                ")?",
            ]
            .concat();
            let name = cx.names.member(*class, *field);
            [
                "{ let object = ",
                &object,
                "; let value = object.bind().",
                &name,
                ".clone(); value }",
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
