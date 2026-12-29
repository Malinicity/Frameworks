//! Literals of the document as constants of the program.

use super::doc::Doc;
use crate::ir::Const;
use crate::refusal::Refusal;
use visual::graph::{DataType, Element, Key, Literal, SymbolId};

const fn element(of: Element) -> DataType {
    of.ty()
}

const fn key(of: Key) -> DataType {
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
        Literal::Null(class) => Const::Null(doc.class(*class), doc.symbols().holding(*class)),
        Literal::Released(class) => Const::Released(doc.class(*class)),
        Literal::Stored { of, uid, path } => Const::Stored {
            of: doc.class(*of),
            uid: String::from(&**uid),
            path: String::from(&**path),
        },
        Literal::Builtin(of, parts) => Const::Builtin(*of, parts.clone()),
        Literal::Case { of, case } => Const::Case(doc.qual(*of), doc.part(*case)),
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
    Ok(Const::Record(doc.qual(of), fields))
}

/// What a lookup or a read that finds nothing gives: every field at its
/// default, and where it declares none, the first case of its enumeration or
/// no object.
pub(super) fn unfound(doc: &Doc<'_>, value: &Literal) -> Literal {
    match value {
        Literal::Absent(DataType::Object(of)) => Literal::Null(*of),
        Literal::Absent(DataType::Enum(of)) => {
            let held = doc.symbols().enumeration(*of);
            let first = held.and_then(|held| held.cases.first());
            first.map_or_else(
                || value.clone(),
                |case| Literal::Case {
                    of: *of,
                    case: case.id,
                },
            )
        }
        Literal::Record { of, fields } => {
            let Some(held) = doc.symbols().structure(*of) else {
                return value.clone();
            };
            // A record lists the fields that differ from their defaults.
            let mut said: Vec<_> = held
                .fields
                .iter()
                .filter_map(|field| {
                    let given = fields.iter().find(|(id, _)| *id == field.id);
                    let stored = given.map_or(&field.default, |(_, held)| held);
                    let whole = unfound(doc, stored);
                    (whole != field.default).then_some((field.id, whole))
                })
                .collect();
            said.sort_by_key(|(id, _)| *id);
            Literal::Record {
                of: *of,
                fields: said.into(),
            }
        }
        _ => value.clone(),
    }
}
