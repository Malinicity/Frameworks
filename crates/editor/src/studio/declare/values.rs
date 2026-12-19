//! Giving a variable or a constant in front the value that is typed.

use crate::studio::Studio;
use visual::authoring::Refactor;
use visual::graph::{DataType, Edit, Kind, Literal};

impl Studio {
    pub(super) fn commit_default(&mut self) {
        let Some(document) = self.workspace.document() else {
            return;
        };
        let Some(id) = self.declarations.selected() else {
            return;
        };
        let Some(variable) = document.authoring().symbols().variable(id) else {
            return;
        };
        let symbols = document.authoring().symbols();
        match symbols.parse_value(variable.ty(), &self.declarations.value) {
            Ok(value) => {
                self.refactor(&Refactor::SetDefault { id, value }, "Default changed");
            }
            Err(error) => self.refuse(error.message()),
        }
    }

    pub(super) fn commit_null(&mut self) {
        let Some(document) = self.workspace.document() else {
            return;
        };
        let Some(id) = self.declarations.selected() else {
            return;
        };
        let symbols = document.authoring().symbols();
        let Some(DataType::Object(class)) = symbols.variable(id).map(|item| item.ty()) else {
            return;
        };
        let value = Literal::Null(class);
        self.refactor(&Refactor::SetDefault { id, value }, "Default changed");
    }

    pub(super) fn commit_literal(&mut self) {
        let Some(node) = self
            .selected()
            .and_then(|id| self.session().graph().node(id))
        else {
            return;
        };
        let Kind::Literal(ty) = node.kind() else {
            return;
        };
        let id = node.id();
        let Some(document) = self.workspace.document() else {
            return;
        };
        let symbols = document.authoring().symbols();
        match symbols.parse_value(ty, &self.declarations.node_value) {
            Ok(value) if node.literal() == Some(&value) => {}
            Ok(value) => {
                let revision = self.session().revision();
                self.commit(revision, Edit::Literal(id, value));
            }
            Err(error) => self.refuse(error.message()),
        }
    }
}
