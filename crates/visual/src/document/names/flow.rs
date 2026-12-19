//! The words of the nodes that decide which way execution goes.

use super::super::Dialect;
use super::super::values::{read_type, write_type};
use super::canonical;
use crate::graph::{Flow, Kind};

const SEQUENCE: &str = "sequence:";
const EACH: &str = "for-each:";
const MATCH: &str = "match:";
const MULTI: &str = "multi-gate:";

const PLAIN: [(Flow, &str); 11] = [
    (Flow::For, "for"),
    (Flow::While, "while"),
    (Flow::Assert, "assert"),
    (Flow::Fail, "fail"),
    (Flow::Gate(true), "gate:open"),
    (Flow::Gate(false), "gate:closed"),
    (Flow::Once(false), "do-once"),
    (Flow::Once(true), "do-once:closed"),
    (Flow::Times, "do-n"),
    (Flow::Flip, "flip-flop"),
    (Flow::Retrigger, "retriggerable-delay"),
];

fn count(digits: &str) -> Option<u8> {
    u8::try_from(canonical(digits)?).ok()
}

/// The node a word names, as far as the dialect of its document reaches.
pub(super) fn read(word: &str, dialect: Dialect) -> Option<Kind> {
    let found = if let Some(found) = super::value(&PLAIN, word) {
        found
    } else if let Some(digits) = word.strip_prefix(SEQUENCE) {
        Flow::Sequence(count(digits)?)
    } else if let Some(digits) = word.strip_prefix(MULTI) {
        Flow::Multi(count(digits)?)
    } else if let Some(ty) = word.strip_prefix(EACH) {
        Flow::Each(read_type(ty, dialect)?)
    } else {
        let (digits, ty) = word.strip_prefix(MATCH)?.split_once(':')?;
        Flow::Match(read_type(ty, dialect)?, count(digits)?)
    };
    found.is_valid().then_some(Kind::Flow(found))
}

pub(super) fn write(flow: Flow, out: &mut String) {
    match flow {
        Flow::Sequence(count) => {
            out.push_str(SEQUENCE);
            out.push_str(&count.to_string());
        }
        Flow::Multi(count) => {
            out.push_str(MULTI);
            out.push_str(&count.to_string());
        }
        Flow::Each(ty) => {
            out.push_str(EACH);
            write_type(ty, out);
        }
        Flow::Match(ty, count) => {
            out.push_str(MATCH);
            out.push_str(&count.to_string());
            out.push(':');
            write_type(ty, out);
        }
        other => {
            let word = super::name(&PLAIN, other);
            out.push_str(word.map_or("", |word| word));
        }
    }
}
