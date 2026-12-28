//! The pins of ability nodes that name a row. A name is written on its pin, or comes
//! to it from a literal node; a name that comes from anywhere else cannot be rewritten,
//! so the rename is refused.

use crate::authoring::plan::Draft;
use crate::authoring::{Authoring, StructureError};
use crate::document::GraphId;
use crate::graph::{Endpoint, Graph, Kind, Literal, Node, NodeId, Pin, Service};
use std::collections::{BTreeMap, BTreeSet};

/// Whether the value is the text `name`.
fn says(value: Option<&Literal>, name: &str) -> bool {
    matches!(value, Some(Literal::Text(text)) if **text == *name)
}

/// Whether the node only passes its input on.
fn relays(node: &Node) -> bool {
    matches!(node.kind(), Kind::Reroute | Kind::Relay(Some(_)))
}

/// Whether the input is a name pin of an ability node, of a row of `table`.
fn names_row(node: &Node, pin: Pin, table: &str) -> bool {
    let (Kind::Service(Service::Ability(held), _), Pin::Slot(slot)) = (node.kind(), pin) else {
        return false;
    };
    held.names(slot).is_some_and(|named| named.table == table)
}

/// Whether everything the node gives goes to name pins of `table`.
fn only_names(graph: &Graph, from: NodeId, table: &str, seen: &mut BTreeSet<NodeId>) -> bool {
    if !seen.insert(from) {
        return true;
    }
    graph
        .edges()
        .filter(|link| link.from.node == from)
        .all(|link| {
            graph.node(link.to.node).is_some_and(|node| {
                names_row(node, link.to.pin, table)
                    || relays(node) && only_names(graph, node.id(), table, seen)
            })
        })
}

/// The values a rename writes, by graph and node.
#[derive(Default)]
struct Written {
    given: BTreeMap<(GraphId, NodeId), Vec<Pin>>,
    literals: BTreeSet<(GraphId, NodeId)>,
}

/// The inputs a walk has been through.
type Seen = BTreeSet<(GraphId, NodeId, Pin)>;

impl Authoring {
    /// Rewrite what the pins of ability nodes say of the row `old` of `table`.
    pub(super) fn follow_pins(
        &self,
        draft: &mut Draft,
        table: &str,
        (old, new): (&str, &str),
    ) -> Result<(), StructureError> {
        let mut written = Written::default();
        for slot in &self.slots {
            let graph = slot.session.graph();
            for node in graph.nodes() {
                let Kind::Service(Service::Ability(held), _) = node.kind() else {
                    continue;
                };
                for (at, _) in (0..).zip(held.takes()) {
                    let pin = Pin::Slot(at);
                    if !names_row(node, pin, table) {
                        continue;
                    }
                    if says(node.given(pin), old) {
                        let pins = written.given.entry((slot.id, node.id())).or_default();
                        pins.push(pin);
                    }
                    let input = Endpoint {
                        node: node.id(),
                        pin,
                    };
                    for source in graph.sources(input) {
                        self.origin((slot.id, graph), source, (table, old), &mut written)?;
                    }
                }
            }
        }
        let text = Literal::Text(new.into());
        for ((graph, id), pins) in written.given {
            let held = self
                .session(graph)
                .and_then(|session| session.graph().node(id));
            let held = held.ok_or(StructureError::MissingSymbol)?;
            let given = pins
                .into_iter()
                .fold(held.given_values().clone(), |all, pin| {
                    all.with(pin, Some(text.clone()))
                });
            draft.rewrite(graph)?.given.push((id, given));
        }
        for (graph, id) in written.literals {
            draft.rewrite(graph)?.literals.push((id, text.clone()));
        }
        Ok(())
    }

    /// Where the name that `source` gives to a name pin is written: a literal node or
    /// the input of a relay, which are rewritten when they feed name pins alone.
    fn origin(
        &self,
        (id, graph): (GraphId, &Graph),
        source: Endpoint,
        (table, old): (&str, &str),
        written: &mut Written,
    ) -> Result<(), StructureError> {
        let mut at = source;
        let mut passed = BTreeSet::new();
        while let Some(node) = graph.node(at.node).filter(|node| relays(node)) {
            if !passed.insert(node.id()) {
                return Ok(());
            }
            let input = Endpoint {
                node: node.id(),
                pin: Pin::In,
            };
            match graph.sources(input).next() {
                Some(from) => at = from,
                None if says(node.given(Pin::In), old) => {
                    if !only_names(graph, node.id(), table, &mut BTreeSet::new()) {
                        return Err(StructureError::RenameUnfollowed);
                    }
                    written
                        .given
                        .entry((id, node.id()))
                        .or_default()
                        .push(Pin::In);
                    return Ok(());
                }
                None => return Ok(()),
            }
        }
        let Some(node) = graph.node(at.node) else {
            return Ok(());
        };
        if says(node.literal(), old) {
            if !only_names(graph, node.id(), table, &mut BTreeSet::new()) {
                return Err(StructureError::RenameUnfollowed);
            }
            written.literals.insert((id, node.id()));
        } else if self.gives((id, graph), at, old, &mut Seen::new()) {
            return Err(StructureError::RenameUnfollowed);
        }
        Ok(())
    }

    /// Whether the output can give the text `name`: a literal, a variable that begins
    /// with it, or a macro that passes it through a tunnel.
    fn gives(
        &self,
        (id, graph): (GraphId, &Graph),
        output: Endpoint,
        name: &str,
        seen: &mut Seen,
    ) -> bool {
        if !seen.insert((id, output.node, output.pin)) {
            return false;
        }
        let Some(node) = graph.node(output.node) else {
            return false;
        };
        let symbols = &self.symbols;
        let input = |node: NodeId, pin: Pin| Endpoint { node, pin };
        match node.kind() {
            Kind::Get(variable) => says(symbols.variable(variable).map(|held| &held.default), name),
            Kind::Reroute | Kind::Relay(Some(_)) => {
                self.takes((id, graph), input(node.id(), Pin::In), name, seen)
            }
            // A tunnel into the body: what each use of the macro gives it.
            Kind::Inputs(used) => self.slots.iter().any(|slot| {
                let graph = slot.session.graph();
                let mut uses = graph
                    .nodes()
                    .filter(|held| held.kind() == Kind::Expand(used));
                uses.any(|held| {
                    self.takes((slot.id, graph), input(held.id(), output.pin), name, seen)
                })
            }),
            // A tunnel out of the body: what the body gives it.
            Kind::Expand(used) => {
                let body = symbols.expansion(used).map(|held| held.graph);
                let found = body.and_then(|graph| Some((graph, self.session(graph)?.graph())));
                found.is_some_and(|(body, graph)| {
                    let mut ends = graph
                        .nodes()
                        .filter(|held| held.kind() == Kind::Outputs(used));
                    ends.any(|held| {
                        self.takes((body, graph), input(held.id(), output.pin), name, seen)
                    })
                })
            }
            _ => says(node.literal(), name),
        }
    }

    /// Whether the input can take the text `name`, from its connection or from itself.
    fn takes(
        &self,
        (id, graph): (GraphId, &Graph),
        input: Endpoint,
        name: &str,
        seen: &mut Seen,
    ) -> bool {
        let mut sources = graph.sources(input).peekable();
        if sources.peek().is_none() {
            let node = graph.node(input.node);
            return says(node.and_then(|node| node.given(input.pin)), name);
        }
        sources.any(|source| self.gives((id, graph), source, name, seen))
    }
}
