//! Using what the engine declares: placing a node over a member, and bringing
//! the members a document holds up to date with a catalog.

use super::plan::Draft;
use super::taken::{same_effects, same_form};
use super::{Authoring, StructureError};
use crate::catalog::{Availability, Catalog, Entry, Offer};
use crate::document::GraphId;
use crate::graph::{
    Endpoint, GraphError, Kind, Listen, NodeTemplate, Pin, Position, Rewrite, SymbolId, Tie, Wire,
};
use crate::semantic::Route;

/// What an author does with a member they choose.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Usage {
    Get,
    Set,
    Call,
    Emit,
    Handler,
    Await,
    /// Join a signal to a function, undo it or ask.
    Listen(Tie),
}

impl Usage {
    const fn kind(self, id: SymbolId) -> Kind {
        match self {
            Self::Get => Kind::Get(id),
            Self::Set => Kind::Set(id),
            Self::Call => Kind::Call(id),
            Self::Emit => Kind::Emit(id),
            Self::Handler => Kind::Handler(id),
            Self::Await => Kind::Await(id),
            Self::Listen(tie) => Kind::Listen(Listen {
                tie,
                signal: id,
                method: None,
            }),
        }
    }
}

/// A node over a native member, and what it is connected to.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Use {
    pub offer: Offer,
    pub usage: Usage,
    pub graph: GraphId,
    pub position: Position,
    /// A pin the new node is connected to, and whether it is an output.
    pub wire: Option<(Endpoint, bool)>,
}

/// How a native member a document holds differs from a catalog.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Drift {
    /// It is there with another signature.
    Changed(Box<Offer>),
    /// It is not there, or can no longer be used.
    Gone,
}

impl Authoring {
    pub(super) fn take_native(&self, offer: &Offer) -> Result<Draft, StructureError> {
        let mut draft = self.draft();
        let id = draft.take(offer)?;
        if draft.symbols == self.symbols {
            return Err(GraphError::NoChange.into());
        }
        draft.outcome.symbol = Some(id);
        Ok(draft)
    }

    /// The node `usage` of `offer` would place, if the document already holds that member.
    pub fn held_use(&self, offer: &Offer, usage: Usage) -> Option<Kind> {
        let (name, ..) = offer.member.as_ref()?;
        let mut natives = self.symbols.natives.iter();
        let native = natives.find(|held| held.name == offer.owner.name)?;
        let mut members = native.members.iter();
        let member = members.find(|held| held.name == *name && held.route != Route::Stated)?;
        Some(usage.kind(member.id))
    }

    /// Take a member and place a node that uses it, connected, as one step.
    pub(super) fn use_native(&self, wanted: &Use) -> Result<Draft, StructureError> {
        let mut draft = self.draft();
        let id = draft.take(&wanted.offer)?;
        let kind = wanted.usage.kind(id);
        let contract = draft.symbols.contract(kind, |id| self.name(id));
        let contract = contract.ok_or(StructureError::Unavailable)?;
        draft.symbols.visible(kind, wanted.graph)?;
        let mut rewrite = Rewrite::default();
        if let Some((endpoint, output)) = wanted.wire {
            let session = self
                .session(wanted.graph)
                .ok_or(GraphError::StaleRevision)?;
            let graph = session.graph();
            let node = graph.node(endpoint.node).ok_or(GraphError::MissingNode)?;
            let far = if output {
                node.output_type(endpoint.pin)
            } else {
                node.input_type(endpoint.pin)
            };
            let far = far.ok_or(GraphError::InvalidPin)?;
            let nominals = draft.symbols.nominals();
            let pins = if output {
                contract.inputs()
            } else {
                contract.outputs()
            };
            let fits = |pin: &&crate::graph::PinSpec| {
                let carried = if output {
                    nominals.carried(far, pin.ty)
                } else {
                    nominals.carried(pin.ty, far)
                };
                carried.is_ok()
            };
            // An object goes to what it is asked of before being a parameter.
            let target = pins.iter().filter(|pin| pin.pin == Pin::Target);
            let pin = target.chain(pins).find(fits);
            let pin = pin.ok_or(GraphError::IncompatibleType)?;
            let placed = Wire::Inserted(0, pin.pin);
            let existing = Wire::Existing(endpoint);
            if output {
                rewrite.connect.push((existing, placed));
            } else {
                if let Some(from) = node.incoming_from(endpoint.pin) {
                    rewrite.disconnect.push((from, endpoint));
                }
                rewrite.connect.push((placed, existing));
            }
        }
        let template = NodeTemplate::resolved(kind, wanted.position, contract);
        rewrite.insert.push(template);
        draft.rewrites.push((wanted.graph, rewrite));
        draft.outcome.symbol = Some(id);
        draft.outcome.graph = Some(wanted.graph);
        Ok(draft)
    }

    pub(super) fn update_natives(&self, offers: &[Offer]) -> Result<Draft, StructureError> {
        let mut draft = self.draft();
        for offer in offers {
            draft.restate(&offer.owner);
            draft.take(offer)?;
        }
        if draft.symbols == self.symbols {
            return Err(GraphError::NoChange.into());
        }
        Ok(draft)
    }

    /// The classes this document took that `catalog` states otherwise under
    /// the same name: another file, base or way of holding them.
    pub fn restated(&self, catalog: &Catalog) -> Vec<Offer> {
        let natives = self.symbols.natives.iter();
        let otherwise = natives.filter(|held| {
            catalog.owner(&held.name).is_some_and(|found| {
                found.sort != held.sort
                    || found.holding != held.holding
                    || found.lineage != held.lineage
            })
        });
        otherwise
            .filter_map(|held| catalog.offer_class(&held.name))
            .collect()
    }

    /// The native members this document holds that `catalog` states otherwise.
    pub fn drifted(&self, catalog: &Catalog) -> Vec<(SymbolId, Drift)> {
        let mut drifted = Vec::new();
        for native in &self.symbols.natives {
            let owner = catalog.owner(&native.name);
            let members = native.members.iter();
            for member in members.filter(|held| held.route != Route::Stated) {
                let entry = owner.and_then(|owner| {
                    let mut named = owner.named(&member.name);
                    let same = |entry: &&Entry| same_form(&entry.form, &member.shape);
                    Some((owner, named.find(same)?))
                });
                let usable = entry.filter(|(_, entry)| {
                    !matches!(entry.availability, Availability::Unavailable(_))
                });
                let drift = match usable {
                    Some((_, entry))
                        if entry.revision == member.revision
                            && same_effects(&entry.form, &member.shape) =>
                    {
                        continue;
                    }
                    Some((owner, entry)) => match catalog.offer(owner, entry) {
                        Some(offer) => Drift::Changed(Box::new(offer)),
                        None => Drift::Gone,
                    },
                    None => Drift::Gone,
                };
                drifted.push((member.id, drift));
            }
        }
        drifted
    }
}
