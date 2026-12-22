//! Drafts of the changes that concern tables and timelines.

use super::plan::Draft;
use super::{Authoring, StructureError};
use crate::graph::{GraphError, SymbolId};
use crate::semantic::{Content, Dialogue, Held, StateTree, SymbolError, Table, Timeline};

impl Authoring {
    pub(super) fn create_table(&self, of: SymbolId) -> Result<Draft, StructureError> {
        let held = self.symbols.structure(of);
        held.ok_or(StructureError::MissingSymbol)?;
        let rows = Vec::new();
        self.create_content("Table", Held::Table(Table { of, rows }))
    }

    pub(super) fn create_timeline(&self, owner: SymbolId) -> Result<Draft, StructureError> {
        self.own(owner)?;
        let held = self.symbols.class(owner);
        held.ok_or(StructureError::MissingSymbol)?;
        self.create_content("Timeline", Held::Timeline(Timeline::new(owner)))
    }

    pub(super) fn create_dialogue(&self) -> Result<Draft, StructureError> {
        self.create_content("Dialogue", Held::Dialogue(Dialogue::default()))
    }

    pub(super) fn create_state_tree(&self) -> Result<Draft, StructureError> {
        self.create_content("StateTree", Held::StateTree(StateTree::new()))
    }

    fn create_content(&self, name: &str, what: Held) -> Result<Draft, StructureError> {
        let mut draft = self.draft();
        let id = draft.allocate()?;
        let name = self.free_symbol_name(name);
        draft.symbols.contents.push(Content { id, name, what });
        draft.outcome.symbol = Some(id);
        Ok(draft)
    }

    /// Give a table other rows, or a timeline other keys, all at once. What
    /// it is about and whose it is stay.
    pub(super) fn set_content(&self, id: SymbolId, what: &Held) -> Result<Draft, StructureError> {
        let current = self.symbols.content(id);
        let current = current.ok_or(StructureError::MissingSymbol)?;
        let alike = match (&current.what, what) {
            (Held::Table(now), Held::Table(then)) => now.of == then.of,
            (Held::Timeline(now), Held::Timeline(then)) => {
                now.owner == then.owner
                    && now.next_track <= then.next_track
                    && now.next_key <= then.next_key
            }
            (Held::Dialogue(_), Held::Dialogue(_)) => true,
            (Held::StateTree(_), Held::StateTree(_)) => true,
            _ => false,
        };
        if !alike {
            return Err(SymbolError::WrongKind.into());
        }
        if current.what == *what {
            return Err(GraphError::NoChange.into());
        }
        let mut draft = self.draft();
        for held in &mut draft.symbols.contents {
            if held.id == id {
                held.what = what.clone();
                held.admit().map_err(SymbolError::Content)?;
            }
        }
        draft.outcome.symbol = Some(id);
        Ok(draft)
    }
}
