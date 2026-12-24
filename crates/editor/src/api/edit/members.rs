//! Adding an entry of the stored catalog to a graph, as the Palette does it.

use super::super::catalog::{find, open, seen};
use super::super::contract::{Code, Refusal};
use super::batch::{Batch, Made};
use crate::studio::offers::Deed;
use visual::authoring::{Refactor, Use};
use visual::document::GraphId;
use visual::graph::{Position, SymbolId};

impl Batch<'_> {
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
