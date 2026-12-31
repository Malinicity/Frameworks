//! Rust names for the declarations of a program.
//!
//! A name is made of what the author called the declaration, reduced to the
//! characters every Rust identifier allows, and of the identity of the
//! declaration, so that two declarations never share a name and a rename in
//! the document changes text but never meaning.

use super::words::{HIDDEN, PATHS, apart, camel, raw, snake};
use crate::ir::{Class, Declared, Function, LocalId, Program, Qual, Reach, Role, SignalId};
use crate::native::ENGINE;
use visual::graph::SymbolId;
use visual::semantic::NativeSort;

/// Words Rust reads as syntax in edition 2024, strict and reserved. A name the
/// author chose that is one of them gets a trailing underscore.
pub(super) const KEYWORDS: [&str; 52] = [
    "Self", "abstract", "as", "async", "await", "become", "box", "break", "const", "continue",
    "crate", "do", "dyn", "else", "enum", "extern", "false", "final", "fn", "for", "gen", "if",
    "impl", "in", "let", "loop", "macro", "match", "mod", "move", "mut", "override", "priv", "pub",
    "ref", "return", "self", "static", "struct", "super", "trait", "true", "try", "type", "typeof",
    "unsafe", "unsized", "use", "virtual", "where", "while", "yield",
];

/// Whether `name` is already how Rust spells a function or a parameter, so
/// that the engine name can be the Rust name.
pub(super) fn is_snake(name: &str) -> bool {
    let body = name.trim_matches('_');
    !body.contains("__")
        && !body.is_empty()
        && !body.chars().any(|character| character.is_ascii_uppercase())
}

pub(super) fn ident(name: &str) -> String {
    let mut out = plain(name);
    if KEYWORDS.contains(&out.as_str()) {
        out.push('_');
    }
    out
}

/// What Godot calls an export: a word of Rust is none of its own, and a scene
/// stores the value by this name.
pub(super) fn plain(name: &str) -> String {
    let mut out = String::new();
    for character in name.chars() {
        let allowed = character.is_ascii_alphanumeric();
        out.push(if allowed { character } else { '_' });
    }
    if out.is_empty() || out == "_" || out.starts_with(|first: char| first.is_ascii_digit()) {
        out.insert(0, 'n');
    }
    out
}

pub(super) struct Names<'p> {
    program: &'p Program,
    /// The files the stored values written out name.
    stored: std::cell::RefCell<std::collections::BTreeSet<String>>,
    /// Whether what the documents declare is named as its author did, for
    /// `crate::data`.
    authored: bool,
}

impl<'p> Names<'p> {
    pub const fn new(program: &'p Program) -> Self {
        let stored = std::cell::RefCell::new(std::collections::BTreeSet::new());
        let authored = false;
        Self {
            program,
            stored,
            authored,
        }
    }

    /// The names `crate::data` gives what the documents declare.
    pub(super) const fn authored(program: &'p Program) -> Self {
        let mut names = Self::new(program);
        names.authored = true;
        names
    }

    /// The engine declares nothing of `crate::data`.
    const fn is_authored(&self, id: Qual) -> bool {
        self.authored && id.document != ENGINE
    }

    pub(super) fn names_file(&self, path: &str) {
        if !path.is_empty() {
            self.stored.borrow_mut().insert(path.to_owned());
        }
    }

    pub(super) fn files_named(&self) -> Vec<String> {
        self.stored.borrow().iter().cloned().collect()
    }

    fn document(&self, id: Qual) -> usize {
        // The engine comes after every document.
        let documents = &mut self.program.documents.iter();
        documents.take_while(|known| **known != id.document).count()
    }

    /// A function name: the words, then where the declaration is.
    fn snake_named(&self, name: &str, id: Qual) -> String {
        let mut out = snake(name);
        out.push('_');
        out.push_str(&self.document(id).to_string());
        out.push('_');
        out.push_str(&id.id.number().to_string());
        out
    }

    /// A type name. The identity follows the words directly, joined by an
    /// underscore only where the words end in a digit, so that it can always be
    /// read back and no underscore touches a letter.
    fn camel_named(&self, name: &str, id: Qual) -> String {
        let mut out = camel(name);
        if out.ends_with(|last: char| last.is_ascii_digit()) {
            out.push('_');
        }
        out.push_str(&self.document(id).to_string());
        out.push('_');
        out.push_str(&id.id.number().to_string());
        out
    }

