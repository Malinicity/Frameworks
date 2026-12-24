//! Where in the generated text the sites are.

use super::Generated;
use crate::origin::{Continued, Origin, ReceiverRole, SiteId, Span};

/// A wait and what continues it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Resumption<'g> {
    /// The line that arms the wait, whose site is the wait's.
    pub wait: Position<'g>,
    /// The first line of its continuation.
    pub resume: Position<'g>,
    /// The last line of it.
    pub end: Position<'g>,
}

/// One span as a line of a generated file.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Position<'g> {
    /// The generated file, as the compiler names it.
    pub file: &'g str,
    pub line: u32,
    pub site: SiteId,
    /// What the frame at this line keeps of the instance it runs for.
    pub role: ReceiverRole,
    /// Whether execution can be stopped here: a line of a function body.
    pub stop: bool,
    /// Which emission of its statement this is, within its file.
    pub occurrence: u32,
}

/// The byte at which each line of `text` begins.
fn line_starts(text: &str) -> Vec<usize> {
    let after = text.match_indices('\n').map(|(at, _)| at + 1);
    std::iter::once(0).chain(after).collect()
}

/// The 1-based line of the text `[start, end)`, when it is a part of `text`.
fn line_for(text: &str, starts: &[usize], span: &Span) -> Option<u32> {
    let start = usize::try_from(span.start).ok()?;
    let end = usize::try_from(span.end).ok()?;
    if start >= end || text.get(start..end).is_none() {
        return None;
    }
    u32::try_from(starts.partition_point(|held| *held <= start)).ok()
}

impl Generated {
    /// Every span of the map, in the order they were written, each with its
    /// line. Each file is read once however many spans it holds.
    pub fn positions(&self) -> Vec<Position<'_>> {
        let starts = self.starts();
        let held = |span: &Span| self.position(&starts, span);
        self.map.spans.iter().filter_map(held).collect()
    }

    /// The line that arms each wait with the first line of what continues it:
    /// where a step over the wait ends.
    pub fn continuations(&self) -> Vec<Resumption<'_>> {
        let starts = self.starts();
        let held = |held: &Continued| {
            Some(Resumption {
                wait: self.position(&starts, &held.wait)?,
                resume: self.position(&starts, &held.resume)?,
                end: self.position(&starts, &held.end)?,
            })
        };
        self.map.continued.iter().filter_map(held).collect()
    }

    fn starts(&self) -> Vec<Vec<usize>> {
        let files = self.files.iter();
        files.map(|file| line_starts(&file.text)).collect()
    }

    fn position(&self, starts: &[Vec<usize>], span: &Span) -> Option<Position<'_>> {
        let at = usize::try_from(span.file).ok()?;
        let file = self.files.get(at)?;
        Some(Position {
            file: &file.path,
            line: line_for(&file.text, starts.get(at)?, span)?,
            site: span.site,
            role: span.role,
            stop: span.stop,
            occurrence: span.occurrence,
        })
    }

    /// The origin of what rustc points at: byte `offset` of the generated
    /// file `path`, in either path spelling. `None` when the text there was
    /// not produced by a node (the fixed support code).
    pub fn origin_at(&self, path: &str, offset: u32) -> Option<&Origin> {
        let same = |held: &str| held.replace('\\', "/") == path.replace('\\', "/");
        let file = self.files.iter().position(|item| same(&item.path))?;
        let site = self.map.at(crate::origin::number(file), offset)?;
        self.map.origin(site.number())
    }

    /// Where the text a site produced begins: the generated file and its
    /// 1-based line. The first text of the site wins.
    pub fn position_of(&self, site: u32) -> Option<(&str, u32)> {
        let mut held = self.positions();
        held.retain(|position| position.site.number() == site);
        let first = held.into_iter().min_by_key(|held| (held.file, held.line))?;
        Some((first.file, first.line))
    }
}

#[cfg(test)]
mod tests {
    use super::{line_for, line_starts};
    use crate::origin::{Map, ReceiverRole, SiteId, Span};

    fn span(start: u32, end: u32) -> Span {
        Span {
            file: 0,
            start,
            end,
            site: SiteId(1),
            role: ReceiverRole::Free,
            stop: true,
            occurrence: 0,
        }
    }

    #[test]
    fn a_span_is_on_the_line_it_begins_and_does_not_hold_its_end() {
        // "é" is two bytes: the second line begins at byte 5.
        let text = "aé;\n second\n";
        let starts = line_starts(text);
        assert_eq!(line_for(text, &starts, &span(0, 4)), Some(1));
        assert_eq!(line_for(text, &starts, &span(4, 5)), Some(1));
        assert_eq!(line_for(text, &starts, &span(5, 12)), Some(2));
        // Inside a character, past the text, and empty.
        assert_eq!(line_for(text, &starts, &span(2, 4)), None);
        assert_eq!(line_for(text, &starts, &span(5, 99)), None);
        assert_eq!(line_for(text, &starts, &span(5, 5)), None);

        let map = Map {
            spans: vec![span(0, 4)],
            ..Map::default()
        };
        assert_eq!(map.at(0, 3), Some(SiteId(1)));
        assert_eq!(map.at(0, 4), None);
        assert_eq!(map.at(1, 0), None);
    }
}
