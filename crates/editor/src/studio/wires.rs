//! Edits that start on a wire or a pin and need more than one connection to
//! change: each is performed as a single step, after a choice where there is
//! one to make.

use super::reference::{Deed, Pick, Seen, picks};
use super::view::panels::{answers, value_kinds};
use super::{GraphTab, RightTab, Studio};
use iced::Point;
use visual::graph::{
    End, Endpoint, GraphError, Kind, Link, NodeId, Operation, Position, Revision, Rewire,
};

/// Where on the graph and on the screen an operation was asked for.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub position: Position,
    pub screen: Point,
}

#[derive(Clone, Copy, Debug)]
pub enum WireAct {
    /// A wire dragged from a pin was released where there is no node.
    Released {
        tab: GraphTab,
        revision: Revision,
        endpoint: Endpoint,
        output: bool,
        place: Place,
    },
    /// A wire was released on a pin whose type does not take it.
    Refused {
        tab: GraphTab,
        revision: Revision,
        from: Endpoint,
        to: Endpoint,
        place: Place,
    },
    /// Every connection of one pin goes to another pin of the same side.
    Transfer {
        tab: GraphTab,
        revision: Revision,
        from: Endpoint,
        output: bool,
        to: Endpoint,
    },
    /// A connection is split by a node that passes it on unchanged.
    Reroute {
        tab: GraphTab,
        revision: Revision,
        link: Link,
        place: Place,
    },
    /// A node is to be chosen and put into a connection.
    Insert {
        tab: GraphTab,
        revision: Revision,
        link: Link,
        place: Place,
    },
    /// A node is to be removed with its neighbours joined.
    Bridge(NodeId, Place),
    /// One of the choices on offer was taken.
    Choose(usize),
}

#[derive(Debug)]
pub(super) struct Choice {
    pub label: String,
    /// Where it comes from, when that is not the language.
    pub note: String,
    pub kind: Option<Kind>,
    rewire: Rewire,
    /// A member of the engine.
    pick: Option<Pick>,
}

impl Choice {
    /// What it does, when the engine says so.
    pub fn help(&self) -> &str {
        self.pick.as_ref().map_or("", |pick| &*pick.help)
    }
}

/// Choices waiting for an answer. They belong to one revision of one graph.
#[derive(Debug)]
pub(super) struct Offer {
    tab: GraphTab,
    revision: Revision,
    pub place: Place,
    pub title: &'static str,
    /// What the author types to narrow the choices, where they can.
    pub search: String,
    /// The pin a new node is to be connected to, and whether it is an output.
    pub wire: Option<(Endpoint, bool)>,
    kinds: Vec<(String, Kind)>,
    links: Vec<(End, End)>,
    pub choices: Vec<Choice>,
}

impl Offer {
    /// Whether typing finds among the choices.
    pub const fn narrows(&self) -> bool {
        !self.links.is_empty()
    }
}

/// Most choices built at once; typing narrows them.
const MOST: usize = 80;

impl Studio {
    pub(super) fn wire(&mut self, act: WireAct) {
        let outcome = match act {
            WireAct::Choose(index) => self.take_offer(index),
            WireAct::Released {
                tab,
                revision,
                endpoint,
                output,
                place,
            } => self.at(tab, revision).and_then(|()| {
                let choices = self
                    .fitting(|document, graph, kind| document.fits(graph, kind, endpoint, output));
                let end = End::At(endpoint);
                let link = if output {
                    (end, End::Placed)
                } else {
                    (End::Placed, end)
                };
                self.propose(place, "Add and connect", choices, &[link])?;
                if let Some(offer) = &mut self.offer {
                    offer.wire = Some((endpoint, output));
                }
                self.seek_offer(None);
                Ok(())
            }),
            WireAct::Refused {
                tab,
                revision,
                from,
                to,
                place,
            } => self
                .at(tab, revision)
                .and_then(|()| self.convert(from, to, place)),
            WireAct::Insert {
                tab,
                revision,
                link,
                place,
            } => self.at(tab, revision).and_then(|()| {
                let choices = self.fitting(|document, graph, kind| {
                    document.fits(graph, kind, link.from, true)
                        && document.fits(graph, kind, link.to, false)
                });
                let links = [
                    (End::At(link.from), End::Placed),
                    (End::Placed, End::At(link.to)),
                ];
                self.propose(place, "Insert into connection", choices, &links)
            }),
            WireAct::Reroute {
                tab,
                revision,
                link,
                place,
            } => self
                .at(tab, revision)
                .and_then(|()| self.reroute(link, place)),
            WireAct::Transfer {
                tab,
                revision,
                from,
                output,
                to,
            } => self.at(tab, revision).and_then(|()| {
                let graph = self.session().graph();
                let rewire = Rewire::default().moving(graph, from, output, to);
                if rewire.link.is_empty() {
                    return Err(GraphError::NoChange);
                }
                self.rewire(None, &rewire)
            }),
            WireAct::Bridge(node, place) => self.offer_bridge(node, place),
        };
        if let Err(error) = outcome {
            self.status = error.message();
        }
    }