    pub fn structure(&self, id: Qual) -> String {
        let name = self.program.structure(id).map(|item| item.name.as_str());
        if self.is_authored(id) {
            return apart(camel(text(name)), &HIDDEN);
        }
        self.camel_named(text(name), id)
    }

    pub fn enumeration(&self, id: Qual) -> String {
        let name = self.program.enumeration(id).map(|item| item.name.as_str());
        if self.is_authored(id) {
            return apart(camel(text(name)), &HIDDEN);
        }
        self.camel_named(text(name), id)
    }

    /// The table whose rows the field `field` of the structure `of` names, where
    /// they are written by their variants: in `crate::data`.
    pub(super) fn rows_named(&self, of: Qual, field: SymbolId) -> Option<&'p Declared> {
        if !self.is_authored(of) {
            return None;
        }
        let structure = self.program.structure(of)?;
        let held = structure.fields.iter().find(|held| held.id == field)?;
        crate::links::target(self.program, held.rows?).ok()
    }

    /// The names by which another module reaches a declared type or class.
    pub fn structure_path(&self, id: Qual) -> String {
        [self.types(id), &self.structure(id)].concat()
    }

    pub fn enumeration_path(&self, id: Qual) -> String {
        [self.types(id), &self.enumeration(id)].concat()
    }

    const fn types(&self, id: Qual) -> &'static str {
        if self.is_authored(id) {
            "crate::data::"
        } else {
            "crate::types::"
        }
    }

    pub fn class_path(&self, id: Qual) -> String {
        // An object of one of several classes is held as the engine class they
        // all extend: the engine knows nothing of what they share.
        let shared = |class: &Class| class.among != [id];
        let name = match (self.program.native(id), self.program.class(id)) {
            (Some(native), _) => Some(match &native.sort {
                // A script has no type of its own: its nearest engine class has.
                NativeSort::Script { engine, .. } => &**engine,
                _ => native.name.as_str(),
            }),
            (None, Some(class)) if shared(class) => class.engine.first().map(String::as_str),
            (None, _) => return ["crate::classes::", &self.class(id)].concat(),
        };
        if name.is_none() {
            return String::from("godot::classes::Node");
        }
        ["godot::classes::", &crate::native::class(text(name))].concat()
    }

    fn placed(&self, start: &str, id: Qual) -> String {
        let number = id.id.number().to_string();
        [start, &self.document(id).to_string(), "_", &number].concat()
    }

    /// The functions that read a table.
    pub fn table(&self, id: Qual) -> String {
        self.placed("table_", id)
    }

    /// What a timeline holds.
    pub fn timeline(&self, id: Qual) -> String {
        self.placed("TIMELINE_", id)
    }

    /// What makes the `AnimationTree` of a class.
    pub fn machine(&self, class: Qual) -> String {
        self.placed("animation_", class)
    }

    /// What makes the tree of controls of a class.
    pub fn widget(&self, class: Qual) -> String {
        self.placed("widget_", class)
    }

    /// Where the timeline of an object is.
    pub fn player(&self, id: Qual) -> String {
        self.placed("timeline_", id)
    }

    pub fn field(&self, owner: Qual, field: visual::graph::SymbolId) -> String {
        let found = self.program.structure(owner);
        let found = found.and_then(|item| item.fields.iter().find(|held| held.id == field));
        let mut out = snake(text(found.map(|held| held.name.as_str())));
        if self.is_authored(owner) {
            return raw(apart(out, &PATHS));
        }
        out.push('_');
        out.push_str(&field.number().to_string());
        out
    }

    pub fn case(&self, owner: Qual, case: visual::graph::SymbolId) -> String {
        let found = self.program.enumeration(owner);
        let found = found.and_then(|item| item.cases.iter().find(|held| held.id == case));
        let mut out = camel(text(found.map(|held| held.name.as_str())));
        if self.is_authored(owner) {
            return apart(out, &PATHS);
        }
        if out.ends_with(|last: char| last.is_ascii_digit()) {
            out.push('_');
        }
        out.push_str(&case.number().to_string());
        out
    }

    /// The path of the type whose instances are of `class` and of no other.
    pub fn own_path(&self, class: Qual) -> String {
        match self.program.class(class) {
            Some(_) => ["crate::classes::", &self.class(class)].concat(),
            None => self.class_path(class),
        }
    }

    /// Whether the object `place` refers to is of `class` and not of one that
    /// inherits from it in the project.
    pub fn is_only(&self, class: Qual, place: &str) -> String {
        let native = self.program.native(class);
        if let Some(native) = native.filter(|of| matches!(of.sort, NativeSort::Script { .. })) {
            let name = super::ty::quoted(&native.name);
            return ["support::is_called(", place, ", ", &name, ")"].concat();
        }
        ["support::is::<", &self.own_path(class), ">(", place, ")"].concat()
    }

    /// Whether the object `place` refers to is one of `class`.
    pub fn is(&self, class: Qual, place: &str) -> String {
        let Some(held) = self.program.class(class) else {
            return self.is_only(class, place);
        };
        let each = held.among.iter();
        let each = each.map(|id| self.is_only(*id, place));
        let each: Vec<String> = each.collect();
        if each.is_empty() {
            return String::from("false");
        }
        each.join(" || ")
    }

    /// `place`, after checking that the object it refers to is one of
    /// `class`, which may be one of several.
    pub fn among(&self, class: Qual, place: &str, site: &str) -> String {
        let known = self.is(class, "held");
        let name = if known == "false" { "_" } else { "held" };
        [
            "support::among(",
            place,
            ", |",
            name,
            "| ",
            &known,
            ", ",
            site,
            ")?",
        ]
        .concat()
    }

    /// Whether an object of `class` may be of several classes or of another.
    pub fn is_shared(&self, class: Qual) -> bool {
        let native = self.program.native(class);
        if native.is_some_and(|of| matches!(of.sort, NativeSort::Script { .. })) {
            return true;
        }
        let held = self.program.class(class);
        held.is_some_and(|held| held.among != [class])
    }

    /// What a function is called before the part it is of one: a function a
    /// class inherits is one more, for that class.
    fn stem(&self, function: &Function) -> String {
        let mut out = self.snake_named(&function.name, function.id);
        if let Some(owner) = function.owner.filter(|_| function.owner != function.from) {
            out.push_str("_in_");
            out.push_str(&self.document(owner).to_string());
            out.push('_');
            out.push_str(&owner.id.number().to_string());
        }
        out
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
        self.camel_named(text(name), id)
    }

    pub fn member(&self, class: Qual, member: Qual) -> String {
        let found = self.program.class(class);
        let found = found.and_then(|item| item.members.iter().find(|held| held.id == member));
        let mut out = String::from("m_");
        out.push_str(&snake(text(found.map(|held| held.name.as_str()))));
        out.push('_');
        if member.document != class.document {
            out.push_str(&self.document(member).to_string());
            out.push('_');
        }
        out.push_str(&member.id.number().to_string());
        out
    }

    /// What the engine calls a signal.
    pub fn signal(&self, signal: SignalId) -> String {
        let found = self.program.signal(signal);
        let name = text(found.map(|held| held.name.as_str()));
        if self.program.native(signal.owner).is_some() {
            return String::from(name);
        }
        ident(name)
    }
}

impl Names<'_> {
    /// The name of a function as the part of the program it is.
    pub fn of(&self, function: &crate::ir::Function) -> String {
        use crate::ir::Variant;
        let mut out = self.stem(function);
        match function.variant {
            Variant::Plain => {}
            Variant::Any(reach) => out.push_str(match reach {
                Reach::Call => "_any",
                Reach::Read => "_any_read",
                Reach::Write => "_any_write",
            }),
            Variant::Handler { index, .. }
            | Variant::Event { index, .. }
            | Variant::Moment { index, .. } => {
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
            Variant::Handler { index, .. }
            | Variant::Event { index, .. }
            | Variant::Moment { index, .. } => index,
            Variant::Resume { handler, .. } => handler,
            Variant::Plain | Variant::Any(_) => 0,
        };
        let mut out = String::from("w_");
        out.push_str(&self.stem(function));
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
