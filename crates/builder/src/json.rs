//! The JSON that Cargo and the engine write, and that the machine interface of
//! the editor reads and writes.
//!
//! It needs objects, arrays, strings, numbers and the three literals, and
//! nothing else, so reader and writer are that small instead of a dependency. A
//! number keeps the digits it was written with until someone asks for it as a
//! type: the engine has 64-bit ones that a float would round.

#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    /// As it was written.
    Number(Box<str>),
    Text(String),
    List(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Json {
    pub fn get(&self, key: &str) -> Option<&Json> {
        let Self::Object(members) = self else {
            return None;
        };
        members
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

    pub const fn boolean(&self) -> Option<bool> {
        match self {
            Self::Bool(held) => Some(*held),
            _ => None,
        }
    }

    pub fn list(&self) -> &[Json] {
        match self {
            Self::List(items) => items,
            _ => &[],
        }
    }

    /// A whole non-negative number, as spans use for lines and bytes.
    pub fn index(&self) -> Option<u32> {
        u32::try_from(self.whole()?).ok()
    }

    /// A whole number, exactly. One the engine stores without a sign and that
    /// is too large for a signed number keeps its bits.
    pub fn whole(&self) -> Option<i64> {
        let Self::Number(held) = self else {
            return None;
        };
        let signed = held.parse::<i64>().ok();
        signed.or_else(|| held.parse::<u64>().ok().map(u64::cast_signed))
    }

    /// The value as compact JSON, or `None` when `parse` would not take it
    /// back: a number that is not written as one, or nesting too deep.
    pub fn write(&self) -> Option<String> {
        let mut out = String::new();
        self.write_into(&mut out, 0)?;
        Some(out)
    }

    fn write_into(&self, out: &mut String, depth: usize) -> Option<()> {
        if depth > DEPTH {
            return None;
        }
        match self {
            Self::Null => out.push_str("null"),
            Self::Bool(true) => out.push_str("true"),
            Self::Bool(false) => out.push_str("false"),
            Self::Number(held) => out.push_str(is_number(held).then_some(held)?),
            Self::Text(text) => quote(text, out),
            Self::List(items) => {
                out.push('[');
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    item.write_into(out, depth + 1)?;
                }
                out.push(']');
            }
            Self::Object(members) => {
                out.push('{');
                for (index, (name, value)) in members.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    quote(name, out);
                    out.push(':');
                    value.write_into(out, depth + 1)?;
                }
                out.push('}');
            }
        }
        Some(())
    }
}

/// Whether `text` is one number as JSON writes it.
fn is_number(text: &str) -> bool {
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    let text = text.strip_prefix('-').map_or(text, |rest| rest);
    let (mantissa, exponent) = match text.split_once(['e', 'E']) {
        Some((mantissa, exponent)) => (mantissa, Some(exponent)),
        None => (text, None),
    };
    let (whole, fraction) = match mantissa.split_once('.') {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (mantissa, None),
    };
    let signless = |part: &str| digits(part.strip_prefix(['+', '-']).map_or(part, |rest| rest));
    digits(whole)
        && (whole == "0" || !whole.starts_with('0'))
        && fraction.is_none_or(digits)
        && exponent.is_none_or(signless)
}

fn quote(text: &str, out: &mut String) {
    out.push('"');
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            control if control < ' ' => {
                let code = u32::from(control);
                out.push_str("\\u00");
                out.extend(char::from_digit(code / 16, 16));
                out.extend(char::from_digit(code % 16, 16));
            }
            other => out.push(other),
        }
    }
    out.push('"');
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

pub fn parse(text: &str) -> Option<Json> {
    let mut reader = Reader {
        bytes: text.as_bytes(),
        at: 0,
    };
    let value = reader.value(0)?;
    reader.skip();
    (reader.at == reader.bytes.len()).then_some(value)
}

const DEPTH: usize = 64;

