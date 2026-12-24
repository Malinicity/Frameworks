//! Operations on collections and texts as Rust.

use super::imports::Need;
use super::stmt::Cx;
use super::ty;
use super::writer::Writer;
use crate::ir::{Atom, Const, LocalId, Ty};
use crate::live::Set;
use crate::origin::SiteId;
use visual::graph::Operation;

/// How an operation is handed one of its operands.
#[derive(Clone, Copy)]
enum Hand {
    Seen,
    Owned,
}

use Hand::{Owned, Seen};

/// What the function that does an operation gives back.
#[derive(Clone, Copy)]
enum Gives {
    Value,
    /// The value, when there is one.
    Maybe,
    /// The value and whether it is one.
    Pair,
}

/// The function that does `op`, how it takes its operands and what it gives.
fn called(op: Operation, on_text: bool) -> (&'static str, [Hand; 3], Gives) {
    use Gives::{Maybe, Pair, Value};
    let seen = [Seen; 3];
    let owned = [Owned; 3];
    match op {
        Operation::Length => ("length", seen, Value),
        Operation::Contains => ("contains", seen, Value),
        Operation::Get => ("get", seen, Maybe),
        Operation::First => ("first", seen, Maybe),
        Operation::Last => ("last", seen, Maybe),
        Operation::Find => ("find", seen, Pair),
        Operation::Append => ("append", owned, Value),
        Operation::Insert => ("insert", owned, Value),
        Operation::Items => ("items", owned, Value),
        Operation::Keys => ("keys", owned, Value),
        Operation::Values => ("values", owned, Value),
        Operation::Union => ("union", owned, Value),
        Operation::Intersection => ("intersection", owned, Value),
        Operation::Difference => ("difference", owned, Value),
        Operation::Replace => ("replace", owned, Pair),
        Operation::Remove => ("remove", owned, Pair),
        Operation::Reverse => ("reverse", if on_text { seen } else { owned }, Value),
        Operation::Sort => ("sort", owned, Value),
        Operation::Shuffle => ("shuffle", owned, Value),
        Operation::Slice => ("slice", [Seen, Owned, Owned], Value),
        Operation::Concatenate if on_text => ("concatenate", [Owned, Seen, Seen], Value),
        Operation::Concatenate => ("concatenate", owned, Value),
        Operation::Join => ("join", seen, Value),
        Operation::Split => ("split", seen, Value),
        Operation::Substitute => ("substitute", seen, Value),
        Operation::Upper => ("upper", seen, Value),
        Operation::Lower => ("lower", seen, Value),
        Operation::Trim => ("trim", seen, Value),
        Operation::PadStart => ("pad_start", [Seen, Owned, Seen], Value),
        Operation::PadEnd => ("pad_end", [Seen, Owned, Seen], Value),
        Operation::StartsWith => ("starts_with", seen, Value),
        Operation::EndsWith => ("ends_with", seen, Value),
        Operation::Fill => ("fill", seen, Value),
        Operation::ToInteger => ("to_integer", seen, Pair),
        Operation::ToFloat => ("to_float", seen, Pair),
        Operation::ToName => ("StringName::from", seen, Value),
        Operation::ToPath => ("NodePath::from", seen, Value),
        Operation::Show => ("support::show", seen, Value),
    }
}

/// The positions, among the `count` operands of `op`, that it only looks at.
pub(super) fn seen(op: Operation, on_text: bool, count: usize) -> Vec<usize> {
    let (_, hands, _) = called(op, on_text);
    let hands = hands.into_iter().take(count).enumerate();
    let seen = hands.filter(|(_, hand)| matches!(hand, Seen));
    seen.map(|(at, _)| at).collect()
}

/// The path of the function `verb`, which the module `w` writes may name.
fn path(w: &mut Writer, (op, collection): (Operation, &Ty), verb: &str) -> String {
    match op {
        Operation::ToName | Operation::ToPath => {
            w.require(Need::Godot);
            return String::from(verb);
        }
        Operation::Show => {
            w.require(Need::Support);
            return String::from(verb);
        }
        _ => {}
    }
    if *collection == Ty::Text || op == Operation::Join {
        return ["crate::texts::", verb].concat();
    }
    w.require(Need::Collections);
    let kind = match collection {
        Ty::List(_) => "list_",
        Ty::Set(_) => "set_",
        _ => "map_",
    };
    ["collections::", kind, verb].concat()
}

pub(super) fn collect(
    w: &mut Writer,
    cx: &Cx<'_>,
    (op, collection): (Operation, &Ty),
    (dsts, missing): (&[Option<LocalId>; 2], Option<&Const>),
    (atoms, live, site): (&[Atom], &Set, SiteId),
) {
    let [first, second] = dsts.map(|dst| cx.target(dst, live));
    if let Some(Atom::Local(id)) = atoms.first()
        && let Some(items) = cx.folded.get(id)
    {
        let value = if op == Operation::Length {
            let set = matches!(collection, Ty::Set(_));
            [&super::fold::length(items, set).to_string(), "_i64"].concat()
        } else {
            super::fold::contains(cx.names, items, &cx.borrow(atoms, 1))
        };
        w.site_line(site, &[&first, " = ", &value, ";"].concat());
        return;
    }
    let (verb, hands, gives) = called(op, *collection == Ty::Text);
    let hand = |(at, hand): (usize, Hand)| match hand {
        Seen => cx.borrow(atoms, at),
        Owned => cx.read(atoms, at, live),
    };
    let args = hands.into_iter().take(atoms.len()).enumerate().map(hand);
    let args: Vec<String> = args.collect();
    let path = path(w, (op, collection), verb);
    let call = [&path, "(", &args.join(", "), ")"].concat();
    let text = match gives {
        Gives::Value => [&first, " = ", &call, ";"].concat(),
        Gives::Pair => ["(", &first, ", ", &second, ") = ", &call, ";"].concat(),
        Gives::Maybe => {
            let default = missing.map_or_else(
                || String::from("Default::default()"),
                |value| ty::constant(cx.names, value),
            );
            let found = [&first, " = found; ", &second, " = true;"].concat();
            let none = [&first, " = ", &default, "; ", &second, " = false;"].concat();
            let arms = [
                " { Some(found) => { ",
                &found,
                " } None => { ",
                &none,
                " } }",
            ];
            ["match ", &call, &arms.concat()].concat()
        }
    };
    w.site_line(site, &text);
}