    fn at(&self, tab: GraphTab, revision: Revision) -> Result<(), GraphError> {
        if tab == self.workspace.active && revision == self.session().revision() {
            Ok(())
        } else {
            Err(GraphError::StaleRevision)
        }
    }

    /// The kinds that can be placed here and pass `admits`, with their names.
    fn fitting(
        &self,
        admits: impl Fn(&visual::authoring::Authoring, visual::document::GraphId, Kind) -> bool,
    ) -> Vec<(String, Kind)> {
        let Some(document) = self.workspace.document() else {
            return Vec::new();
        };
        let authoring = document.authoring();
        let graph = self.workspace.active.graph();
        let catalog = Kind::OFFERED.into_iter().chain(Kind::GENERAL);
        let catalog = catalog.map(|kind| (String::from(kind.contract().title()), kind));
        let values = value_kinds(authoring.symbols());
        let kinds = catalog.chain(self.declared_kinds(authoring)).chain(values);
        kinds
            .filter(|(_, kind)| admits(authoring, graph, *kind))
            .collect()
    }

    fn propose(
        &mut self,
        place: Place,
        title: &'static str,
        kinds: Vec<(String, Kind)>,
        links: &[(End, End)],
    ) -> Result<(), GraphError> {
        if kinds.is_empty() && self.reference.held().is_none() {
            self.status = "No node available here takes that connection";
            return Ok(());
        }
        self.offer = Some(Offer {
            tab: self.workspace.active,
            revision: self.session().revision(),
            place,
            title,
            search: String::new(),
            wire: None,
            kinds,
            links: Vec::from(links),
            choices: Vec::new(),
        });
        self.seek_offer(None);
        Ok(())
    }

    /// Whether a menu with a search of its own is open.
    pub(super) fn narrows(&self) -> bool {
        self.offer.as_ref().is_some_and(Offer::narrows)
    }

    /// Build again the choices on offer, for `text` if it is given.
    pub(super) fn seek_offer(&mut self, text: Option<String>) {
        let Some(mut offer) = self.offer.take() else {
            return;
        };
        // One way to join what is left has nothing to choose among.
        if offer.links.is_empty() {
            self.offer = Some(offer);
            return;
        }
        if let Some(text) = text {
            offer.search = text;
        }
        let kinds = offer.kinds.iter();
        let kinds = kinds.filter(|(label, kind)| answers(label, kind.category(), &offer.search));
        let choice = |(label, kind): &(String, Kind)| Choice {
            label: label.clone(),
            note: String::new(),
            kind: Some(*kind),
            rewire: Rewire {
                link: offer.links.clone(),
                ..Rewire::default()
            },
            pick: None,
        };
        let mut choices: Vec<Choice> = kinds.map(choice).collect();
        // A member the document already declares is offered once, by that declaration.
        let listed = |pick: &Pick| match &pick.deed {
            Deed::Use(member, usage) => self
                .authoring()
                .and_then(|authoring| authoring.held_use(member, *usage))
                .is_some_and(|kind| choices.iter().any(|held| held.kind == Some(kind))),
            _ => false,
        };
        let mut picks = self.wired_picks(&offer);
        picks.retain(|pick| !listed(pick));
        let picks = picks.into_iter().map(|mut pick| Choice {
            label: std::mem::take(&mut pick.label),
            note: std::mem::take(&mut pick.owner),
            kind: None,
            rewire: Rewire::default(),
            pick: Some(pick),
        });
        choices.extend(picks);
        choices.truncate(MOST);
        offer.choices = choices;
        self.offer = Some(offer);
    }

    /// What the engine offers for the wire of `offer`.
    fn wired_picks(&self, offer: &Offer) -> Vec<Pick> {
        let held = self.reference.held().zip(self.authoring());
        let (Some((held, authoring)), Some((endpoint, output))) = (held, offer.wire) else {
            return Vec::new();
        };
        let node = self.session().graph().node(endpoint.node);
        let ty = node.and_then(|node| {
            if output {
                node.output_type(endpoint.pin)
            } else {
                node.input_type(endpoint.pin)
            }
        });
        let seen = Seen {
            symbols: authoring.symbols(),
            writing: self.writing(),
            inspected: None,
            wire: ty.map(|ty| (ty, output)),
        };
        picks(held, &seen, &offer.search)
    }

