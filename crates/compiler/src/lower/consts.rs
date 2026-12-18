//! Literals of the document as constants of the program.

use super::doc::Doc;
use crate::ir::{Const, Qual};
use crate::refusal::Refusal;
use visual::graph::{Element, Key, Literal, SymbolId};

const fn element(of: Element) -> visual::graph::DataType {
    of.ty()
}

const fn key(of: Key) -> visual::graph::DataType {
    of.ty()
}

/// `value` as a constant. Every field of a structure is spelled out, taking
/// the declared default of the ones the literal leaves out, so the emitted
/// code never depends on how the document happens to store the value.
pub(super) fn constant(doc: &Doc<'_>, value: &Literal) -> Result<Const, Refusal> {
    constant_within(doc, value, doc.symbols().structures.len() + 8)
}

fn constant_within(doc: &Doc<'_>, value: &Literal, depth: usize) -> Result<Const, Refusal> {
    let Some(left) = depth.checked_sub(1) else {
        return Err(Refusal::internal("value nested deeper than its types"));
    };
    let inner = |value: &Literal| constant_within(doc, value, left);
    Ok(match value {
        Literal::Float(held) => Const::Float(held.get()),
        Literal::Integer(held) => Const::Int(*held),
        Literal::Boolean(held) => Const::Bool(*held),
        Literal::Text(held) => Const::Text(String::from(&**held)),
        Literal::Absent(_) => return Err(Refusal::internal("a value was never given")),
        Literal::Null(class) => Const::Null(doc.class(*class)),
        Literal::Case { of, case } => Const::Case(doc.qual(*of), *case),
        Literal::Record { of, fields } => record(doc, *of, fields, left)?,
        Literal::List { of, items } => {
            let items: Result<Vec<_>, _> = items.iter().map(inner).collect();
            Const::List(doc.ty(element(*of)), items?)
        }
        Literal::Set { of, items } => {
            let items: Result<Vec<_>, _> = items.iter().map(inner).collect();
            Const::Set(doc.ty(key(*of)), items?)
        }
        Literal::Map {
            key: by,
            of,
            entries,
        } => {
            let mut held = Vec::new();
            for (at, entry) in entries {
                held.push((inner(at)?, inner(entry)?));
            }
            Const::Map(doc.ty(key(*by)), doc.ty(element(*of)), held)
        }
    })
}

fn record(
    doc: &Doc<'_>,
    of: SymbolId,
    given: &[(SymbolId, Literal)],
    depth: usize,
) -> Result<Const, Refusal> {
    let structure = doc.symbols().structure(of);
    let structure = structure.ok_or(Refusal::internal("a record of an unknown structure"))?;
    let mut fields = Vec::new();
    for field in &structure.fields {
        let held = given.iter().find(|(id, _)| *id == field.id);
        let value = match held {
            Some((_, value)) => value,
            None => &field.default,
        };
        fields.push(constant_within(doc, value, depth)?);
    }
    Ok(Const::Record(
        Qual {
            document: doc.key,
            id: of,
        },
        fields,
    ))
}
