//! The written form of types and typed values.
//!
//! A type is one word: `f32`, `struct=4`, `list:string`, `map:string:enum=7`.
//! A value is written under a known type, so only a declaration's default and
//! a field inside a structure value state their type first. Primitive types
//! and values are written exactly as schema 3 wrote them.

use super::decode::Line;
use super::names::{TYPES, canonical, name, value};
use super::{FormatError, Problem};
use crate::graph::{DataType, Element, Key, Literal, MAX_DEPTH, MAX_VALUES, SymbolId};

pub(super) fn write_type(ty: DataType, out: &mut String) {
    let nominal = |prefix: &str, id: SymbolId, out: &mut String| {
        out.push_str(prefix);
        out.push_str(&id.number().to_string());
    };
    match ty {
        DataType::Struct(id) => nominal("struct=", id, out),
        DataType::Enum(id) => nominal("enum=", id, out),
        DataType::Object(id) => nominal("object=", id, out),
        DataType::List(of) => {
            out.push_str("list:");
            write_type(of.ty(), out);
        }
        DataType::Set(of) => {
            out.push_str("set:");
            write_type(of.ty(), out);
        }
        DataType::Map(key, of) => {
            out.push_str("map:");
            write_type(key.ty(), out);
            out.push(':');
            write_type(of.ty(), out);
        }
        primitive => out.extend(name(&TYPES, primitive)),
    }
}

/// The type a word names, if it names one.
pub(super) fn read_type(word: &str) -> Option<DataType> {
    if let Some(rest) = word.strip_prefix("list:") {
        return Some(DataType::List(Element::of(single(rest)?)?));
    }
    if let Some(rest) = word.strip_prefix("set:") {
        return Some(DataType::Set(Key::of(single(rest)?)?));
    }
    if let Some(rest) = word.strip_prefix("map:") {
        let (key, of) = rest.split_once(':')?;
        return Some(DataType::Map(
            Key::of(single(key)?)?,
            Element::of(single(of)?)?,
        ));
    }
    single(word)
}

/// A type that is not a collection.
fn single(word: &str) -> Option<DataType> {
    if let Some(found) = value(&TYPES, word) {
        return Some(found);
    }
    let id = |prefix: &str| Some(SymbolId::new(canonical(word.strip_prefix(prefix)?)?));
    if let Some(id) = id("struct=") {
        Some(DataType::Struct(id))
    } else if let Some(id) = id("enum=") {
        Some(DataType::Enum(id))
    } else {
        id("object=").map(DataType::Object)
    }
}

pub(super) fn quote(text: &str, out: &mut String) {
    out.push('"');
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other if other.is_control() => {
                out.push_str("\\u{");
                out.extend(other.escape_unicode().skip(3));
            }
            other => out.push(other),
        }
    }
    out.push('"');
}

/// Append `held` as it is written where its type is already known.
pub(super) fn write_body(held: &Literal, out: &mut String) {
    match held {
        Literal::Text(text) => quote(text, out),
        Literal::Float(_) | Literal::Integer(_) | Literal::Boolean(_) => out.push_str(&held.text()),
        Literal::Absent(_) => out.push_str("none"),
        Literal::Null(_) => out.push_str("null"),
        Literal::Case { case, .. } => {
            out.push('@');
            out.push_str(&case.number().to_string());
        }
        Literal::Record { fields, .. } => {
            out.push('{');
            for (field, inner) in fields {
                out.push(' ');
                out.push_str(&field.number().to_string());
                out.push(' ');
                write_typed(inner, out);
            }
            out.push_str(" }");
        }
        Literal::List { items, .. } | Literal::Set { items, .. } => {
            out.push('[');
            for item in items {
                out.push(' ');
                write_body(item, out);
            }
            out.push_str(" ]");
        }
        Literal::Map { entries, .. } => {
            out.push('[');
            for (key, inner) in entries {
                out.push(' ');
                write_body(key, out);
                out.push(' ');
                write_body(inner, out);
            }
            out.push_str(" ]");
        }
    }
}

/// Append the type of `held` and then its value.
pub(super) fn write_typed(held: &Literal, out: &mut String) {
    write_type(held.data_type(), out);
    out.push(' ');
    write_body(held, out);
}

