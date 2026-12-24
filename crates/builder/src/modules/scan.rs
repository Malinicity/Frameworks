//! Reading just enough of handwritten Rust to know which classes it registers
//! with the engine: attributes and the names of the structures under them, with
//! comments and literals skipped. Rust itself judges everything else.

use std::iter::Peekable;
use std::str::Chars;

/// A class a source registers, and the line that names its structure.
#[derive(Debug, Eq, PartialEq)]
pub(super) struct Class {
    pub(super) name: String,
    pub(super) line: usize,
}

#[derive(Debug, Default, Eq, PartialEq)]
pub(super) struct Scanned {
    pub(super) classes: Vec<Class>,
    /// The line of a registration of a library of its own.
    pub(super) registers: Option<usize>,
}

#[derive(Debug, Eq, PartialEq)]
enum Token {
    Word(String),
    Mark(char),
}

struct Source<'s> {
    chars: Peekable<Chars<'s>>,
    line: usize,
}

fn worded(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

impl Source<'_> {
    fn next(&mut self) -> Option<char> {
        let c = self.chars.next();
        self.line += usize::from(c == Some('\n'));
        c
    }

    fn take(&mut self, wanted: char) -> bool {
        let found = self.chars.peek() == Some(&wanted);
        if found {
            self.next();
        }
        found
    }

    /// Past the closing `quote` of a literal with escapes.
    fn quoted(&mut self, quote: char) {
        while let Some(c) = self.next() {
            if c == quote {
                return;
            }
            if c == '\\' {
                self.next();
            }
        }
    }

    /// Past a raw literal whose `#` or quote comes next.
    fn raw(&mut self) {
        let mut fence = 0_usize;
        while self.take('#') {
            fence += 1;
        }
        if !self.take('"') {
            return;
        }
        while let Some(c) = self.next() {
            if c != '"' {
                continue;
            }
            let mut closed = 0;
            while closed < fence && self.take('#') {
                closed += 1;
            }
            if closed == fence {
                return;
            }
        }
    }

    /// After a `'`: a character, or a lifetime whose name is read as a word.
    fn tick(&mut self) {
        let mut ahead = self.chars.clone();
        match (ahead.next(), ahead.next()) {
            (Some('\\'), _) => self.quoted('\''),
            (Some(_), Some('\'')) => {
                self.next();
                self.next();
            }
            _ => {}
        }
    }

    fn comment(&mut self) {
        if self.take('/') {
            while self.chars.peek().is_some_and(|c| *c != '\n') {
                self.next();
            }
            return;
        }
        self.take('*');
        let mut depth = 1_usize;
        while depth > 0 {
            match self.next() {
                Some('*') if self.take('/') => depth -= 1,
                Some('/') if self.take('*') => depth += 1,
                Some(_) => {}
                None => return,
            }
        }
    }

    fn word(&mut self, first: char) -> String {
        let mut word = String::from(first);
        while let Some(c) = self.chars.peek().copied().filter(|c| worded(*c)) {
            word.push(c);
            self.next();
        }
        word
    }

    /// The next token and its line.
    fn token(&mut self) -> Option<(Token, usize)> {
        loop {
            let c = self.next()?;
            let line = self.line;
            match c {
                '/' if matches!(self.chars.peek(), Some('/' | '*')) => self.comment(),
                '"' => self.quoted('"'),
                '\'' => self.tick(),
                c if worded(c) => {
                    let word = self.word(c);
                    let ahead = self.chars.peek().copied();
                    if word == "r" && ahead == Some('#') {
                        let mut past = self.chars.clone();
                        past.next();
                        // `r#name` is that name; `r#"` opens a literal.
                        if past.peek().is_some_and(|c| worded(*c)) {
                            self.next();
                            let first = self.next()?;
                            return Some((Token::Word(self.word(first)), line));
                        }
                    }
                    let raw = matches!(word.as_str(), "r" | "br" | "cr");
                    if raw && matches!(ahead, Some('"' | '#')) {
                        self.raw();
                        continue;
                    }
                    return Some((Token::Word(word), line));
                }
                c if c.is_whitespace() => {}
                c => return Some((Token::Mark(c), line)),
            }
        }
    }

    /// What an attribute holds, its opening bracket already read.
    fn group(&mut self) -> Vec<Token> {
        let mut held = Vec::new();
        let mut depth = 1_usize;
        while let Some((token, _)) = self.token() {
            match token {
                Token::Mark('[' | '(' | '{') => depth += 1,
                Token::Mark(']' | ')' | '}') => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                break;
            }
            held.push(token);
        }
        held
    }
}

fn says(held: &[Token], word: &str) -> bool {
    held.iter()
        .any(|token| matches!(token, Token::Word(found) if found == word))
}

/// The name a `class(...)` attribute gives in place of the structure's.
fn renamed(held: &[Token]) -> Option<String> {
    if !says(held, "class") {
        return None;
    }
    held.windows(3).find_map(|found| match found {
        [Token::Word(key), Token::Mark('='), Token::Word(name)] if key == "rename" => {
            Some(name.clone())
        }
        _ => None,
    })
}

pub(super) fn scan(source: &str) -> Scanned {
    let mut source = Source {
        chars: source.chars().peekable(),
        line: 1,
    };
    let mut found = Scanned::default();
    let (mut derived, mut name, mut structure) = (false, None, false);
    while let Some((token, line)) = source.token() {
        match token {
            Token::Mark('#') => {
                source.take('!');
                if !source.take('[') {
                    continue;
                }
                let held = source.group();
                derived |= says(&held, "derive") && says(&held, "GodotClass");
                name = renamed(&held).or(name);
                if matches!(held.first(), Some(Token::Word(word)) if word == "gdextension") {
                    found.registers = Some(line);
                }
            }
            Token::Word(word) if structure => {
                if derived {
                    let mut class = Class { name: word, line };
                    if let Some(given) = name.take() {
                        class.name = given;
                    }
                    found.classes.push(class);
                }
                (derived, name, structure) = (false, None, false);
            }
            Token::Word(word) if word == "struct" => structure = true,
            Token::Word(word)
                if matches!(
                    word.as_str(),
                    "fn" | "enum" | "impl" | "mod" | "trait" | "union"
                ) =>
            {
                (derived, name) = (false, None);
            }
            _ => {}
        }
    }
    found
}
