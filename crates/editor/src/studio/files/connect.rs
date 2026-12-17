//! Keyboard access to the graph: walking its nodes, walking the graphs of the
//! document and connecting two selected nodes from a list of valid pin pairs.

use super::Dialog;
use crate::graph::CameraAction;
use crate::studio::workspace::GraphTab;
use crate::studio::{Message, Studio};
use iced::Task;
use visual::graph::{Edit, Endpoint, NodeId, Revision};

#[derive(Clone, Debug)]
pub struct Offer {
    from: Endpoint,
    to: Endpoint,
    label: String,
}

impl Offer {
    pub fn label(&self) -> &str {
        &self.label
    }
}

/// The connections that the two selected nodes admit, as they were offered.
#[derive(Clone, Debug)]
pub struct Offers {
    tab: GraphTab,
    revision: Revision,
    offers: Vec<Offer>,
}

impl Offers {
    pub fn offers(&self) -> &[Offer] {
        &self.offers
    }
}

impl Studio {
    /// Select the neighbouring node in creation order. Extending keeps the
    /// selection and adds the next node that is not part of it.
    pub(in crate::studio) fn cycle_node(&mut self, reverse: bool, extend: bool) -> Task<Message> {
        let mut ids: Vec<NodeId> = self
            .session()
            .graph()
            .nodes()
            .map(|node| node.id())
            .collect();
        ids.sort_unstable();
        if reverse {
            ids.reverse();
        }
        let after = match self.selection.as_slice() {
            [] => None,
            selection if reverse => selection.first().copied(),
            selection => selection.last().copied(),
        };
        let start = after
            .and_then(|id| ids.iter().position(|known| *known == id))
            .map_or(0, |index| index.saturating_add(1));
        let (before, from) = ids.split_at(start.min(ids.len()));
        let mut ring = from.iter().chain(before).copied();
        let next = if extend {
            ring.find(|id| self.selection.binary_search(id).is_err())
        } else {
            ring.next()
        };
        let Some(id) = next else {
            self.status = "There is no other node to select";
            return Task::none();
        };
        if extend {
            self.select_nodes(&[id], super::super::Combine::Toggle);
        } else {
            self.select(Some(id));
        }
        self.update(Message::Camera(CameraAction::FrameSelection))
    }

    /// Bring the neighbouring graph of the document forward, open or not.
    pub(in crate::studio) fn cycle_graph(&mut self, reverse: bool) -> Task<Message> {
        let active = self.workspace.active;
        let Some(document) = self.workspace.document() else {
            return Task::none();
        };
        let tabs: Vec<GraphTab> = document.graphs().map(|(tab, _)| tab).collect();
        let Some(index) = tabs.iter().position(|tab| *tab == active) else {
            return Task::none();
        };
        let count = tabs.len();
        let offset = if reverse { count.saturating_sub(1) } else { 1 };
        match index
            .saturating_add(offset)
            .checked_rem(count)
            .and_then(|next| tabs.get(next))
        {
            Some(tab) if *tab != active => self.update(Message::OpenGraph(*tab)),
            _ => {
                self.status = "This document has one graph";
                Task::none()
            }
        }
    }

    pub(super) fn offer_connections(&mut self) -> Task<Message> {
        if self.files.dialog.is_some() {
            return Task::none();
        }
        let &[first, second] = self.selection.as_slice() else {
            self.status = "Select exactly two nodes to connect them";
            return Task::none();
        };
        let graph = self.workspace.session().graph();
        let mut offers = Vec::new();
        for (source, target) in [(first, second), (second, first)] {
            let (Some(source), Some(target)) = (graph.node(source), graph.node(target)) else {
                continue;
            };
            for output in source.outputs() {
                for input in target.inputs() {
                    let from = Endpoint {
                        node: source.id(),
                        pin: output.pin,
                    };
                    let to = Endpoint {
                        node: target.id(),
                        pin: input.pin,
                    };
                    let exists = graph.edges().any(|link| link.from == from && link.to == to);
                    if exists || graph.connection_type(from, to).is_err() {
                        continue;
                    }
                    let mut label = String::new();
                    for part in [
                        source.title(),
                        " · ",
                        output.label(),
                        "  →  ",
                        target.title(),
                        " · ",
                        input.label(),
                    ] {
                        label.push_str(part);
                    }
                    offers.push(Offer { from, to, label });
                }
            }
        }
        if offers.is_empty() {
            self.status = "These two nodes have no compatible pins left to connect";
            return Task::none();
        }
        self.files.dialog = Some(Dialog::Connect(Offers {
            tab: self.workspace.active,
            revision: self.workspace.session().revision(),
            offers,
        }));
        Task::none()
    }

    pub(super) fn connect_offer(&mut self, index: usize) -> Task<Message> {
        let Some(Dialog::Connect(list)) = &self.files.dialog else {
            return Task::none();
        };
        let Some(offer) = list.offers.get(index) else {
            return Task::none();
        };
        let message = Message::Commit(list.tab, list.revision, Edit::Connect(offer.from, offer.to));
        self.files.dialog = None;
        self.update(message)
    }
}
