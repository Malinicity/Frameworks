//! The cells of `crate::data` whose field names rows of a table: they are typed
//! by the variants of its rows.

use super::names::Names;
use super::words::{HIDDEN, apart, raw, snake, variant};
use crate::ir::{Const, Declared, Ty};

/// The path of the module of `table` in `crate::data`.
pub(super) fn module(table: &Declared) -> String {
    let name = raw(apart(snake(&table.name), &HIDDEN));
    ["crate::data::", &name].concat()
}

/// The type of a linked field of type `ty`, a text or a list or set of texts,
/// whose rows are those of `table`.
pub(super) fn ty(ty: &Ty, table: &Declared) -> String {
    let row = [&module(table), "::Row"].concat();
    let open = match ty {
        Ty::List(_) => "Vec<",
        Ty::Set(_) => "crate::collections::OrderedSet<",
        _ => "Option<",
    };
    [open, &row, ">"].concat()
}

/// The value of a linked cell whose rows are those of `table`. The build refuses
/// a name that no row has, so what is left unnamed is the empty text.
pub(super) fn value(names: &Names<'_>, value: &Const, table: &Declared) -> String {
    let row = |name: &str| [&module(table), "::Row::", &variant(name)].concat();
    let listed = |items: &[Const]| {
        let named = items.iter().filter_map(|item| match item {
            Const::Text(name) => Some(row(name)),
            _ => None,
        });
        ["vec![", &named.collect::<Vec<_>>().join(", "), "]"].concat()
    };
    match value {
        Const::Text(name) if name.is_empty() => String::from("None"),
        Const::Text(name) => ["Some(", &row(name), ")"].concat(),
        Const::List(_, items) => listed(items),
        Const::Set(_, items) => [
            "crate::collections::OrderedSet::from_items(",
            &listed(items),
            ")",
        ]
        .concat(),
        other => super::ty::constant(names, other),
    }
}
