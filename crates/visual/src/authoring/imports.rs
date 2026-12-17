//! Resolving a class that another document declares.
//!
//! An import stores two identities. Whoever looks at it supplies the documents
//! that are available; nothing is searched for on disk and nothing is loaded.

use super::Authoring;
use crate::document::DocumentId;
use crate::graph::{DataType, SymbolId};
use crate::semantic::{Origin, Scope, Visibility, unqualified};

/// Documents an inheritance chain is followed through.
const MAX_DOCUMENTS: usize = 16;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MemberKind {
    Variable(DataType),
    Function,
    Signal,
}

/// A member that code outside its document may use or inherit.
#[derive(Clone, Copy)]
pub struct Member<'a> {
    pub id: SymbolId,
    pub name: &'a str,
    pub visibility: Visibility,
    pub kind: MemberKind,
    /// The document that declares it. Nominal types in `kind` belong to it.
    pub document: &'a Authoring,
}

/// What an import refers to, given the documents that are available.
pub enum ImportedClass<'a> {
    /// The document it comes from is not available.
    Unavailable,
    /// The document is available and does not declare the class.
    Missing,
    Resolved {
        /// What the class is called now.
        name: &'a str,
        /// The classes it inherits from, nearest first.
        lineage: Vec<Origin>,
        /// Public and protected members, nearest class first. A name declared
        /// by a nearer class hides the same name further up.
        members: Vec<Member<'a>>,
        /// False if a base class further up could not be resolved.
        complete: bool,
    },
}

impl Authoring {
    /// Resolve the import `id` against the documents `open` can supply.
    /// `None` if `id` is not an import of this document.
    pub fn imported_class<'a>(
        &self,
        id: SymbolId,
        open: impl Fn(DocumentId) -> Option<&'a Authoring>,
    ) -> Option<ImportedClass<'a>> {
        let import = self.symbols.import(id)?;
        let Some(source) = open(import.document) else {
            return Some(ImportedClass::Unavailable);
        };
        let Some(class) = source.symbols.class(import.symbol) else {
            return Some(ImportedClass::Missing);
        };
        let mut members = Vec::new();
        let mut lineage = Vec::new();
        let mut at = (source, class.id);
        let mut complete = false;
        for _ in 0..MAX_DOCUMENTS {
            let (document, first) = at;
            let mut base = None;
            for step in document.symbols.lineage(first) {
                if (document.id, step) != (source.id, class.id) {
                    lineage.push(Origin {
                        document: document.id,
                        symbol: step,
                    });
                }
                document.usable_members(step, &mut members);
                base = document.symbols.class(step).and_then(|item| item.base);
            }
            let Some(base) = base else {
                complete = true;
                break;
            };
            let next = document.symbols.import(base).and_then(|next| {
                let other = open(next.document)?;
                Some((other, other.symbols.class(next.symbol)?.id))
            });
            match next {
                Some(next) => at = next,
                None => break,
            }
        }
        Some(ImportedClass::Resolved {
            name: &class.name,
            lineage,
            members,
            complete,
        })
    }

    fn usable_members<'a>(&'a self, class: SymbolId, members: &mut Vec<Member<'a>>) {
        let mut add = |id, name: &'a str, visibility, kind| {
            let hidden = members.iter().any(|member| member.name == name);
            if visibility != Visibility::Private && !hidden {
                members.push(Member {
                    id,
                    name,
                    visibility,
                    kind,
                    document: self,
                });
            }
        };
        let symbols = &self.symbols;
        for variable in &symbols.variables {
            if variable.scope == Scope::Class(class) {
                let kind = MemberKind::Variable(variable.ty());
                add(variable.id, &variable.name, variable.visibility, kind);
            }
        }
        for function in &symbols.functions {
            if function.owner == Some(class)
                && let Some(name) = self.name(function.graph)
            {
                let kind = MemberKind::Function;
                add(function.id, unqualified(name), function.visibility, kind);
            }
        }
        for signal in &symbols.signals {
            if signal.owner == Some(class) {
                add(
                    signal.id,
                    &signal.name,
                    signal.visibility,
                    MemberKind::Signal,
                );
            }
        }
    }
}
