//! Line and word scanning with positions for error reporting.

use super::super::{FormatError, MAX_LINE, Problem};

pub(super) struct Lines<'a> {
    rest: std::str::Split<'a, char>,
    number: usize,
}

impl<'a> Lines<'a> {
    pub(super) fn over(text: &'a str) -> Self {
        Self {
            rest: text.split('\n'),
            number: 0,
        }
    }

    pub(super) const fn number(&self) -> usize {
        self.number
    }

    pub(super) fn next(&mut self) -> Result<Option<Line<'a>>, FormatError> {
        let Some(text) = self.rest.next() else {
            return Ok(None);
        };
        self.number += 1;
        if text.len() > MAX_LINE {
            return Err(FormatError::new(self.number, Problem::LineTooLong));
        }
        Ok(Some(Line {
            rest: text.strip_suffix('\r').map_or(text, |line| line),
            number: self.number,
        }))
    }

    pub(super) fn required(&mut self) -> Result<Line<'a>, FormatError> {
        match self.next()? {
            Some(line) if !line.is_done() => Ok(line),
            _ => Err(FormatError::new(self.number, Problem::Truncated)),
        }
    }
}

pub(super) struct Line<'a> {
    rest: &'a str,
    number: usize,
}

impl<'a> Line<'a> {
    pub(super) const fn rest(&self) -> &'a str {
        self.rest
    }

    pub(super) const fn number(&self) -> usize {
        self.number
    }

    pub(super) const fn fail(&self, problem: Problem) -> FormatError {
        FormatError::new(self.number, problem)
    }

    pub(super) fn is_done(&self) -> bool {
        self.rest.trim_start_matches(' ').is_empty()
    }

    pub(super) fn at_text(&self) -> bool {
        self.rest.trim_start_matches(' ').starts_with('"')
    }

    pub(super) fn word(&mut self) -> Result<&'a str, FormatError> {
        let text = self.rest.trim_start_matches(' ');
        let (word, rest) = match text.split_once(' ') {
            Some(parts) => parts,
            None => (text, ""),
        };
        if word.is_empty() {
            return Err(self.fail(Problem::Malformed));
        }
        self.rest = rest;
        Ok(word)
    }

    pub(super) fn keyword(&mut self, expected: &str) -> Result<(), FormatError> {
        if self.word()? == expected {
            Ok(())
        } else {
            Err(self.fail(Problem::Malformed))
        }
    }

    pub(super) fn parse<T: std::str::FromStr>(&mut self) -> Result<T, FormatError> {
        let number = self.number;
        self.word()?
            .parse()
            .map_err(|_| FormatError::new(number, Problem::Malformed))
    }

    pub(super) fn assignment<T: std::str::FromStr>(&mut self, key: &str) -> Result<T, FormatError> {
        let number = self.number;
        self.word()?
            .strip_prefix(key)
            .and_then(|value| value.parse().ok())
            .ok_or(FormatError::new(number, Problem::Malformed))
    }

    pub(super) fn text(&mut self) -> Result<String, FormatError> {
        let malformed = self.fail(Problem::Malformed);
        let text = self.rest.trim_start_matches(' ');
        let mut characters = text.strip_prefix('"').ok_or(malformed)?.chars();
        let mut value = String::new();
        loop {
            match characters.next().ok_or(malformed)? {
                '"' => break,
                '\\' => value.push(escape(&mut characters).ok_or(malformed)?),
                other => value.push(other),
            }
        }
        let rest = characters.as_str();
        if !rest.is_empty() && !rest.starts_with(' ') {
            return Err(malformed);
        }
        self.rest = rest;
        Ok(value)
    }

    pub(super) fn finish(&self) -> Result<(), FormatError> {
        if self.is_done() {
            Ok(())
        } else {
            Err(self.fail(Problem::Malformed))
        }
    }
}

fn escape(characters: &mut std::str::Chars<'_>) -> Option<char> {
    match characters.next()? {
        '"' => Some('"'),
        '\\' => Some('\\'),
        'n' => Some('\n'),
        'r' => Some('\r'),
        't' => Some('\t'),
        'u' => {
            if characters.next()? != '{' {
                return None;
            }
            let digits = characters.as_str();
            let end = digits.find('}').filter(|end| (1..=6).contains(end))?;
            let code = u32::from_str_radix(digits.get(..end)?, 16).ok()?;
            for _ in 0..=end {
                characters.next();
            }
            char::from_u32(code)
        }
        _ => None,
    }
}
