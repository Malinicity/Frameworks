//! Marks left in written text around what is written for a rule, a task or a
//! query test, and taken out again with where each of those lines is. A name
//! of the author is written escaped, so it never holds one.

use crate::origin::PartKind;
use std::ops::Range;

const OPEN: char = '\u{1}';
const CLOSE: char = '\u{2}';
/// Each number is written as one character, clear of the two marks.
const BASE: u32 = 0x100;

/// One line written for a part: its kind, which written state has it, or none
/// for a query, and its place among those of its kind there.
pub(super) struct Line {
    pub(super) at: Range<usize>,
    pub(super) kind: PartKind,
    pub(super) owner: usize,
    pub(super) place: usize,
}

/// `written`, as what is written for a part.
pub(super) fn part(kind: PartKind, owner: usize, place: usize, written: &str) -> String {
    let number = |held: usize| {
        let held = u32::try_from(held).ok()?.checked_add(BASE)?;
        char::from_u32(held)
    };
    let (Some(owner), Some(place)) = (number(owner), number(place)) else {
        return written.to_owned();
    };
    let kind = match kind {
        PartKind::Rule => 'r',
        PartKind::Task => 't',
        PartKind::Test => 'q',
    };
    let mut out = String::from(OPEN);
    out.extend([kind, owner, place]);
    out.push_str(written);
    out.push(CLOSE);
    out
}

/// The text without its marks, and every line of every part in it.
pub(super) fn cut(marked: &str) -> (String, Vec<Line>) {
    let mut out = String::with_capacity(marked.len());
    let mut lines = Vec::new();
    let mut pieces = marked.split(OPEN);
    out.extend(pieces.next());
    for piece in pieces {
        let mut head = piece.chars();
        let kind = match head.next() {
            Some('r') => Some(PartKind::Rule),
            Some('t') => Some(PartKind::Task),
            Some('q') => Some(PartKind::Test),
            _ => None,
        };
        let mut number = || {
            let held = u32::from(head.next()?).checked_sub(BASE)?;
            usize::try_from(held).ok()
        };
        let (owner, place) = (number(), number());
        let rest = head.as_str();
        let (held, after) = match rest.split_once(CLOSE) {
            Some(split) => split,
            None => (rest, ""),
        };
        if let (Some(kind), Some(owner), Some(place)) = (kind, owner, place) {
            let mut start = out.len();
            for line in held.split_inclusive('\n') {
                let body = line.trim();
                if !body.is_empty() {
                    let from = start + line.len() - line.trim_start().len();
                    lines.push(Line {
                        at: from..from + body.len(),
                        kind,
                        owner,
                        place,
                    });
                }
                start += line.len();
            }
        }
        out.push_str(held);
        out.push_str(after);
    }
    (out, lines)
}
