//! Reads an arithmetic formula: numbers, names, `+ - * / %` and parentheses.

use super::FormulaError;
use crate::graph::Float;

/// The longest formula that is read, which also bounds how deep it nests.
const LIMIT: usize = 200;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Sign {
    Add,
    Subtract,
    Multiply,
    Divide,
    Remainder,
}

#[derive(Debug)]
pub(super) enum Term {
    /// A number as written: whole when it has no point and no exponent.
    /// Its sign is part of it, so that every whole number can be written.
    Number(Option<i64>, Float),
    Name(Box<str>),
    Negate(Box<Term>),
    Binary(Sign, Box<Term>, Box<Term>),
}

struct Reader<'a> {
    rest: &'a str,
}

impl<'a> Reader<'a> {
    fn peek(&mut self) -> Option<char> {
        self.rest = self.rest.trim_start();
        self.rest.chars().next()
    }

    /// Take `symbol` if it is next.
    fn takes(&mut self, symbol: char) -> bool {
        let Some(rest) = self.rest.trim_start().strip_prefix(symbol) else {
            return false;
        };
        self.rest = rest;
        true
    }

    /// The longest start of what is left whose characters `belongs` admits.
    fn word(&mut self, belongs: impl Fn(char) -> bool) -> &'a str {
        let (word, rest) = match self.rest.find(|held| !belongs(held)) {
            Some(end) => self.rest.split_at(end),
            None => (self.rest, ""),
        };
        self.rest = rest;
        word
    }

    fn sum(&mut self) -> Result<Term, FormulaError> {
        let mut held = self.product()?;
        loop {
            let sign = if self.takes('+') {
                Sign::Add
            } else if self.takes('-') {
                Sign::Subtract
            } else {
                return Ok(held);
            };
            held = Term::Binary(sign, Box::new(held), Box::new(self.product()?));
        }
    }

    fn product(&mut self) -> Result<Term, FormulaError> {
        let mut held = self.factor()?;
        loop {
            let sign = if self.takes('*') {
                Sign::Multiply
            } else if self.takes('/') {
                Sign::Divide
            } else if self.takes('%') {
                Sign::Remainder
            } else {
                return Ok(held);
            };
            held = Term::Binary(sign, Box::new(held), Box::new(self.factor()?));
        }
    }

    fn factor(&mut self) -> Result<Term, FormulaError> {
        if self.takes('-') {
            if self.peek().is_some_and(|held| held.is_ascii_digit()) {
                return self.number(true);
            }
            return Ok(Term::Negate(Box::new(self.factor()?)));
        }
        if self.takes('(') {
            let held = self.sum()?;
            return if self.takes(')') {
                Ok(held)
            } else {
                Err(FormulaError::Syntax)
            };
        }
        match self.peek() {
            Some(first) if first.is_ascii_digit() => self.number(false),
            Some(first) if first.is_alphabetic() || first == '_' => {
                let name = self.word(|held| held.is_alphanumeric() || held == '_');
                Ok(Term::Name(name.into()))
            }
            _ => Err(FormulaError::Syntax),
        }
    }

    fn number(&mut self, negative: bool) -> Result<Term, FormulaError> {
        let mut token = String::new();
        if negative {
            token.push('-');
        }
        token.push_str(self.word(|held| held.is_ascii_digit() || held == '.'));
        if let Some(rest) = self.rest.strip_prefix(['e', 'E']) {
            token.push('e');
            self.rest = rest;
            if let Some(sign) = ['+', '-'].into_iter().find(|sign| rest.starts_with(*sign)) {
                token.push(sign);
                self.rest = rest.get(1..).ok_or(FormulaError::Syntax)?;
            }
            let exponent = self.word(|held| held.is_ascii_digit());
            if exponent.is_empty() {
                return Err(FormulaError::Syntax);
            }
            token.push_str(exponent);
        }
        let real = token.parse().ok().and_then(Float::new);
        // A point or an exponent asks for a real number. A whole one that does
        // not fit is refused rather than turned into one.
        let whole = match token.contains(['.', 'e']) {
            true => None,
            false => Some(token.parse().map_err(|_| FormulaError::IntegerRange)?),
        };
        Ok(Term::Number(whole, real.ok_or(FormulaError::Syntax)?))
    }
}

pub(super) fn parse(text: &str) -> Result<Term, FormulaError> {
    if text.len() > LIMIT {
        return Err(FormulaError::Syntax);
    }
    let mut reader = Reader { rest: text };
    let term = reader.sum()?;
    match reader.peek() {
        None => Ok(term),
        Some(_) => Err(FormulaError::Syntax),
    }
}
