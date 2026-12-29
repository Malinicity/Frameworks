//! The template a translation is asked for, and the segments of the words a translator
//! wrote. What a mark is, `marks` says.

use crate::ids::VarId;
use crate::marks::{self, Mark};
use crate::prompt::Segment;

/// One part of a translated line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Piece<'a> {
    Text(&'a str),
    /// A variable, pause, speed, effect or glossary mark.
    Mark(Segment),
}

/// The line as its template writes it: the words, with each mark as it is written in the
/// document. The key mark is not part of it.
#[must_use]
pub fn template(segments: &[Segment]) -> String {
    let mut out = String::new();
    for segment in segments {
        let mark = match *segment {
            Segment::Plain(text) => {
                out.push_str(text);
                continue;
            }
            Segment::Key(_) => continue,
            Segment::Variable(VarId::Session(number)) => Mark::Session(number),
            Segment::Variable(VarId::Persistent(number)) => Mark::Kept(number),
            Segment::Pause(seconds) => Mark::Pause(seconds),
            Segment::Speed(rate) => Mark::Speed(rate),
            Segment::Effect(number) => Mark::Effect(number),
            Segment::Glossary(number) => Mark::Glossary(number),
        };
        marks::write(&mut out, mark);
    }
    out
}

/// The words and marks of a translated line, in order. What is between braces and is no
/// mark stays as written, and so does a key mark: a translation does not name itself.
#[must_use]
pub fn pieces(text: &str) -> Vec<Piece<'_>> {
    let mut found = Vec::new();
    let mut from = 0;
    let shown = |mark| !matches!(mark, Mark::Key(_));
    while let Some((open, end, mark)) = marks::find(text, from, shown) {
        if let Some(before) = text.get(from..open).filter(|held| !held.is_empty()) {
            found.push(Piece::Text(before));
        }
        found.extend(segment(mark).map(Piece::Mark));
        from = end;
    }
    if let Some(rest) = text.get(from..).filter(|held| !held.is_empty()) {
        found.push(Piece::Text(rest));
    }
    found
}

/// The segment of a mark that is shown; a name is none.
fn segment(mark: Mark<'_>) -> Option<Segment> {
    Some(match mark {
        Mark::Key(_) => return None,
        Mark::Session(number) => Segment::Variable(VarId::Session(number)),
        Mark::Kept(number) => Segment::Variable(VarId::Persistent(number)),
        Mark::Pause(seconds) => Segment::Pause(seconds),
        Mark::Speed(rate) => Segment::Speed(rate),
        Mark::Effect(number) => Segment::Effect(number),
        Mark::Glossary(number) => Segment::Glossary(number),
    })
}
