//! Adding an entry of the stored catalog to a graph, as the Palette does it, and
//! taking again what the engine changed of what a document uses.

use super::super::catalog::{find, open, seen};
use super::super::contract::{Code, Refusal};
use super::super::params::Params;
use super::batch::{Batch, Made};
use crate::studio::offers::Deed;
use visual::authoring::{Drift, Refactor, Use};
use visual::catalog::Catalog;
use visual::document::GraphId;
use visual::graph::{Position, SymbolId};

impl Batch<'_> {
    /// `update_members`: what changed in the engine is taken again under its
    /// identity, as *Update members* does, so its nodes keep their wires. What
    /// the engine no longer has stays, and its diagnostic says so.
    pub(super) fn update_members(&mut self, params: Params) -> Result<Made, Refusal> {
        params.end()?;
        let offers = match self.offers.take() {
            Some(held) => held,
            None => open(self.workspace)?,
        };
        let updated = self.take_again(offers.catalog());
        self.offers = Some(offers);
        updated.map(|()| Made::default())
    }

    fn take_again(&mut self, catalog: &Catalog) -> Result<(), Refusal> {
        // The classes first: their members are taken into them.
        let mut offers = self.held.restated(catalog);
        let changed = self.held.drifted(catalog).into_iter();
        offers.extend(changed.filter_map(|(_, drift)| match drift {
            Drift::Changed(offer) => Some(*offer),
            Drift::Gone => None,
        }));
        if offers.is_empty() {
            return Ok(());
        }
        self.settle(&Refactor::UpdateNatives(offers))
    }

    /// Do what choosing the entry `kind` does, with `class` in the Inspector.
    pub(super) fn add_member(
        &mut self,
        graph: GraphId,
        kind: &str,
        class: Option<SymbolId>,
        position: Position,
    ) -> Result<Made, Refusal> {
        let offers = match self.offers.take() {
            Some(held) => held,
            None => open(self.workspace)?,
        };
        let pick = find(&offers, &seen(self.held.symbols(), graph, class), kind);
        self.offers = Some(offers);
        match pick?.deed {
            Deed::Refused(why) => {
                let message = ["`", kind, "` cannot be added: ", why].concat();
                Err(Refusal::new(Code::EditRefused, message))
            }
            Deed::Use(offer, usage) => {
                let wanted = Use {
                    offer: *offer,
                    usage,
                    graph,
                    position,
                    wire: None,
                };
                let outcome = self.refactor(&Refactor::Use(Box::new(wanted)))?;
                Ok(Made {
                    graph: Some(graph),
                    node: outcome.node.map(|node| node.number()),
                    ..Made::default()
                })
            }
            // An override, a base or a type changes declarations.
            Deed::Refactor(refactor) => {
                let outcome = self.refactor(&refactor)?;
                Ok(Made {
                    graph: outcome.graph,
                    symbol: outcome.symbol,
                    ..Made::default()
                })
            }
        }
    }
}
