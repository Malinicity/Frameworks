//! What a game that has ended printed, as much of it as is answered: the last
//! lines, the first ones before them, and how many there were, so that what was
//! left out is known and can be asked for.

use std::collections::VecDeque;
use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::path::Path;

/// The last lines answered when the request does not say how many.
pub(crate) const LAST: usize = 100;
/// The most first lines answered besides the last ones.
pub(crate) const FIRST: usize = 30;
/// The longest a line is answered, in characters.
const LONGEST: usize = 500;
/// The start of a line of what a run was asked to watch, as the game prints it.
pub(crate) const WATCHED: &str = "[watched] ";
/// The most such lines answered.
pub(super) const WATCHES: usize = 2000;

#[derive(Debug, Default, Eq, PartialEq)]
pub(crate) struct Printout {
    /// The first lines, none of which is among the last.
    pub(crate) first: Vec<String>,
    pub(crate) last: Vec<String>,
    /// Every line that was printed, what was watched aside.
    pub(crate) total: usize,
    /// What was watched, which is no part of the log, and how many lines of it
    /// there was no room for.
    pub(crate) watched: Vec<String>,
    pub(crate) unwatched: usize,
}

impl Printout {
    /// The lines that are in neither list.
    pub(crate) fn omitted(&self) -> usize {
        self.total
            .saturating_sub(self.first.len() + self.last.len())
    }
}

/// Every line of `from`, of which at most `most` last ones are kept, and at
/// most `watches` watched ones. A line of any length takes a bounded room.
fn lines(mut from: impl BufRead, most: usize, watches: usize) -> io::Result<Printout> {
    let mut held = Printout::default();
    let mut ring: VecDeque<Vec<u8>> = VecDeque::new();
    let mut line = Vec::new();
    let mut end = |line: &mut Vec<u8>, held: &mut Printout| {
        if let Some(seen) = line.strip_prefix(WATCHED.as_bytes()) {
            if held.watched.len() < watches {
                let seen = String::from_utf8_lossy(seen);
                held.watched.push(seen.trim_end_matches('\r').to_owned());
            } else {
                held.unwatched += 1;
            }
            line.clear();
            return;
        }
        held.total += 1;
        if ring.len() == most
            && let Some(earlier) = ring.pop_front()
            && held.first.len() < FIRST
        {
            held.first.push(cut(&earlier));
        }
        ring.push_back(std::mem::take(line));
    };
    loop {
        let read = from.fill_buf()?;
        if read.is_empty() {
            break;
        }
        let found = read.iter().position(|byte| *byte == b'\n');
        let part = found.map_or(read, |at| &read[..at]);
        // Four bytes are the longest a character is.
        let room = (LONGEST * 4).saturating_sub(line.len());
        line.extend_from_slice(&part[..part.len().min(room)]);
        let used = found.map_or(read.len(), |at| at + 1);
        from.consume(used);
        if found.is_some() {
            end(&mut line, &mut held);
        }
    }
    if !line.is_empty() {
        end(&mut line, &mut held);
    }
    held.last = ring.iter().map(|line| cut(line)).collect();
    Ok(held)
}

fn cut(line: &[u8]) -> String {
    let line = match line.strip_suffix(b"\r") {
        Some(shorter) => shorter,
        None => line,
    };
    let text = String::from_utf8_lossy(line);
    text.chars().take(LONGEST).collect()
}

/// What the log at `log` holds. A log that cannot be read is said to be so in
/// place of its lines.
pub(super) fn read(log: &Path, most: Option<usize>, watches: usize) -> Printout {
    let most = match most {
        Some(asked) => asked.max(1),
        None => LAST,
    };
    match File::open(log).and_then(|file| lines(BufReader::new(file), most, watches)) {
        Ok(held) => held,
        Err(error) => {
            let why = [
                "The log of the game could not be read: ",
                &error.to_string(),
            ];
            Printout {
                last: Vec::from([why.concat()]),
                ..Printout::default()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_left_out_is_counted_and_the_first_and_last_lines_are_kept() -> io::Result<()> {
        let line = |at: usize| ["line ", &at.to_string(), "\r\n"].concat();
        let printed: String = (0..500).map(line).collect();
        let held = lines(
            BufReader::with_capacity(7, printed.as_bytes()),
            100,
            WATCHES,
        )?;
        assert_eq!(held.total, 500);
        assert_eq!(held.first.len(), FIRST);
        assert_eq!(held.first.first().map(String::as_str), Some("line 0"));
        assert_eq!(held.last.first().map(String::as_str), Some("line 400"));
        assert_eq!(held.last.last().map(String::as_str), Some("line 499"));
        assert_eq!(held.omitted(), 500 - FIRST - 100);
        // All of it, and a last line that does not end.
        let held = lines("a\nb".as_bytes(), 100, WATCHES)?;
        assert_eq!((held.total, held.omitted()), (2, 0));
        assert_eq!(
            (held.first.len(), held.last),
            (0, vec!["a".into(), "b".into()])
        );
        let long = "x".repeat(10_000);
        let held = lines(BufReader::new(long.as_bytes()), 1, WATCHES)?;
        assert_eq!(held.last.first().map(String::len), Some(LONGEST));
        Ok(())
    }
}