impl Reader<'_> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    fn skip(&mut self) {
        while self.peek().is_some_and(|byte| byte.is_ascii_whitespace()) {
            self.at += 1;
        }
    }

    fn eat(&mut self, byte: u8) -> Option<()> {
        self.skip();
        (self.peek() == Some(byte)).then(|| self.at += 1)
    }

    fn word(&mut self, word: &str, value: Json) -> Option<Json> {
        let end = self.at.checked_add(word.len())?;
        let found = self.bytes.get(self.at..end)?;
        (found == word.as_bytes()).then(|| {
            self.at = end;
            value
        })
    }

    fn value(&mut self, depth: usize) -> Option<Json> {
        if depth > DEPTH {
            return None;
        }
        self.skip();
        match self.peek()? {
            b'{' => self.object(depth),
            b'[' => self.array(depth),
            b'"' => self.string().map(Json::Text),
            b't' => self.word("true", Json::Bool(true)),
            b'f' => self.word("false", Json::Bool(false)),
            b'n' => self.word("null", Json::Null),
            _ => self.number(),
        }
    }

    fn object(&mut self, depth: usize) -> Option<Json> {
        self.eat(b'{')?;
        let mut members = Vec::new();
        self.skip();
        if self.peek() == Some(b'}') {
            self.at += 1;
            return Some(Json::Object(members));
        }
        loop {
            self.skip();
            let key = self.string()?;
            self.eat(b':')?;
            members.push((key, self.value(depth + 1)?));
            self.skip();
            match self.peek()? {
                b',' => self.at += 1,
                b'}' => {
                    self.at += 1;
                    return Some(Json::Object(members));
                }
                _ => return None,
            }
        }
    }

    fn array(&mut self, depth: usize) -> Option<Json> {
        self.eat(b'[')?;
        let mut items = Vec::new();
        self.skip();
        if self.peek() == Some(b']') {
            self.at += 1;
            return Some(Json::List(items));
        }
        loop {
            items.push(self.value(depth + 1)?);
            self.skip();
            match self.peek()? {
                b',' => self.at += 1,
                b']' => {
                    self.at += 1;
                    return Some(Json::List(items));
                }
                _ => return None,
            }
        }
    }

    fn number(&mut self) -> Option<Json> {
        let start = self.at;
        while self
            .peek()
            .is_some_and(|byte| matches!(byte, b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9'))
        {
            self.at += 1;
        }
        let digits = std::str::from_utf8(self.bytes.get(start..self.at)?).ok()?;
        // The shape is checked; the value is read by whoever knows its type.
        digits.parse::<f64>().ok()?;
        Some(Json::Number(digits.into()))
    }

    fn hex(&mut self) -> Option<u32> {
        let end = self.at.checked_add(4)?;
        let digits = std::str::from_utf8(self.bytes.get(self.at..end)?).ok()?;
        self.at = end;
        u32::from_str_radix(digits, 16).ok()
    }

    fn escape(&mut self) -> Option<char> {
        let byte = self.peek()?;
        self.at += 1;
        match byte {
            b'"' => Some('"'),
            b'\\' => Some('\\'),
            b'/' => Some('/'),
            b'b' => Some('\u{8}'),
            b'f' => Some('\u{c}'),
            b'n' => Some('\n'),
            b'r' => Some('\r'),
            b't' => Some('\t'),
            b'u' => {
                let first = self.hex()?;
                if (0xD800..0xDC00).contains(&first) {
                    if self.peek()? != b'\\' || self.bytes.get(self.at + 1) != Some(&b'u') {
                        return None;
                    }
                    self.at += 2;
                    let second = self.hex()?;
                    if !(0xDC00..0xE000).contains(&second) {
                        return None;
                    }
                    let joined = 0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00);
                    return char::from_u32(joined);
                }
                char::from_u32(first)
            }
            _ => None,
        }
    }

    fn string(&mut self) -> Option<String> {
        self.skip();
        if self.peek()? != b'"' {
            return None;
        }
        self.at += 1;
        let mut out = Vec::new();
        loop {
            let byte = self.peek()?;
            self.at += 1;
            match byte {
                b'"' => return String::from_utf8(out).ok(),
                b'\\' => {
                    let character = self.escape()?;
                    let mut buffer = [0_u8; 4];
                    out.extend_from_slice(character.encode_utf8(&mut buffer).as_bytes());
                }
                other => out.push(other),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Json, parse};

    #[test]
    fn what_is_written_is_compact_and_reads_back_the_same() -> Result<(), &'static str> {
        let held = Json::Object(vec![
            (String::from("n"), Json::Null),
            (String::from("yes"), Json::Bool(true)),
            (String::from("no"), Json::Bool(false)),
            (
                String::from("big"),
                Json::Number("9223372036854775808".into()),
            ),
            (
                String::from("a \"key\""),
                Json::List(vec![
                    Json::Number("-0.5e+3".into()),
                    Json::Text(String::from("\\ / \" \n\r\t\u{8}\u{c}\u{0}\u{1f}\u{7f}")),
                    Json::Text(String::from("jard\u{ed}n \u{5ead} \u{1f331} \u{2028}")),
                    Json::List(Vec::new()),
                    Json::Object(Vec::new()),
                ]),
            ),
        ]);
        let text = held.write().ok_or("not written")?;
        assert_eq!(
            text,
            concat!(
                r#"{"n":null,"yes":true,"no":false,"big":9223372036854775808,"#,
                r#""a \"key\"":[-0.5e+3,"\\ / \" \n\r\t\b\f\u0000\u001f"#,
                "\u{7f}",
                "\",\"jard\u{ed}n \u{5ead} \u{1f331} \u{2028}\",[],{}]}",
            )
        );
        assert_eq!(parse(&text), Some(held));
        Ok(())
    }

    #[test]
    fn what_could_not_be_read_back_is_not_written() -> Result<(), &'static str> {
        for digits in [
            "", "-", "+1", "01", "1.", ".5", "1e", "NaN", "inf", "1 ", "1,2", "true",
        ] {
            assert_eq!(Json::Number(digits.into()).write(), None, "{digits:?}");
        }
        for digits in [
            "0",
            "-0",
            "10",
            "1.25",
            "1E5",
            "1e-5",
            "18446744073709551616",
        ] {
            let written = Json::Number(digits.into()).write();
            assert_eq!(written.as_deref(), Some(digits));
        }
        let nested = |depth| (0..depth).fold(Json::Null, |held, _| Json::List(vec![held]));
        let deepest = nested(super::DEPTH).write().ok_or("not written")?;
        assert!(parse(&deepest).is_some());
        assert_eq!(nested(super::DEPTH + 1).write(), None);
        assert_eq!(parse(&["[", &deepest, "]"].concat()), None);
        Ok(())
    }

    #[test]
    fn whole_numbers_keep_every_digit() {
        let held = [
            ("-9223372036854775808", Some(i64::MIN)),
            ("9223372036854775807", Some(i64::MAX)),
            ("9007199254740993", Some(9_007_199_254_740_993)),
            // Bit 63 of a set of flags, which the engine writes unsigned.
            ("9223372036854775808", Some(i64::MIN)),
            ("18446744073709551616", None),
            ("1.5", None),
        ];
        for (text, value) in held {
            assert_eq!(parse(text).and_then(|held| held.whole()), value, "{text}");
        }
    }
}
