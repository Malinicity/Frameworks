//! Rust names for the declarations of a program.
//!
//! A name is made of what the author called the declaration, reduced to the
//! characters every Rust identifier allows, and of the identity of the
//! declaration, so that two declarations never share a name and a rename in
//! the document changes text but never meaning.

use crate::ir::{Function, LocalId, Program, Qual, Role};

/// Words Rust reads as syntax in edition 2024, strict and reserved. A name the
/// author chose that is one of them gets a trailing underscore.
const KEYWORDS: [&str; 52] = [
    "Self", "abstract", "as", "async", "await", "become", "box", "break", "const", "continue",
    "crate", "do", "dyn", "else", "enum", "extern", "false", "final", "fn", "for", "gen", "if",
    "impl", "in", "let", "loop", "macro", "match", "mod", "move", "mut", "override", "priv", "pub",
    "ref", "return", "self", "static", "struct", "super", "trait", "true", "try", "type", "typeof",
    "unsafe", "unsized", "use", "virtual", "where", "while", "yield",
];

pub(super) fn ident(name: &str) -> String {
    let mut out = String::new();
    for character in name.chars() {
        let allowed = character.is_ascii_alphanumeric();
        out.push(if allowed { character } else { '_' });
    }
    if out.is_empty() || out == "_" || out.starts_with(|first: char| first.is_ascii_digit()) {
        out.insert(0, 'n');
    }
    if KEYWORDS.contains(&out.as_str()) {
        out.push('_');
    }
    out
}

pub(super) struct Names<'p> {
    program: &'p Program,
}

impl<'p> Names<'p> {
    pub const fn new(program: &'p Program) -> Self {
        Self { program }
    }

    fn document(&self, id: Qual) -> usize {
        let found = self
            .program
            .documents
            .iter()
            .position(|document| *document == id.document);
        let Some(found) = found else {
            return 0;
        };
        found
    }

    fn named(&self, name: &str, id: Qual) -> String {
        let mut out = ident(name);
        out.push('_');
        out.push_str(&self.document(id).to_string());
        out.push('_');
        out.push_str(&id.id.number().to_string());
        out
    }

    pub fn structure(&self, id: Qual) -> String {
        let name = self.program.structure(id).map(|item| item.name.as_str());
        self.named(text(name), id)
    }

    pub fn enumeration(&self, id: Qual) -> String {
        let name = self.program.enumeration(id).map(|item| item.name.as_str());
        self.named(text(name), id)
    }

    pub fn field(&self, owner: Qual, field: visual::graph::SymbolId) -> String {
        let found = self.program.structure(owner);
        let found = found.and_then(|item| item.fields.iter().find(|held| held.id == field));
        let mut out = ident(text(found.map(|held| held.name.as_str())));
        out.push('_');
        out.push_str(&field.number().to_string());
        out
    }

    pub fn case(&self, owner: Qual, case: visual::graph::SymbolId) -> String {
        let found = self.program.enumeration(owner);
        let found = found.and_then(|item| item.cases.iter().find(|held| held.id == case));
        let mut out = ident(text(found.map(|held| held.name.as_str())));
        out.push('_');
        out.push_str(&case.number().to_string());
        out
    }

    pub fn function(&self, id: Qual) -> String {
        let name = self.program.function(id).map(|item| item.name.as_str());
        self.named(text(name), id)
    }
}

pub(super) fn local(function: &Function, id: LocalId) -> String {
    let role = function.local(id).map(|held| held.role);
    let prefix = match role {
        Some(Role::Param) => "p",
        Some(Role::Variable(_)) => "v",
        _ => "t",
    };
    let mut out = String::from(prefix);
    out.push_str(&id.0.to_string());
    out
}

impl Names<'_> {
    /// The fields of a structure, in declaration order.
    pub fn fields_of(&self, owner: Qual) -> Vec<visual::graph::SymbolId> {
        match self.program.structure(owner) {
            Some(item) => item.fields.iter().map(|held| held.id).collect(),
            None => Vec::new(),
        }
    }
}

fn text(found: Option<&str>) -> &str {
    let Some(name) = found else {
        return "";
    };
    name
}

impl Names<'_> {
    pub fn class(&self, id: Qual) -> String {
        let name = self.program.class(id).map(|item| item.name.as_str());
        self.named(text(name), id)
    }

    pub fn member(&self, class: Qual, member: visual::graph::SymbolId) -> String {
        let found = self.program.class(class);
        let found = found.and_then(|item| item.members.iter().find(|held| held.id == member));
        let mut out = String::from("m_");
        out.push_str(&ident(text(found.map(|held| held.name.as_str()))));
        out.push('_');
        out.push_str(&member.number().to_string());
        out
    }

    pub fn signal(&self, class: Qual, signal: visual::graph::SymbolId) -> String {
        let found = self.program.class(class);
        let found = found.and_then(|item| item.signals.iter().find(|held| held.id == signal));
        ident(text(found.map(|held| held.name.as_str())))
    }
}

impl Names<'_> {
    /// The name of a function as the part of the program it is.
    pub fn of(&self, function: &crate::ir::Function) -> String {
        use crate::ir::Variant;
        let mut out = self.function(function.id);
        match function.variant {
            Variant::Plain => {}
            Variant::Handler { index, .. } => {
                out.push_str("_h");
                out.push_str(&index.to_string());
            }
            Variant::Resume { handler, part, .. } => {
                out.push_str("_h");
                out.push_str(&handler.to_string());
                out.push_str("_r");
                out.push_str(&part.to_string());
            }
        }
        out
    }

    /// The storage of the continuations of `part`, one of the waits of the
    /// handler `function` is a part of.
    pub fn waits(&self, function: &crate::ir::Function, part: u32) -> String {
        use crate::ir::Variant;
        let handler = match function.variant {
            Variant::Handler { index, .. } => index,
            Variant::Resume { handler, .. } => handler,
            Variant::Plain => 0,
        };
        let mut out = String::from("w_");
        out.push_str(&self.function(function.id));
        out.push_str("_h");
        out.push_str(&handler.to_string());
        out.push_str("_r");
        out.push_str(&part.to_string());
        out
    }

    /// The storage of the continuations a resume function continues.
    pub fn waits_of(&self, resume: &crate::ir::Function) -> String {
        match resume.variant {
            crate::ir::Variant::Resume { part, .. } => self.waits(resume, part),
            _ => String::new(),
        }
    }
}
