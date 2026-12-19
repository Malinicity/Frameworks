//! The words of the operations on collections and texts, of the nodes that go
//! over a list, of those that take several values and
//! of a reference to a function or a request for one.

use super::super::Dialect;
use super::super::values::{read_type, write_type};
use super::{canonical, name};
use crate::graph::{Audience, DataType, Element, Gather, Kind, Operation, Several, SymbolId};

pub(super) const OPERATIONS: [(Operation, &str); 37] = [
    (Operation::Length, "length:"),
    (Operation::Get, "element:"),
    (Operation::Replace, "replace:"),
    (Operation::Insert, "insert:"),
    (Operation::Append, "append:"),
    (Operation::Remove, "remove:"),
    (Operation::Contains, "contains:"),
    (Operation::Union, "union:"),
    (Operation::Intersection, "intersection:"),
    (Operation::Difference, "difference:"),
    (Operation::Items, "items:"),
    (Operation::Keys, "keys:"),
    (Operation::Values, "values:"),
    (Operation::First, "first:"),
    (Operation::Last, "last:"),
    (Operation::Find, "find:"),
    (Operation::Reverse, "reverse:"),
    (Operation::Slice, "slice:"),
    (Operation::Concatenate, "concatenate:"),
    (Operation::Sort, "sort:"),
    (Operation::Shuffle, "shuffle:"),
    (Operation::Join, "join:"),
    (Operation::Split, "split:"),
    (Operation::Substitute, "substitute:"),
    (Operation::Upper, "upper:"),
    (Operation::Lower, "lower:"),
    (Operation::Trim, "trim:"),
    (Operation::PadStart, "pad-start:"),
    (Operation::PadEnd, "pad-end:"),
    (Operation::StartsWith, "starts-with:"),
    (Operation::EndsWith, "ends-with:"),
    (Operation::Fill, "fill:"),
    (Operation::ToInteger, "to-integer:"),
    (Operation::ToFloat, "to-float:"),
    (Operation::ToName, "to-name:"),
    (Operation::ToPath, "to-path:"),
    (Operation::Show, "show:"),
];

const GATHERS: [(Gather, &str); 6] = [
    (Gather::Map, "map-with="),
    (Gather::Filter, "filter-with="),
    (Gather::Reduce, "reduce-with="),
    (Gather::Any, "any-of="),
    (Gather::All, "all-of="),
    (Gather::Sort, "sort-by="),
];

const AUDIENCES: [(Audience, &str); 2] = [
    (Audience::Everyone, "ask-all="),
    (Audience::One, "ask-one="),
];

const REFERENCE: &str = "reference=";
const LIST: &str = "list-of:";
const TEXT: &str = "text-of:";

fn count(digits: &str) -> Option<u8> {
    u8::try_from(canonical(digits)?).ok()
}

pub(super) fn read(word: &str, dialect: Dialect) -> Option<Kind> {
    let function = |digits| canonical(digits).map(SymbolId::new);
    let gather = GATHERS.iter().find_map(|(gather, prefix)| {
        let id = function(word.strip_prefix(prefix)?)?;
        Some(Kind::Gather(*gather, id))
    });
    let sent = AUDIENCES.iter().find_map(|(to, prefix)| {
        let id = function(word.strip_prefix(prefix)?)?;
        Some(Kind::Send(*to, id))
    });
    if gather.is_some() || sent.is_some() {
        return gather.or(sent);
    }
    if let Some(digits) = word.strip_prefix(REFERENCE) {
        return Some(Kind::Reference(function(digits)?));
    }
    let several = if let Some(digits) = word.strip_prefix(TEXT) {
        Several::Text(count(digits)?)
    } else {
        let (digits, ty) = word.strip_prefix(LIST)?.split_once(':')?;
        let of: Option<Element> = Element::of(read_type(ty, dialect)?);
        Several::List(of?, count(digits)?)
    };
    let several = several.counting(several.count())?;
    Some(Kind::Several(several))
}

/// Append the word of `kind`. False if it is none of these.
pub(super) fn write(kind: Kind, out: &mut String) -> bool {
    match kind {
        Kind::Gather(gather, id) => {
            out.push_str(name(&GATHERS, gather).map_or("", |word| word));
            out.push_str(&id.number().to_string());
        }
        Kind::Send(to, id) => {
            out.push_str(name(&AUDIENCES, to).map_or("", |word| word));
            out.push_str(&id.number().to_string());
        }
        Kind::Reference(id) => {
            out.push_str(REFERENCE);
            out.push_str(&id.number().to_string());
        }
        Kind::Several(Several::Text(count)) => {
            out.push_str(TEXT);
            out.push_str(&count.to_string());
        }
        Kind::Several(Several::List(of, count)) => {
            out.push_str(LIST);
            out.push_str(&count.to_string());
            out.push(':');
            let ty: DataType = of.ty();
            write_type(ty, out);
        }
        _ => return false,
    }
    true
}
