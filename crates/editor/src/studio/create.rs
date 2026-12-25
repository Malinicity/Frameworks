//! What a letter held over the empty canvas makes (canon UX-C06).

use super::declare::Act;
use super::reference::{Pick, Seen, picks};
use super::{GraphTab, Message, Studio};
use crate::graph::Made;
use iced::Task;
use visual::document::GraphId;
use visual::graph::{DataType, Element, Flow, Kind, NodeId, Position, Revision, SymbolId};

/// Where a class of nodes begins: the signal its node emits once it and its
/// children are ready. Unlike an override of `_ready`, its event can wait.
const BEGIN_CLASS: &str = "Node";
const BEGIN: &str = "ready";
const ON_BEGIN: &str = "On ready";

/// The node a letter stands for, when it is one node.
const fn node(made: Made) -> Option<Kind> {
    Some(match made {
        Made::Branch => Kind::Branch,
        Made::Delay => Kind::Delay,
        Made::Sequence => Kind::Flow(Flow::Sequence(2)),
        Made::Gate => Kind::Flow(Flow::Gate(true)),
        Made::Each => Kind::Flow(Flow::Each(DataType::List(Element::Integer))),
        Made::Multi => Kind::Flow(Flow::Multi(2)),
        Made::Times => Kind::Flow(Flow::Times),
        Made::Once => Kind::Flow(Flow::Once(false)),
        Made::Begin | Made::Comment => return None,
    })
}

impl Studio {
    pub(super) fn create(
        &mut self,
        tab: GraphTab,
        revision: Revision,
        made: Made,
        at: Position,
    ) -> Task<Message> {
        if !self.current(tab, revision) {
            return Task::none();
        }
        match (node(made), made) {
            (Some(kind), _) => self.place(kind, at),
            (None, Made::Begin) => return self.begin(at),
            (None, _) => {
                self.add_position = Some(at);
                self.add_frame();
            }
        }
        Task::none()
    }

    /// Lead to where the class being written begins, making it first when the
    /// class has none: two of them would be one too many (canon UX-C10).
    fn begin(&mut self, at: Position) -> Task<Message> {
        let Some(class) = self.writing() else {
            self.status = "Only a graph of a class has a beginning of its own";
            return Task::none();
        };
        if let Some((graph, node)) = self.beginning(class) {
            let task = self.update(Message::Declare(Act::Goto(graph, Some(node))));
            self.status = "The class already has its beginning";
            return task;
        }
        let Some(pick) = self.beginning_offer(class) else {
            self.status = "The catalog of the engine does not offer On ready here yet";
            return Task::none();
        };
        // An event inside a collapsed graph never runs: it goes to the function.
        let front = self.workspace.active.graph();
        let symbols = self.authoring().map(|held| held.symbols());
        let home = symbols.map_or(front, |symbols| symbols.home(front));
        if home == front {
            self.take_pick(pick, Some(at), None);
            return Task::none();
        }
        let task = self.update(Message::Declare(Act::Goto(home, None)));
        self.take_pick(pick, None, None);
        task
    }

    /// The event `class` already has, in the graph of one of its functions. One
    /// inside a collapsed graph never runs, and is a finding of its own.
    fn beginning(&self, class: SymbolId) -> Option<(GraphId, NodeId)> {
        let authoring = self.authoring()?;
        let symbols = authoring.symbols();
        let begins = |kind| match kind {
            Kind::Handler(signal) => {
                let found = symbols.native_member(signal);
                found.is_some_and(|(native, member)| {
                    &*native.name == BEGIN_CLASS && &*member.name == BEGIN
                })
            }
            _ => false,
        };
        let functions = symbols.functions.iter();
        let mut own = functions.filter(|function| function.owner == Some(class));
        own.find_map(|function| {
            let held = authoring.session(function.graph)?;
            let mut nodes = held.graph().nodes();
            let node = nodes.find(|node| begins(node.kind()))?;
            Some((function.graph, node.id()))
        })
    }

    /// What the palette offers to make the event of `class` with.
    fn beginning_offer(&self, class: SymbolId) -> Option<Pick> {
        let catalog = self.reference.held()?;
        let seen = Seen {
            symbols: self.authoring()?.symbols(),
            writing: Some(class),
            inspected: None,
            wire: None,
        };
        let mut offered = picks(catalog, &seen, ON_BEGIN).into_iter();
        offered.find(|pick| pick.label == ON_BEGIN && pick.owner == BEGIN_CLASS && pick.is_usable())
    }
}

#[cfg(test)]
mod tests;
