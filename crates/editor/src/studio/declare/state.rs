//! What the interface holds about declarations between two messages: the one
//! being inspected, the text being typed for it, and findings derived from the
//! document. None of it is authority; all of it follows the document.

use super::PortEdit;
use crate::studio::Studio;
use visual::authoring::{Authoring, Diagnostic, Reference};
use visual::graph::{DataType, Literal, NodeId, SymbolId};
use visual::semantic::{MAX_PORTS, Port};

/// One parameter or result as it is being typed.
#[derive(Clone, Debug)]
pub struct PortRow {
    pub id: Option<SymbolId>,
    pub name: String,
    pub ty: DataType,
    pub value: String,
}

impl PortRow {
    fn of(port: &Port) -> Self {
        Self {
            id: Some(port.id),
            name: String::from(&*port.name),
            ty: port.ty(),
            value: port.default.text(),
        }
    }
}

#[derive(Debug)]
pub struct Signature {
    pub inputs: Vec<PortRow>,
    pub outputs: Vec<PortRow>,
    /// The declared ports the rows were loaded from.
    declared: (Vec<Port>, Vec<Port>),
}

#[derive(Default)]
pub struct Declarations {
    selected: Option<SymbolId>,
    pub name: String,
    pub value: String,
    signature: Option<Signature>,
    /// The declared name and default the two text buffers were loaded from.
    loaded: Option<(SymbolId, Box<str>, Option<Literal>)>,
    /// The literal node `node_value` was loaded from, and the value it had.
    node: Option<(u64, visual::document::GraphId, NodeId, Literal)>,
    pub node_value: String,
    pub error: Option<&'static str>,
    findings: Vec<Diagnostic>,
    references: Vec<Reference>,
    /// Document and change stamp the findings were derived from.
    derived: Option<(u64, u64, Option<SymbolId>)>,
}

impl Declarations {
    pub const fn selected(&self) -> Option<SymbolId> {
        self.selected
    }

    pub fn select(&mut self, symbol: Option<SymbolId>) {
        if self.selected != symbol {
            self.selected = symbol;
            self.error = None;
            self.forget_buffers();
        }
    }

    /// Show what is declared again, dropping anything typed but not applied.
    pub fn forget_buffers(&mut self) {
        self.loaded = None;
        self.signature = None;
        self.node = None;
    }

    pub const fn signature(&self) -> Option<&Signature> {
        self.signature.as_ref()
    }

    pub fn findings(&self) -> &[Diagnostic] {
        &self.findings
    }

    pub fn references(&self) -> &[Reference] {
        &self.references
    }

    pub(super) fn edit_signature(&mut self, output: bool, edit: PortEdit) {
        let Some(signature) = &mut self.signature else {
            return;
        };
        let rows = if output {
            &mut signature.outputs
        } else {
            &mut signature.inputs
        };
        match edit {
            PortEdit::Add if rows.len() < MAX_PORTS => {
                let mut name = String::from(if output { "result" } else { "value" });
                if !rows.is_empty() {
                    name.push('_');
                    name.push_str(&(rows.len() + 1).to_string());
                }
                rows.push(PortRow {
                    id: None,
                    name,
                    ty: DataType::Integer,
                    value: Literal::default_of(DataType::Integer).text(),
                });
            }
            PortEdit::Add => self.error = Some("A function takes at most 32 of each"),
            PortEdit::Name(index, name) => {
                if let Some(row) = rows.get_mut(index) {
                    row.name = name;
                }
            }
            PortEdit::Type(index, ty) => {
                if let Some(row) = rows.get_mut(index)
                    && row.ty != ty
                {
                    row.ty = ty;
                    row.value = Literal::default_of(ty).text();
                }
            }
            PortEdit::Value(index, value) => {
                if let Some(row) = rows.get_mut(index) {
                    row.value = value;
                }
            }
            PortEdit::Remove(index) => {
                if index < rows.len() {
                    rows.remove(index);
                }
            }
            PortEdit::Raise(index) => {
                if index > 0 && index < rows.len() {
                    rows.swap(index - 1, index);
                }
            }
        }
    }

    fn follow(&mut self, key: u64, authoring: &Authoring) {
        let symbols = authoring.symbols();
        if let Some(id) = self.selected
            && symbols.variable(id).is_none()
            && symbols.function(id).is_none()
        {
            self.select(None);
        }
        let derived = Some((key, authoring.stamp(), self.selected));
        if self.derived != derived {
            self.derived = derived;
            self.findings = authoring.diagnostics();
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
                self.value = variable.default.text();
                self.loaded = Some(current);
            }
        }
        if let Some(function) = symbols.function(id) {
            let Some(name) = authoring.name(function.graph) else {
                return;
            };
            let current = (id, Box::from(name), None);
            if self.loaded.as_ref() != Some(&current) {
                self.name = String::from(name);
                self.loaded = Some(current);
            }
            let declared = self.signature.as_ref().map(|form| &form.declared);
            let same = declared.is_some_and(|(inputs, outputs)| {
                *inputs == function.inputs && *outputs == function.outputs
            });
            if !same {
                self.signature = Some(Signature {
                    inputs: function.inputs.iter().map(PortRow::of).collect(),
                    outputs: function.outputs.iter().map(PortRow::of).collect(),
                    declared: (function.inputs.clone(), function.outputs.clone()),
                });
            }
        }
    }
}

impl Studio {
    /// Bring what the interface shows about declarations up to date. Runs
    /// after every message.
    pub(in crate::studio) fn follow_declarations(&mut self) {
        let Some(document) = self.workspace.document() else {
            return;
        };
        self.declarations
            .follow(document.key(), document.authoring());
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
                self.declarations.node_value = value.text();
            }
            self.declarations.node = literal;
        }
    }
}
