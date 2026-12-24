//! Resolving a class that another document declares.
//!
//! An import stores two identities. Whoever looks at it supplies the documents
//! that are available; nothing is searched for on disk and nothing is loaded.

use super::Authoring;
use crate::document::DocumentId;
use crate::graph::{DataType, SymbolId};
use crate::semantic::{Access, Origin, Purity, Scope, Visibility, unqualified};

/// Documents one program may be made of.
pub const MAX_DOCUMENTS: usize = 256;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MemberKind {
    Variable(DataType),
    /// A value that belongs to no object.
    Constant,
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
    /// A widget of another document, of which only instances are made.
    Widget {
        /// What the widget is called now.
        name: &'a str,
    },
    Resolved {
        /// What the class is called now.
        name: &'a str,
        /// The classes it inherits from, nearest first.
        lineage: Vec<Origin>,
        /// The engine classes it inherits from, nearest first. Empty when none
        /// of its classes names one.
        roots: Vec<Box<str>>,
        /// The interfaces its objects have, itself where it is one.
        implements: Vec<Origin>,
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
        let Some(symbol) = import.symbol else {
            return Some(source.library());
        };
        let Some(class) = source.symbols.class(symbol) else {
            let content = source.symbols.content(symbol);
            let widget = content.filter(|held| held.widget().is_some());
            return Some(match widget {
                Some(held) => ImportedClass::Widget { name: &held.name },
                None => ImportedClass::Missing,
            });
        };
        let mut members = Vec::new();
        let mut lineage = Vec::new();
        let mut roots = Vec::new();
        let mut implements = Vec::new();
        if source.symbols.is_interface(class.id) {
            implements.extend(import.origin());
        }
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
                for held in document.symbols.interfaces(step) {
                    let origin = match document.symbols.import(held) {
                        Some(import) => import.origin(),
                        None => Some(Origin {
                            document: document.id,
                            symbol: held,
                        }),
                    };
                    implements.extend(origin);
                }
                base = document.symbols.class(step).and_then(|item| item.base);
            }
            let Some(base) = base else {
                complete = true;
                break;
            };
            if document.symbols.native(base).is_some() {
                let names = document.symbols.engine_lineage(base);
                roots.extend(names.into_iter().map(Box::from));
                complete = true;
                break;
            }
            let next = document.symbols.import(base).and_then(|next| {
                let other = open(next.document)?;
                Some((other, other.symbols.class(next.symbol?)?.id))
            });
            match next {
                Some(next) => at = next,
                None => break,
            }
        }
        Some(ImportedClass::Resolved {
            name: &class.name,
            lineage,
            roots,
            implements,
            members,
            complete,
        })
    }

    /// The public functions and constants that belong to no class.
    fn library(&self) -> ImportedClass<'_> {
        let functions = self.symbols.functions.iter();
        let free =
            functions.filter(|held| held.owner.is_none() && held.visibility == Visibility::Public);
        let constants = self.symbols.variables.iter();
        let constants = constants.filter(|held| {
            let shown = held.visibility == Visibility::Public;
            shown && held.scope == Scope::Member && held.access == Access::ReadOnly
        });
        let constants = constants.map(|held| Member {
            id: held.id,
            name: &held.name,
            visibility: held.visibility,
            kind: MemberKind::Constant,
            document: self,
        });
        let members = free.filter_map(|held| {
            Some(Member {
                id: held.id,
                name: self.name(held.graph)?,
                visibility: held.visibility,
                kind: MemberKind::Function,
                document: self,
            })
        });
        ImportedClass::Resolved {
            name: self.symbols.settings.library(),
            lineage: Vec::new(),
            roots: Vec::new(),
            implements: Vec::new(),
            members: members.chain(constants).collect(),
            complete: true,
        }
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
                && function.purity != Purity::Waits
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
