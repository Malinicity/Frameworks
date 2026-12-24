//! Reads the JSON that `cargo metadata` writes. Only what the gates read is
//! kept; the runner takes no dependency for it.

use crate::process::failure;
use std::io;
use std::iter::Peekable;
use std::str::Chars;

pub enum Json {
    Text(String),
    List(Vec<Json>),
    Object(Vec<(String, Json)>),
    /// A number, `true`, `false` or `null`.
    Other,
}

impl Json {
    pub fn parse(text: &str) -> io::Result<Self> {
        let mut input = text.chars().peekable();
        let value = value(&mut input)?;
        match next(&mut input) {
            None => Ok(value),
            Some(_) => Err(malformed()),
        }
    }

    pub fn get(&self, key: &str) -> Option<&Json> {
        let Self::Object(entries) = self else {
            return None;
        };
        entries
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value)
    }

    pub fn text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            _ => None,
        }
    }

    /// The items of a list; nothing for any other value.
    pub fn items(&self) -> &[Json] {
        match self {
            Self::List(items) => items,
            _ => &[],
        }
    }
}

fn malformed() -> io::Error {
    failure("cargo metadata wrote malformed JSON")
}

/// The next character that is not blank.
fn next(input: &mut Peekable<Chars>) -> Option<char> {
    input.find(|held| !held.is_whitespace())
}

/// Whether the next character closes a container, which is then consumed.
fn closes(input: &mut Peekable<Chars>, end: char) -> bool {
    while input.next_if(|held| held.is_whitespace()).is_some() {}
    input.next_if_eq(&end).is_some()
}

fn value(input: &mut Peekable<Chars>) -> io::Result<Json> {
    match next(input).ok_or_else(malformed)? {
        '"' => Ok(Json::Text(string(input)?)),
        '[' => {
            let mut items = Vec::new();
            if closes(input, ']') {
                return Ok(Json::List(items));
            }
            loop {
                items.push(value(input)?);
                match next(input) {
                    Some(',') => (),
                    Some(']') => return Ok(Json::List(items)),
                    _ => return Err(malformed()),
                }
            }
        }
        '{' => {
            let mut entries = Vec::new();
            if closes(input, '}') {
                return Ok(Json::Object(entries));
            }
            loop {
                if next(input) != Some('"') {
                    return Err(malformed());
                }
                let key = string(input)?;
                if next(input) != Some(':') {
                    return Err(malformed());
                }
                entries.push((key, value(input)?));
                match next(input) {
                    Some(',') => (),
                    Some('}') => return Ok(Json::Object(entries)),
                    _ => return Err(malformed()),
                }
            }
        }
        held if held.is_ascii_alphanumeric() || held == '-' => {
            while input
                .next_if(|held| held.is_ascii_alphanumeric() || "+-.".contains(*held))
                .is_some()
            {}
            Ok(Json::Other)
        }
        _ => Err(malformed()),
    }
}

/// What follows an opening quote, up to the closing one.
fn string(input: &mut Peekable<Chars>) -> io::Result<String> {
    let mut text = String::new();
    loop {
        match input.next().ok_or_else(malformed)? {
            '"' => return Ok(text),
            '\\' => text.push(escape(input)?),
            held => text.push(held),
        }
    }
}

fn escape(input: &mut Peekable<Chars>) -> io::Result<char> {
    Ok(match input.next().ok_or_else(malformed)? {
        'b' => '\u{8}',
        'f' => '\u{c}',
        'n' => '\n',
        'r' => '\r',
        't' => '\t',
        'u' => {
            let mut code = 0;
            for _ in 0..4 {
                let digit = input.next().and_then(|held| held.to_digit(16));
                code = code * 16 + digit.ok_or_else(malformed)?;
            }
            // Half of a surrogate pair is in no name or path that is read.
            match char::from_u32(code) {
                Some(held) => held,
                None => char::REPLACEMENT_CHARACTER,
            }
        }
        held @ ('"' | '\\' | '/') => held,
        _ => return Err(malformed()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_nested_values_and_refuses_broken_ones() -> io::Result<()> {
        let held = Json::parse(r#"{"a":[{"b":"c\\d\u0041"},null,-1.5e+2,true],"e":{}}"#)?;
        let first = held.get("a").and_then(|a| a.items().first());
        let text = first.and_then(|a| a.get("b")).and_then(Json::text);
        assert_eq!(text, Some("c\\dA"));
        assert_eq!(held.get("a").map(|a| a.items().len()), Some(4));
        for broken in ["{", "[1,]", "{\"a\" 1}", "\"open", "{} {}"] {
            assert!(Json::parse(broken).is_err(), "{broken}");
        }
        Ok(())
    }
}
