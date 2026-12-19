//! The words of the nodes that work on a reference itself.

use super::canonical;
use crate::graph::{Kind, Refer, SymbolId};

const ITSELF: &str = "this:";
const VALID: &str = "valid:";
const IS: &str = "is:";
const CAST: &str = "cast:";

fn class(digits: &str) -> Option<SymbolId> {
    canonical(digits).map(SymbolId::new)
}

fn pair(digits: &str) -> Option<(SymbolId, SymbolId)> {
    let (of, to) = digits.split_once(':')?;
    Some((class(of)?, class(to)?))
}

pub(super) fn read(word: &str) -> Option<Kind> {
    let found = if let Some(rest) = word.strip_prefix(ITSELF) {
        Refer::Itself(class(rest)?)
    } else if let Some(rest) = word.strip_prefix(VALID) {
        Refer::Valid(class(rest)?)
    } else if let Some(rest) = word.strip_prefix(IS) {
        let (of, to) = pair(rest)?;
        Refer::Is(of, to)
    } else {
        let (of, to) = pair(word.strip_prefix(CAST)?)?;
        Refer::Cast(of, to)
    };
    Some(Kind::Refer(found))
}

pub(super) fn write(refer: Refer, out: &mut String) {
    out.push_str(match refer {
        Refer::Itself(_) => ITSELF,
        Refer::Valid(_) => VALID,
        Refer::Is(..) => IS,
        Refer::Cast(..) => CAST,
    });
    let (of, to) = refer.classes();
    out.push_str(&of.number().to_string());
    if let Some(to) = to {
        out.push(':');
        out.push_str(&to.number().to_string());
    }
}