    fn convert(&mut self, from: Endpoint, to: Endpoint, place: Place) -> Result<(), GraphError> {
        // The registered conversions. Each one is offered, never applied on
        // its own: one can lose precision, the others fault when the value
        // does not fit.
        let converters = self.fitting(|document, graph, kind| {
            conversion_risk(kind).is_some()
                && document.fits(graph, kind, from, true)
                && document.fits(graph, kind, to, false)
        });
        if converters.is_empty() {
            return Err(GraphError::IncompatibleType);
        }
        let kinds = converters.into_iter();
        let kinds = kinds.map(|(name, kind)| (conversion_label(&name, kind), kind));
        let links = [(End::At(from), End::Placed), (End::Placed, End::At(to))];
        self.propose(place, "Convert", kinds.collect(), &links)
    }

    fn reroute(&mut self, link: Link, place: Place) -> Result<(), GraphError> {
        let ty = self.session().graph().stored_type(link.from, link.to)?;
        let kind = match ty {
            visual::graph::ValueType::Execution => Kind::Relay(None),
            visual::graph::ValueType::Data(data) => Kind::Relay(Some(data)),
            visual::graph::ValueType::Unknown => return Err(GraphError::Unresolved),
        };
        let rewire = Rewire {
            link: Vec::from([
                (End::At(link.from), End::Placed),
                (End::Placed, End::At(link.to)),
            ]),
            ..Rewire::default()
        };
        self.rewire(Some((kind, place.position)), &rewire)
    }

    fn offer_bridge(&mut self, node: NodeId, place: Place) -> Result<(), GraphError> {
        let graph = self.session().graph();
        let Some(rewire) = graph.bypass(node) else {
            self.status = "Removing this node leaves no single way to reconnect it";
            return Ok(());
        };
        let title = |end: &End| match end {
            End::At(endpoint) => graph.node(endpoint.node).map(|node| node.title()),
            End::Placed => None,
        };
        let mut label = String::from("Connect ");
        if let Some((from, to)) = rewire.link.first() {
            label.push_str(title(from).ok_or(GraphError::MissingNode)?);
            label.push_str(" → ");
            label.push_str(title(to).ok_or(GraphError::MissingNode)?);
        }
        self.offer = Some(Offer {
            tab: self.workspace.active,
            revision: self.session().revision(),
            place,
            title: "Delete and reconnect",
            search: String::new(),
            wire: None,
            kinds: Vec::new(),
            links: Vec::new(),
            choices: Vec::from([Choice {
                label,
                note: String::new(),
                kind: None,
                rewire,
                pick: None,
            }]),
        });
        Ok(())
    }

    fn take_offer(&mut self, index: usize) -> Result<(), GraphError> {
        let mut offer = self.offer.take().ok_or(GraphError::StaleRevision)?;
        self.at(offer.tab, offer.revision)?;
        if index >= offer.choices.len() {
            return Err(GraphError::StaleRevision);
        }
        let choice = offer.choices.swap_remove(index);
        if let Some(pick) = choice.pick {
            self.take_pick(pick, Some(offer.place.position), offer.wire);
            return Ok(());
        }
        let place = choice.kind.map(|kind| (kind, offer.place.position));
        self.rewire(place, &choice.rewire)
    }

    pub(super) fn rewire(
        &mut self,
        place: Option<(Kind, Position)>,
        rewire: &Rewire,
    ) -> Result<(), GraphError> {
        let revision = self.session().revision();
        let placed = self.workspace.edit()?.rewire(revision, place, rewire)?;
        if let Some(id) = placed {
            self.select(Some(id));
            self.right = RightTab::Inspector;
        } else {
            self.refresh_selection();
        }
        self.status = "Connections updated";
        Ok(())
    }
}

mod settled;
#[cfg(test)]
mod tests;

/// What a conversion may do to a value, for the kinds that are one.
const fn conversion_risk(kind: Kind) -> Option<&'static str> {
    Some(match kind {
        Kind::ToFloat => " · may lose precision",
        Kind::Truncate | Kind::Floor | Kind::Ceiling | Kind::Round => {
            " · faults when it does not fit"
        }
        Kind::Collection(Operation::ToInteger | Operation::ToFloat, _) => {
            " · zero when it is not a number"
        }
        Kind::Collection(Operation::Show | Operation::ToName | Operation::ToPath, _) => {
            " · makes a text each time"
        }
        _ => return None,
    })
}

fn conversion_label(name: &str, kind: Kind) -> String {
    let name = name.strip_suffix(" (Pure)").map_or(name, |name| name);
    let risk = conversion_risk(kind).map_or("", |risk| risk);
    [name, risk].concat()
}
