//! Drafts of the changes that concern tables and timelines.

use super::plan::Draft;
use super::{Authoring, StructureError};
use crate::graph::{GraphError, SymbolId};
use crate::semantic::{
    Content, ContentError, Dialogue, Held, Query, StateTree, SymbolError, Table, Timeline,
};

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

    pub(super) fn create_query(&self) -> Result<Draft, StructureError> {
        self.create_content("Query", Held::Query(Query::default()))
    }

    fn create_content(&self, name: &str, what: Held) -> Result<Draft, StructureError> {
        let what = numbered(what, None)?;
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
            (Held::Query(_), Held::Query(_)) => true,
            _ => false,
        };
        if !alike {
            return Err(SymbolError::WrongKind.into());
        }
        let what = numbered(what.clone(), Some(&current.what))?;
        if current.what == what {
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

/// `what` with every part that has no identity given one. The counter of what
/// it replaces never goes back, so a spent identity is not given again.
fn numbered(mut what: Held, before: Option<&Held>) -> Result<Held, StructureError> {
    let spent = match &mut what {
        Held::StateTree(tree) => {
            if let Some(Held::StateTree(now)) = before {
                tree.issued = tree.issued.max(now.issued);
            }
            (!tree.number()).then_some(ContentError::StateId)
        }
        Held::Query(query) => {
            if let Some(Held::Query(now)) = before {
                query.issued = query.issued.max(now.issued);
            }
            (!query.number()).then_some(ContentError::QueryId)
        }
        Held::Table(_) | Held::Timeline(_) | Held::Dialogue(_) => None,
    };
    match spent {
        Some(error) => Err(SymbolError::Content(error).into()),
        None => Ok(what),
    }
}
