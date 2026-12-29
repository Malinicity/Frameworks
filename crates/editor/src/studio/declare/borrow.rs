//! Taking what other open documents declare, and taking it again after it
//! changed there.

use crate::studio::Studio;
use visual::authoring::{Authoring, Refactor};
use visual::document::DocumentId;
use visual::graph::SymbolId;
use visual::semantic::{Import, Origin};

/// Something another document offers: a class, a type or a macro by its
/// identity there, or the functions that belong to no class.
pub type Offered = (String, DocumentId, Option<SymbolId>);

const NOT_OPEN: &str = "Open the document this comes from first";

fn offers(document: &Authoring) -> Vec<(&'static str, &str, Option<SymbolId>)> {
    let symbols = document.symbols();
    let mut offered: Vec<(&str, &str, Option<SymbolId>)> = Vec::new();
    for class in &symbols.classes {
        offered.push(("", &class.name, Some(class.id)));
    }
    for item in symbols
        .structures
        .iter()
        .filter(|held| held.source.is_here())
    {
        offered.push(("structure ", &item.name, Some(item.id)));
    }
    for item in symbols
        .enumerations
        .iter()
        .filter(|held| held.source.is_here())
    {
        offered.push(("enumeration ", &item.name, Some(item.id)));
    }
    let macros = symbols.macros.iter().filter(|held| held.source.is_here());
    for item in macros.filter(|held| held.parent.is_none()) {
        if let Some(name) = document.name(item.graph) {
            offered.push(("macro ", name, Some(item.id)));
        }
    }
    for content in &symbols.contents {
        if content.table().is_some_and(|held| held.source.is_here()) {
            offered.push(("table ", &content.name, Some(content.id)));
        }
    }
    if symbols.functions.iter().any(|held| held.owner.is_none()) {
        offered.push(("functions of ", symbols.settings.library(), None));
    }
    offered
}

impl Studio {
    fn opened(&self, id: DocumentId) -> Option<&Authoring> {
        let mut open = self.workspace.documents().iter();
        Some(open.find(|other| other.id() == id)?.authoring())
    }

    /// What the other open documents declare and this one does not refer to
    /// yet, each with a label naming it and its document.
    pub(in crate::studio) fn importable(&self) -> Vec<Offered> {
        let Some(document) = self.workspace.document() else {
            return Vec::new();
        };
        let symbols = document.authoring().symbols();
        let held = symbols.borrowed();
        let mut offered = Vec::new();
        let others = self.workspace.documents().iter();
        for other in others.filter(|other| other.id() != document.id()) {
            let from = other.id();
            for (sort, name, id) in offers(other.authoring()) {
                let known = match id {
                    Some(symbol) => {
                        let origin = Origin {
                            document: from,
                            symbol,
                        };
                        held.iter().any(|(_, known)| *known == origin)
                    }
                    None => {
                        let library =
                            |held: &Import| held.document == from && held.symbol.is_none();
                        symbols.imports.iter().any(library)
                    }
                };
                if !known {
                    let label = ["+  Import ", sort, name, "  · ", other.name()].concat();
                    offered.push((label, from, id));
                }
            }
        }
        offered
    }

    pub(super) fn import(&mut self, document: DocumentId, symbol: Option<SymbolId>) {
        let Some(source) = self.opened(document) else {
            return self.refuse(NOT_OPEN);
        };
        let refactor = match symbol {
            None => Refactor::ImportLibrary {
                document,
                name: source.symbols().settings.library().into(),
            },
            Some(symbol) => match source.symbols().class(symbol) {
                Some(class) => Refactor::Import {
                    document,
                    symbol,
                    name: String::from(&*class.name),
                },
                None => match source.lend(&[symbol]) {
                    Ok(loans) => Refactor::Borrow(Box::new(loans)),
                    Err(error) => return self.refuse(error.message()),
                },
            },
        };
        if let Some(id) = self.refactor(&refactor, "Imported") {
            self.inspect_symbol(id);
        }
    }

    /// Take the members of an import as they are now; with `types`, also the
    /// types of other documents those need.
    pub(super) fn take_members(&mut self, id: SymbolId, types: bool) {
        let Some(document) = self.workspace.document() else {
            return;
        };
        let authoring = document.authoring();
        let interface = if types {
            authoring.interface_with_types(id, |wanted| self.opened(wanted))
        } else {
            authoring.interface_of(id, |wanted| self.opened(wanted))
        };
        let Some(interface) = interface else {
            return self
                .refuse("Open the document this class comes from and the ones it inherits from");
        };
        let import = authoring.symbols().import(id);
        if !types && import.is_some_and(|import| interface.matches(import)) {
            self.status = "The members of this class are up to date";
            return;
        }
        let refactor = Refactor::UpdateImport { id, interface };
        self.refactor(&refactor, "Members taken from the class");
    }

    /// Hold a type or a macro of another document as it is there now.
    pub(super) fn take_again(&mut self, id: SymbolId) {
        let Some(document) = self.workspace.document() else {
            return;
        };
        let Some(origin) = document.authoring().symbols().origin(id) else {
            return;
        };
        let Some(source) = self.opened(origin.document) else {
            return self.refuse(NOT_OPEN);
        };
        match source.lend(&[origin.symbol]) {
            Ok(loans) => {
                self.refactor(&Refactor::Borrow(Box::new(loans)), "Taken again");
            }
            Err(error) => self.refuse(error.message()),
        }
    }
}
