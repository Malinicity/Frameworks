//! Values as an author types and reads them in one text field.
//!
//! `12.5`, `fire`, `[1, 2, 3]`, `[armor: 4, speed: 2]`,
//! `{ amount: 12.5, critical: true }`. A case is written by its name and a
//! field by its name; both are stored by identity. Text on its own is taken as
//! typed, and is quoted only inside a collection or a structure.

use super::Symbols;
use crate::graph::{
    Builtin, DataType, Float, Form, Literal, LiteralError, MAX_DEPTH, Parts, key_order,
};
use std::cmp::Ordering;

/// Most numbers one engine value is made of.
const MAX_PARTS: usize = 16;

/// Keys of one type are always comparable; a mismatch is refused by admission.
fn order(left: &Literal, right: &Literal) -> Ordering {
    match key_order(left, right) {
        Some(order) => order,
        None => Ordering::Equal,
    }
}

fn quoted(text: &str, out: &mut String) {
    out.push('"');
    for character in text.chars() {
        if matches!(character, '"' | '\\') {
            out.push('\\');
        }
        out.push(character);
    }
    out.push('"');
}

impl Symbols {
    /// `value` as it is typed back into [`Symbols::parse_value`].
    pub fn value_text(&self, value: &Literal) -> String {
        match value {
            Literal::Text(text) | Literal::Builtin(_, Parts::Text(text)) => String::from(&**text),
            other => {
                let mut out = String::new();
                self.write_value(other, &mut out);
                out
            }
        }
    }

    fn write_value(&self, value: &Literal, out: &mut String) {
        match value {
            Literal::Text(text) | Literal::Builtin(_, Parts::Text(text)) => quoted(text, out),
            Literal::Absent(_) => {}
            Literal::Null(_) | Literal::Released(_) | Literal::Builtin(_, Parts::Nothing) => {
                out.push_str("null");
            }
            Literal::Stored { uid, path, .. } => {
                quoted(if path.is_empty() { uid } else { path }, out);
            }
            Literal::Builtin(_, parts) => out.push_str(&parts.text()),
            Literal::Case { of, case } => {
                let owner = self.enumeration(*of);
                if let Some(case) = owner.and_then(|owner| owner.case(*case)) {
                    out.push_str(&case.name);
                }
            }
            Literal::Record { fields, .. } => {
                out.push('{');
                for (index, (id, held)) in fields.iter().enumerate() {
                    out.push_str(if index == 0 { " " } else { ", " });
                    if let Some((_, field)) = self.field(*id) {
                        out.push_str(&field.name);
                    }
                    out.push_str(": ");
                    self.write_value(held, out);
                }
                out.push_str(if fields.is_empty() { "}" } else { " }" });
            }
            Literal::List { items, .. } | Literal::Set { items, .. } => {
                out.push('[');
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        out.push_str(", ");
                    }
                    self.write_value(item, out);
                }
                out.push(']');
            }
            Literal::Map { entries, .. } => {
                out.push('[');
                for (index, (key, held)) in entries.iter().enumerate() {
                    if index > 0 {
                        out.push_str(", ");
                    }
                    self.write_value(key, out);
                    out.push_str(": ");
                    self.write_value(held, out);
                }
                out.push(']');
            }
            scalar => out.push_str(&scalar.text()),
        }
    }

    /// The value of type `ty` that `text` describes.
    pub fn parse_value(&self, ty: DataType, text: &str) -> Result<Literal, LiteralError> {
        if ty == DataType::Text {
            return Literal::parse(ty, text);
        }
        if let DataType::Builtin(of) = ty
            && of.form() == Form::Text
        {
            let value = Literal::Builtin(of, Parts::Text(text.into()));
            return value.admit().map(|()| value);
        }
        let mut reader = Reader {
            symbols: self,
            rest: text.trim(),
        };
        let value = if reader.rest.is_empty() {
            match ty {
                DataType::Enum(_) | DataType::Object(_) => Literal::Absent(ty),
                _ if !ty.is_primitive() => Literal::default_of(ty),
                _ => Literal::parse(ty, text)?,
            }
        } else {
            reader.value(ty, 0)?
        };
        if !reader.rest.is_empty() {
            return Err(LiteralError::Structured);
        }
        value.admit()?;
        Ok(value)
    }
}

struct Reader<'a> {
    symbols: &'a Symbols,
    rest: &'a str,
}

impl<'a> Reader<'a> {
    fn space(&mut self) {
        self.rest = self.rest.trim_start();
    }

    fn eat(&mut self, token: char) -> bool {
        self.space();
        match self.rest.strip_prefix(token) {
            Some(rest) => {
                self.rest = rest;
                self.space();
                true
            }
            None => false,
        }
    }

    fn expect_token(&mut self, token: char) -> Result<(), LiteralError> {
        if self.eat(token) {
            Ok(())
        } else {
            Err(LiteralError::Structured)
        }
    }

