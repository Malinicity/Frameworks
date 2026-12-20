//! What a letter held over the empty canvas makes (canon UX-C06).

use super::reference::{Seen, picks};
use super::{GraphTab, Message, Studio};
use crate::graph::Made;
use iced::Task;
use visual::graph::{DataType, Element, Flow, Kind, Position, Revision};

/// The method of the engine that a scene calls when it enters the tree.
const BEGIN: &str = "_ready";
const OVERRIDE_BEGIN: &str = "Override _ready";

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
            (None, Made::Begin) => self.begin(),
            (None, _) => {
                self.add_position = Some(at);
                self.add_frame();
            }
        }
        Task::none()
    }

    /// Lead to where the class being written begins, making it first when the
    /// class has none: two of them would be one too many (canon UX-C10).
    fn begin(&mut self) {
        let Some(class) = self.writing() else {
            self.status = "Only a graph of a class has a beginning of its own";
            return;
        };
        let held = self.workspace.document().and_then(|document| {
            let authoring = document.authoring();
            let symbols = authoring.symbols();
            symbols
                .functions
                .iter()
                .find(|function| {
                    function.owner == Some(class) && authoring.name(function.graph) == Some(BEGIN)
                })
                .map(|function| function.graph)
        });
        if let Some(graph) = held {
            let tab = self.workspace.active.on(graph);
            drop(self.update(Message::OpenGraph(tab)));
            self.status = "The class already has its beginning";
            return;
        }
        let found = match (self.reference.held(), self.authoring()) {
            (Some(catalog), Some(authoring)) => {
                let seen = Seen {
                    symbols: authoring.symbols(),
                    writing: Some(class),
                    inspected: None,
                    wire: None,
                };
                picks(catalog, &seen, BEGIN)
                    .into_iter()
                    .find(|pick| pick.label == OVERRIDE_BEGIN && pick.is_usable())
            }
            _ => None,
        };
        match found {
            Some(pick) => self.take_pick(pick, None, None),
            None => self.status = "The catalog of the engine does not offer _ready here yet",
        }
    }
}
