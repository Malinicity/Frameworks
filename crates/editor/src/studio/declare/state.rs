//! What the interface holds about declarations between two messages: the one
//! being inspected, the text being typed for it, and findings derived from the
//! document. None of it is authority; all of it follows the document.

use super::shape::Form;
use super::{Part, PortEdit};
use crate::studio::Studio;
use crate::studio::workspace::Document;
use visual::authoring::{Authoring, Diagnostic, Reference};
use visual::graph::{Literal, NodeId, SymbolId};
use visual::semantic::{Symbols, unqualified};

#[derive(Default)]
pub struct Declarations {
    selected: Option<SymbolId>,
    /// Whether it was picked in the Explorer and nothing was pressed on the
    /// canvas since, so that `Delete` is for it.
    pub(in crate::studio) explored: bool,
    /// The variable being dragged onto the graph.
    pub(in crate::studio) carried: Option<SymbolId>,
    pub name: String,
    pub value: String,
    form: Option<Form>,
    /// The declared name and default the two text buffers were loaded from.
    loaded: Option<(SymbolId, Box<str>, Option<Literal>)>,
    /// The literal node `node_value` was loaded from, and the value it had.
    node: Option<(u64, visual::document::GraphId, NodeId, Literal)>,
    pub node_value: String,
    /// The name typed for the library of the document, until it is applied.
    pub library: Option<String>,
    /// What is typed to say instead of a deprecated member, until applied.
    pub note: Option<String>,
    /// The part typed of how Godot shows the inspected member.
    pub export: Option<(Part, String)>,
    /// The beginning typed for a variable the inspected class inherits.
    pub start: Option<(SymbolId, String)>,
    pub error: Option<&'static str>,
    /// The node that the next node chosen from the Palette replaces.
    pub replacing: Option<NodeId>,
    findings: Vec<Diagnostic>,
    references: Vec<Reference>,
    /// Document and change stamp the findings were derived from.
    derived: Option<(u64, u64, Option<SymbolId>)>,
    /// The same for the open documents, while imports are resolved against them.
    sources: Vec<(u64, u64)>,
}

impl Declarations {
    pub const fn selected(&self) -> Option<SymbolId> {
        self.selected
    }

    /// The declaration last picked in the Explorer, which `F2` and `Delete`
    /// act on when nothing on the canvas is selected.
    pub(in crate::studio) const fn picked(&self) -> Option<SymbolId> {
        if self.explored { self.selected } else { None }
    }

    /// Whether picking `next` drops edits that were typed and never applied.
    pub(in crate::studio) fn loses(&self, symbols: &Symbols, next: Option<SymbolId>) -> bool {
        let held = self.selected.zip(self.form.as_ref());
        held.is_some_and(|(id, form)| Some(id) != next && form.unapplied(symbols, id))
    }

    pub fn select(&mut self, symbol: Option<SymbolId>) {
        self.explored = false;
        if self.selected != symbol {
            self.selected = symbol;
            self.error = None;
            self.forget_buffers();
        }
    }

    /// Show what is declared again, dropping anything typed but not applied.
    pub fn forget_buffers(&mut self) {
        self.loaded = None;
        self.form = None;
        self.node = None;
        self.note = None;
        self.export = None;
        self.start = None;
    }

    pub const fn form(&self) -> Option<&Form> {
        self.form.as_ref()
    }

    pub fn findings(&self) -> &[Diagnostic] {
        &self.findings
    }

    pub fn references(&self) -> &[Reference] {
        &self.references
    }

    pub(super) fn edit_form(&mut self, output: bool, edit: PortEdit) {
        if let Some(form) = &mut self.form
            && let Some(refused) = form.edit(output, edit)
        {
            self.error = Some(refused);
        }
    }