    /// Everything up to the next separator, trimmed.
    fn word(&mut self) -> &'a str {
        let end = self.rest.find([',', ':', ']', '}', ')']);
        let (word, rest) = match end.and_then(|end| self.rest.split_at_checked(end)) {
            Some(parts) => parts,
            None => (self.rest, ""),
        };
        self.rest = rest;
        word.trim()
    }

    fn text(&mut self) -> Result<Literal, LiteralError> {
        let Some(body) = self.rest.strip_prefix('"') else {
            return Ok(Literal::Text(self.word().into()));
        };
        let mut out = String::new();
        let mut characters = body.char_indices();
        while let Some((at, character)) = characters.next() {
            match character {
                '"' => {
                    self.rest = body.get(at + 1..).map_or("", str::trim_start);
                    return Ok(Literal::Text(out.into()));
                }
                '\\' => out.extend(characters.next().map(|(_, escaped)| escaped)),
                other => out.push(other),
            }
        }
        Err(LiteralError::Structured)
    }

    fn value(&mut self, ty: DataType, depth: usize) -> Result<Literal, LiteralError> {
        if depth > MAX_DEPTH {
            return Err(LiteralError::TooDeep);
        }
        self.space();
        match ty {
            DataType::Text => self.text(),
            DataType::Float | DataType::Integer | DataType::Boolean => {
                Literal::parse(ty, self.word())
            }
            DataType::Enum(of) => {
                let name = self.word();
                let owner = self.symbols.enumeration(of);
                let found = owner.and_then(|owner| owner.cases.iter().find(|c| &*c.name == name));
                let case = found.ok_or(LiteralError::Mismatch)?.id;
                Ok(Literal::Case { of, case })
            }
            DataType::Object(class) => match self.word() {
                "null" => Ok(Literal::Null(class)),
                _ => Err(LiteralError::Mismatch),
            },
            DataType::Weak(class) => match self.word() {
                "null" => Ok(Literal::Released(class)),
                _ => Err(LiteralError::Mismatch),
            },
            DataType::Stored(of) => self.stored(of),
            DataType::Builtin(of) => self.parts(of),
            DataType::Struct(of) => self.record(of, depth),
            DataType::List(of) => {
                let items = self.items(of.ty(), depth)?;
                Ok(Literal::List {
                    of,
                    items: items.into(),
                })
            }
            DataType::Set(of) => {
                let mut items = self.items(of.ty(), depth)?;
                items.sort_by(order);
                Ok(Literal::Set {
                    of,
                    items: items.into(),
                })
            }
            DataType::Map(key, of) => {
                self.expect_token('[')?;
                let mut entries = Vec::new();
                while !self.eat(']') {
                    if !entries.is_empty() {
                        self.expect_token(',')?;
                    }
                    let at = self.value(key.ty(), depth + 1)?;
                    self.expect_token(':')?;
                    entries.push((at, self.value(of.ty(), depth + 1)?));
                }
                entries.sort_by(|(left, _), (right, _)| order(left, right));
                Ok(Literal::Map {
                    key,
                    of,
                    entries: entries.into(),
                })
            }
        }
    }

    /// A resource by the path or the unique identifier it is stored under.
    fn stored(&mut self, of: crate::graph::SymbolId) -> Result<Literal, LiteralError> {
        let text: Box<str> = if self.rest.starts_with('"') {
            match self.text()? {
                Literal::Text(text) => text,
                _ => return Err(LiteralError::Structured),
            }
        } else {
            let text = self.rest;
            self.rest = "";
            text.trim().into()
        };
        let (uid, path) = if text.starts_with("uid://") {
            (text, Box::default())
        } else {
            (Box::default(), text)
        };
        Ok(Literal::Stored { of, uid, path })
    }

    fn parts(&mut self, of: Builtin) -> Result<Literal, LiteralError> {
        let parts = match of.form() {
            Form::Text => match self.text()? {
                Literal::Text(text) => Parts::Text(text),
                _ => return Err(LiteralError::Structured),
            },
            Form::Handle => match self.word() {
                "null" => Parts::Nothing,
                _ => return Err(LiteralError::Mismatch),
            },
            Form::Reals(_) => Parts::Reals(self.numbers(|word| {
                let value = word.parse().ok().and_then(Float::new);
                value.ok_or(LiteralError::Float)
            })?),
            Form::Wholes(_) => {
                Parts::Wholes(self.numbers(|word| word.parse().map_err(|_| LiteralError::Integer))?)
            }
        };
        Ok(Literal::Builtin(of, parts))
    }

    fn numbers<T>(
        &mut self,
        read: impl Fn(&str) -> Result<T, LiteralError>,
    ) -> Result<Box<[T]>, LiteralError> {
        self.expect_token('(')?;
        let mut held = Vec::new();
        while !self.eat(')') {
            if !held.is_empty() {
                self.expect_token(',')?;
            }
            if held.len() > MAX_PARTS {
                return Err(LiteralError::Parts);
            }
            held.push(read(self.word())?);
        }
        Ok(held.into())
    }

    fn items(&mut self, of: DataType, depth: usize) -> Result<Vec<Literal>, LiteralError> {
        self.expect_token('[')?;
        let mut items = Vec::new();
        while !self.eat(']') {
            if !items.is_empty() {
                self.expect_token(',')?;
            }
            items.push(self.value(of, depth + 1)?);
        }
        Ok(items)
    }

    fn record(
        &mut self,
        of: crate::graph::SymbolId,
        depth: usize,
    ) -> Result<Literal, LiteralError> {
        let owner = self.symbols.structure(of).ok_or(LiteralError::Mismatch)?;
        self.expect_token('{')?;
        let mut fields = Vec::new();
        while !self.eat('}') {
            if !fields.is_empty() {
                self.expect_token(',')?;
            }
            let name = self.word();
            let field = owner.fields.iter().find(|field| &*field.name == name);
            let field = field.ok_or(LiteralError::Mismatch)?;
            self.expect_token(':')?;
            fields.push((field.id, self.value(field.ty(), depth + 1)?));
        }
        fields.sort_by_key(|(id, _)| *id);
        if fields.windows(2).any(|pair| match pair {
            [(left, _), (right, _)] => left == right,
            _ => false,
        }) {
            return Err(LiteralError::Order);
        }
        Ok(Literal::Record {
            of,
            fields: fields.into(),
        })
    }
}