/// Read a value written after its type. `extended` admits the types schema 4
/// introduced.
pub(super) fn read_typed(line: &mut Line<'_>, extended: bool) -> Result<Literal, FormatError> {
    let ty = read_type(line.word()?)
        .filter(|ty| extended || ty.is_primitive())
        .ok_or(line.fail(Problem::UnknownName))?;
    read_body(line, ty, extended)
}

/// Read a value of `ty`.
pub(super) fn read_body(
    line: &mut Line<'_>,
    ty: DataType,
    extended: bool,
) -> Result<Literal, FormatError> {
    let mut left = MAX_VALUES;
    let first = next(line)?;
    let reader = Reader { extended };
    reader.body(line, ty, first, MAX_DEPTH, &mut left)
}

enum Token<'a> {
    Word(&'a str),
    Text(String),
}

fn next<'a>(line: &mut Line<'a>) -> Result<Token<'a>, FormatError> {
    if line.at_text() {
        line.text().map(Token::Text)
    } else {
        line.word().map(Token::Word)
    }
}

struct Reader {
    extended: bool,
}

impl Reader {
    fn body(
        &self,
        line: &mut Line<'_>,
        ty: DataType,
        first: Token<'_>,
        depth: usize,
        left: &mut usize,
    ) -> Result<Literal, FormatError> {
        let malformed = line.fail(Problem::Malformed);
        *left = left.checked_sub(1).ok_or(malformed)?;
        let word = match (first, ty) {
            (Token::Text(text), DataType::Text) => {
                return Literal::parse(ty, &text).map_err(|_| malformed);
            }
            (Token::Word("none"), DataType::Text) if self.extended => {
                return Ok(Literal::Absent(ty));
            }
            (Token::Text(_), _) | (Token::Word(_), DataType::Text) => return Err(malformed),
            (Token::Word(word), _) => word,
        };
        if word == "none" && self.extended {
            return Ok(Literal::Absent(ty));
        }
        let inner = depth.checked_sub(1).ok_or(malformed);
        match ty {
            DataType::Float | DataType::Integer | DataType::Boolean | DataType::Text => {
                Literal::parse(ty, word).map_err(|_| malformed)
            }
            DataType::Object(class) if word == "null" => Ok(Literal::Null(class)),
            DataType::Object(_) => Err(malformed),
            DataType::Enum(of) => {
                let case = word.strip_prefix('@').and_then(canonical);
                let case = SymbolId::new(case.ok_or(malformed)?);
                Ok(Literal::Case { of, case })
            }
            DataType::Struct(of) if word == "{" => {
                let depth = inner?;
                let mut fields = Vec::new();
                loop {
                    let word = line.word()?;
                    if word == "}" {
                        return Ok(Literal::Record {
                            of,
                            fields: fields.into_boxed_slice(),
                        });
                    }
                    let id = SymbolId::new(canonical(word).ok_or(malformed)?);
                    let field = read_type(line.word()?).ok_or(line.fail(Problem::UnknownName))?;
                    let first = next(line)?;
                    fields.push((id, self.body(line, field, first, depth, left)?));
                }
            }
            DataType::List(of) if word == "[" => {
                let depth = inner?;
                let items = self.items(line, of.ty(), depth, left)?;
                Ok(Literal::List { of, items })
            }
            DataType::Set(of) if word == "[" => {
                let depth = inner?;
                let items = self.items(line, of.ty(), depth, left)?;
                Ok(Literal::Set { of, items })
            }
            DataType::Map(key, of) if word == "[" => {
                let depth = inner?;
                let mut entries = Vec::new();
                loop {
                    let first = next(line)?;
                    if matches!(first, Token::Word("]")) {
                        return Ok(Literal::Map {
                            key,
                            of,
                            entries: entries.into_boxed_slice(),
                        });
                    }
                    let at = self.body(line, key.ty(), first, depth, left)?;
                    let first = next(line)?;
                    entries.push((at, self.body(line, of.ty(), first, depth, left)?));
                }
            }
            _ => Err(malformed),
        }
    }

    fn items(
        &self,
        line: &mut Line<'_>,
        ty: DataType,
        depth: usize,
        left: &mut usize,
    ) -> Result<Box<[Literal]>, FormatError> {
        let mut items = Vec::new();
        loop {
            let first = next(line)?;
            if matches!(first, Token::Word("]")) {
                return Ok(items.into_boxed_slice());
            }
            items.push(self.body(line, ty, first, depth, left)?);
        }
    }
}
