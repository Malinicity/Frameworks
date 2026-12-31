//! Holding again what other documents declare, once it changed there.

use super::{Authoring, Code, Loans, Plan, Refactor, StructureError};
use crate::document::DocumentId;
use crate::graph::{GraphError, SymbolId};
use crate::semantic::Source;
use std::collections::BTreeMap;

/// What becomes of a loan that is taken without being asked.
pub enum Retake {
    /// The step that takes it.
    Step(Box<Plan>),
    /// It would remove nodes, connections or values, so it waits for the author.
    Waits,
    /// An earlier step brought it too.
    Nothing,
}

impl Authoring {
    /// The types, macros and tables of other documents that changed where they
    /// are declared, as `open` supplies them: one loan for each document. What
    /// cannot be supplied or lent stays as it is held, and its diagnostic says
    /// so.
    pub fn stale_loans<'a>(
        &self,
        open: impl Fn(DocumentId) -> Option<&'a Authoring>,
    ) -> Vec<Loans> {
        let mut wanted: BTreeMap<DocumentId, Vec<SymbolId>> = BTreeMap::new();
        for (code, id) in self.outdated(&open) {
            if code != Code::StaleImport {
                continue;
            }
            if let Some(origin) = self.symbols.origin(id) {
                wanted
                    .entry(origin.document)
                    .or_default()
                    .push(origin.symbol);
            }
        }
        let lent = wanted.into_iter();
        lent.filter_map(|(document, ids)| open(document)?.lend(&ids).ok())
            .collect()
    }

    /// The columns this document still holds of structures that no longer have them where
    /// they are declared, as `open` supplies them: each as `Structure.column`, with the
    /// identity the structure has here.
    pub fn removed_columns<'a>(
        &self,
        open: impl Fn(DocumentId) -> Option<&'a Authoring>,
    ) -> Vec<(SymbolId, String)> {
        let mut found = Vec::new();
        for held in &self.symbols.structures {
            let Source::Elsewhere { origin, parts } = &held.source else {
                continue;
            };
            let lender = open(origin.document);
            let Some(lent) = lender.and_then(|other| other.symbols.structure(origin.symbol)) else {
                continue;
            };
            let gone = |part: &SymbolId| lent.fields.iter().all(|field| field.id != *part);
            let lost = held.fields.iter().zip(parts).filter(|(_, part)| gone(part));
            found
                .extend(lost.map(|(field, _)| (held.id, [&*held.name, ".", &field.name].concat())));
        }
        found
    }

    /// What taking `loan` without being asked does: the one rule of it.
    pub fn retake(&self, loan: Loans) -> Result<Retake, StructureError> {
        match self.plan(&Refactor::Borrow(Box::new(loan))) {
            Ok(plan) if plan.impact().is_destructive() => Ok(Retake::Waits),
            Ok(plan) => Ok(Retake::Step(Box::new(plan))),
            Err(StructureError::Graph(GraphError::NoChange)) => Ok(Retake::Nothing),
            Err(error) => Err(error),
        }
    }

    /// Take `loans` without being asked, each as one step of history, keeping
    /// the identities held here. Whether anything changed.
    ///
    /// A loan that would remove nodes, connections or values is left for the
    /// author to take, and its diagnostic stays. One that is refused changes
    /// nothing and does not stop the rest; the first refusal is returned.
    pub fn take_again(&mut self, loans: Vec<Loans>) -> Result<bool, StructureError> {
        let mut changed = false;
        let mut refused = None;
        for loan in loans {
            let taken = self.retake(loan).and_then(|retake| match retake {
                Retake::Step(plan) => self.commit(*plan).map(|_| true),
                Retake::Waits | Retake::Nothing => Ok(false),
            });
            match taken {
                Ok(taken) => changed |= taken,
                Err(error) => refused = refused.or(Some(error)),
            }
        }
        refused.map_or(Ok(changed), Err)
    }
}