    fn follow(&mut self, key: u64, authoring: &Authoring, open: &[Document]) {
        let symbols = authoring.symbols();
        let relevant: &[Document] = if symbols.imports.is_empty() {
            &[]
        } else {
            open
        };
        let sources = relevant
            .iter()
            .map(|other| (other.key(), other.authoring().stamp()));
        if !sources.clone().eq(self.sources.iter().copied()) {
            self.sources.clear();
            self.sources.extend(sources);
            self.derived = None;
        }
        if let Some(id) = self.selected
            && !symbols.declares(id)
        {
            self.select(None);
        }
        if self.derived.is_some_and(|(other, ..)| other != key) {
            self.library = None;
        }
        let derived = Some((key, authoring.stamp(), self.selected));
        if self.derived != derived {
            self.derived = derived;
            self.findings = authoring.diagnostics_with(|id| {
                let mut open = open.iter();
                Some(open.find(|other| other.id() == id)?.authoring())
            });
            self.references = match self.selected {
                Some(id) => authoring.references(id),
                None => Vec::new(),
            };
        }
        let Some(id) = self.selected else {
            return;
        };
        if let Some(variable) = symbols.variable(id) {
            let current = (id, variable.name.clone(), Some(variable.default.clone()));
            if self.loaded.as_ref() != Some(&current) {
                self.name = String::from(&*variable.name);
                self.value = symbols.value_text(&variable.default);
                self.loaded = Some(current);
            }
        }
        if let Some(name) = declared_name(authoring, id) {
            let current = (id, Box::from(name), None);
            if self.loaded.as_ref() != Some(&current) {
                self.name = String::from(name);
                self.loaded = Some(current);
            }
        }
        let same = self
            .form
            .as_ref()
            .is_some_and(|form| form.is_of(symbols, id));
        if !same {
            self.form = Form::of(symbols, id);
        }
    }
}

/// The name an author edits for a declaration that is not a variable.
pub(in crate::studio) fn declared_name(authoring: &Authoring, id: SymbolId) -> Option<&str> {
    let symbols = authoring.symbols();
    if let Some(function) = symbols.function(id) {
        return authoring.name(function.graph);
    }
    if let Some(item) = symbols.expansion(id) {
        return authoring.name(item.graph);
    }
    let name = if let Some(item) = symbols.structure(id) {
        &item.name
    } else if let Some(item) = symbols.enumeration(id) {
        &item.name
    } else if let Some(item) = symbols.signal(id) {
        &item.name
    } else if let Some(item) = symbols.class(id) {
        &item.name
    } else if let Some(item) = symbols.content(id) {
        &item.name
    } else if let Some(item) = symbols.native(id) {
        &item.name
    } else if let Some((_, member)) = symbols.native_member(id) {
        &member.name
    } else {
        &symbols.import(id)?.name
    };
    Some(name)
}

/// The name of a declaration as it is told apart from the others: that of a
/// member comes after its class.
pub(in crate::studio) fn full_name(authoring: &Authoring, id: SymbolId) -> Option<String> {
    let symbols = authoring.symbols();
    let name = match symbols.variable(id) {
        Some(variable) => &variable.name,
        None => declared_name(authoring, id)?,
    };
    let class = symbols.membership(id);
    let class = class.and_then(|(class, _)| symbols.class_name(class));
    Some(match class {
        Some(class) => [class, ".", unqualified(name)].concat(),
        None => String::from(name),
    })
}

impl Studio {
    /// Bring what the interface shows about declarations up to date. Runs
    /// after every message.
    pub(in crate::studio) fn follow_declarations(&mut self) {
        self.follow_contents();
        let Some(document) = self.workspace.document() else {
            return;
        };
        self.declarations.follow(
            document.key(),
            document.authoring(),
            self.workspace.documents(),
        );
        if self.declarations.replacing != self.selected() {
            self.declarations.replacing = None;
        }
        let tab = self.workspace.active;
        let literal = self
            .selected()
            .and_then(|id| self.workspace.session().graph().node(id))
            .and_then(|node| {
                let value = node.literal()?.clone();
                Some((tab.document(), tab.graph(), node.id(), value))
            });
        if self.declarations.node != literal {
            if let Some((.., value)) = &literal {
                let symbols = document.authoring().symbols();
                self.declarations.node_value = symbols.value_text(value);
            }
            self.declarations.node = literal;
        }
    }
}
