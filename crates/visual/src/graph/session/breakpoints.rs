//! The edits of breakpoints: what one does, and all of a graph at once.

use super::{Change, GraphError, Session};
use crate::graph::{NodeId, Properties, Trigger, ValueType, Watched, can_be_read};

impl Session {
    /// Give the breakpoint of `id` what it does. The node must have one, and
    /// what it reads of this graph must be a value of a type that can be read.
    pub(super) fn set_trigger(&self, id: NodeId, trigger: &Trigger) -> Result<Change, GraphError> {
        let node = self.known(id)?;
        if !node.properties().breakpoint || !trigger.admit() {
            return Err(GraphError::InvalidBreakpoint);
        }
        for watched in trigger.reads() {
            let Watched::Output { node, pin } = watched else {
                continue;
            };
            let held = self.graph.node(NodeId(node));
            let ty = held.and_then(|held| held.output_type(pin));
            let Some(ValueType::Data(ty)) = ty.filter(|_| held.is_some()) else {
                return Err(GraphError::InvalidBreakpoint);
            };
            let asked = trigger.condition.filter(|held| held.value == watched);
            if !can_be_read(ty) || asked.is_some_and(|held| held.against.ty() != ty) {
                return Err(GraphError::InvalidBreakpoint);
            }
        }
        if node.trigger() == trigger {
            return Err(GraphError::NoChange);
        }
        let alternate = trigger.clone().boxed();
        Ok(Change::Trigger { id, alternate })
    }

    /// The change of the properties of `id`. Taking its breakpoint away also
    /// lets go of what the breakpoint did.
    pub(super) fn set_properties(
        &self,
        id: NodeId,
        alternate: Properties,
    ) -> Result<Change, GraphError> {
        let node = self.known(id)?;
        if node.properties() == alternate {
            return Err(GraphError::NoChange);
        }
        let change = Change::Properties { id, alternate };
        if alternate.breakpoint || node.trigger.is_none() {
            return Ok(change);
        }
        let dropped = Change::Trigger {
            id,
            alternate: None,
        };
        Ok(Change::Batch {
            steps: vec![change, dropped],
            done: false,
        })
    }

    /// Take the breakpoint out of every node.
    pub(super) fn clear_breakpoints(&self) -> Result<Change, GraphError> {
        let mut steps = Vec::new();
        for node in self.graph.nodes() {
            let properties = node.properties();
            if !properties.breakpoint {
                continue;
            }
            steps.push(Change::Properties {
                id: node.id(),
                alternate: Properties {
                    breakpoint: false,
                    ..properties
                },
            });
            if node.trigger.is_some() {
                steps.push(Change::Trigger {
                    id: node.id(),
                    alternate: None,
                });
            }
        }
        batch(steps)
    }

    /// Turn every breakpoint on, or off without letting go of it.
    pub(super) fn switch_breakpoints(&self, on: bool) -> Result<Change, GraphError> {
        let marked = self
            .graph
            .nodes()
            .filter(|node| node.properties().breakpoint && node.trigger().off == on);
        let steps = marked.map(|node| {
            let mut trigger = node.trigger().clone();
            trigger.off = !on;
            Change::Trigger {
                id: node.id(),
                alternate: trigger.boxed(),
            }
        });
        batch(steps.collect())
    }
}

fn batch(steps: Vec<Change>) -> Result<Change, GraphError> {
    if steps.is_empty() {
        return Err(GraphError::NoChange);
    }
    Ok(Change::Batch { steps, done: false })
}
