//! Every breakpoint of the open documents: what each does, whether it can stop
//! and why not, and what is done with them from the list.

use super::judge::found;
use crate::studio::build::Target;
use crate::studio::{Message, Studio};
use iced::Task;
use visual::document::GraphId;
use visual::graph::{
    DataType, Edit, GraphError, NodeId, SymbolId, Trigger, ValueType, Watched, can_be_read,
};

mod states;

pub(in crate::studio) use states::{does_of, readable_variables};

/// Whether a breakpoint stops, as far as the editor can tell.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::studio) enum Standing {
    Off,
    Ready,
    /// No build says yet whether its node has code.
    Unchecked,
    NotBuilt(&'static str),
    Invalid(&'static str),
}

impl Standing {
    pub(in crate::studio) fn said(self) -> [&'static str; 2] {
        match self {
            Self::Off => ["Disabled", ""],
            Self::Ready => ["Ready", ""],
            Self::Unchecked => ["Checked at the next Run", ""],
            Self::NotBuilt(why) => ["Not in the running build", why],
            Self::Invalid(why) => ["Invalid", why],
        }
    }
}

const GONE: &str = "it reads a value that is gone";
const RETYPED: &str = "what it reads changed type";
const NO_CODE: &str = "this node has no code of its own to stop at; mark the node that uses it";
const NOT_HELD: &str = "it reads a value the function does not hold where this node stops";
const ADDED: &str = "it stops from the next Run";
const RELEASE: &str = "a Release build stops nowhere";

/// One row of the list.
pub(in crate::studio) struct Point {
    pub(in crate::studio) target: Target,
    pub(in crate::studio) name: String,
    pub(in crate::studio) does: String,
    pub(in crate::studio) standing: Standing,
}

impl Studio {
    /// The breakpoints of the open documents: nodes by graph, then states.
    pub(in crate::studio) fn points(&self) -> Vec<Point> {
        let mut points = Vec::new();
        for document in self.workspace.documents() {
            let authoring = document.authoring();
            let number = document.id().number();
            for (graph, name) in authoring.graphs() {
                if authoring.is_borrowed(graph) {
                    continue;
                }
                let session = authoring.session(graph);
                let nodes = session.into_iter().flat_map(|held| held.graph().nodes());
                for node in nodes.filter(|node| node.properties().breakpoint) {
                    let target = Target::Node {
                        document: number,
                        graph,
                        node: node.id(),
                    };
                    points.push(Point {
                        target,
                        name: [node.title(), " · ", name].concat(),
                        does: self.does(target, node.trigger()),
                        standing: self.standing(target, node.trigger()),
                    });
                }
            }
            for content in &authoring.symbols().contents {
                let states = content.state_tree().into_iter();
                let states = states.flat_map(|tree| tree.states.iter().enumerate());
                for (at, held) in states.filter(|(_, state)| state.breakpoint) {
                    let Ok(state) = u32::try_from(at) else {
                        continue;
                    };
                    let trigger = does_of(held);
                    let target = Target::State {
                        document: number,
                        symbol: content.id,
                        state,
                    };
                    let name = match self.state_title(target) {
                        Some(name) => name,
                        None => String::from("A state"),
                    };
                    points.push(Point {
                        target,
                        name,
                        does: self.does(target, &trigger),
                        standing: self.standing(target, &trigger),
                    });
                }
            }
        }
        points
    }

    /// What the breakpoint at `target` does, in one line.
    fn does(&self, target: Target, trigger: &Trigger) -> String {
        let mut said = Vec::new();
        if let Some(condition) = trigger.condition {
            let name = self.watched_name(target, condition.value);
            let name = name.as_deref().map_or("a value that is gone", |held| held);
            let against = condition.against.written();
            said.push(["when ", name, " ", condition.compare.sign(), " ", &against].concat());
        }
        if let Some(hits) = trigger.hits {
            let number = hits.number().to_string();
            said.push(match hits {
                visual::graph::Hits::Exactly(_) => ["only on hit ", &number].concat(),
                visual::graph::Hits::From(_) => ["from hit ", &number].concat(),
                visual::graph::Hits::Every(_) => ["every ", &number, " hits"].concat(),
            });
        }
        match &trigger.log {
            Some(log) => said.push(["logs \"", &log.text, "\" and does not stop"].concat()),
            None => said.push(String::from("stops")),
        }
        said.join(" · ")
    }

    /// The type of what `watched` reads now; none when it is gone.
    pub(in crate::studio) fn watched_type(
        &self,
        target: Target,
        watched: Watched,
    ) -> Option<DataType> {
        if let Target::State { .. } = target {
            let Watched::Variable(id) = watched else {
                return None;
            };
            let variable = self.tree_variable(target, id)?;
            return Some(states::held_type(&variable.start));
        }
        let mut documents = self.workspace.documents().iter();
        let document = documents.find(|held| held.id().number() == target.document())?;
        let authoring = document.authoring();
        match watched {
            Watched::Variable(id) => Some(authoring.symbols().variable(id)?.ty()),
            Watched::Output { node, pin } => {
                let Target::Node { graph, .. } = target else {
                    return None;
                };
                let mut nodes = authoring.session(graph)?.graph().nodes();
                let found = nodes.find(|held| held.id().number() == node)?;
                match found.outputs().iter().find(|spec| spec.pin == pin)?.ty {
                    ValueType::Data(ty) => Some(ty),
                    ValueType::Execution | ValueType::Unknown => None,
                }
            }
        }
    }

    fn standing(&self, target: Target, trigger: &Trigger) -> Standing {
        if trigger.off {
            return Standing::Off;
        }
        for watched in trigger.reads() {
            let Some(ty) = self.watched_type(target, watched) else {
                return Standing::Invalid(GONE);
            };
            let asked = trigger.condition.filter(|held| held.value == watched);
            if !can_be_read(ty) || asked.is_some_and(|held| held.against.ty() != ty) {
                return Standing::Invalid(RETYPED);
            }
        }
        if self.run.active() && !self.run.traced.recorded {
            return Standing::NotBuilt(RELEASE);
        }
        let Some(built) = &self.run.built else {
            return Standing::Unchecked;
        };
        let Target::Node {
            document,
            graph,
            node,
        } = target
        else {
            return self.state_standing(target, trigger);
        };
        if !self.run.sites.mapped().contains(&(document, graph, node)) {
            return if self.run.since.stale(target) {
                Standing::NotBuilt(ADDED)
            } else if self.workspace.unchanged(built) {
                Standing::Invalid(NO_CODE)
            } else if self.run.active() {
                Standing::NotBuilt(ADDED)
            } else {
                Standing::Unchecked
            };
        }
        // A value is held only where the function that worked it out stops.
        let groups = self.run.sites.groups(|held| held == target);
        let mut places = groups.iter().flat_map(|(_, writings)| writings).peekable();
        let marked = places.peek().is_some();
        let readable = trigger.reads().all(|watched| {
            places.clone().any(|lines| {
                lines.iter().any(|at| {
                    let at = (at.file.as_str(), at.line);
                    found(&self.run.sites, at, target, watched).is_some()
                })
            })
        });
        if marked && !readable {
            return Standing::Invalid(NOT_HELD);
        }
        Standing::Ready
    }

    /// The breakpoint of the list after, or before, the one last gone to.
    pub(in crate::studio) fn step_point(&mut self, forward: bool) -> Task<Message> {
        let points = self.points();
        let at = self.run.visited;
        let at = at.and_then(|at| points.iter().position(|held| held.target == at));
        let count = points.len();
        let next = match (at, forward) {
            _ if count == 0 => return Task::none(),
            (None, true) => 0,
            (None, false) => count - 1,
            (Some(at), true) => (at + 1) % count,
            (Some(at), false) => (at + count - 1) % count,
        };
        let Some(point) = points.get(next) else {
            return Task::none();
        };
        self.go_to_point(point.target)
    }

    pub(in crate::studio) fn go_to_point(&mut self, target: Target) -> Task<Message> {
        self.run.visited = Some(target);
        Task::done(target.message())
    }

    /// One step of history in the graph of a node of any open document.
    pub(in crate::studio) fn edit_at(
        &mut self,
        document: u128,
        graph: GraphId,
        edit: Edit,
    ) -> Result<(), GraphError> {
        let mut documents = self.workspace.documents().iter();
        let held = documents.find(|held| held.id().number() == document);
        let held = held.ok_or(GraphError::StaleRevision)?;
        let session = held.authoring().session(graph);
        let revision = session.ok_or(GraphError::StaleRevision)?.revision();
        let tab = self.workspace.tab(held.key(), graph.number());
        self.workspace.edit_in(tab)?.apply(revision, edit)?;
        Ok(())
    }

    /// What the breakpoint of the node or state at `target` does; none when
    /// there is nothing there that could have one.
    pub(in crate::studio) fn trigger_at(&self, target: Target) -> Option<Trigger> {
        match target {
            Target::Node {
                document,
                graph,
                node,
            } => {
                let held = self.node_at(document, graph, node);
                held.map(|held| held.trigger().clone())
            }
            Target::State { .. } => {
                let (_, state) = self.state_at(target)?;
                state.breakpoint.then(|| does_of(state))
            }
            _ => None,
        }
    }

    /// Give the breakpoint at `target` what it does, as one step of history.
    pub(in crate::studio) fn set_trigger(
        &mut self,
        target: Target,
        trigger: Trigger,
    ) -> Result<(), &'static str> {
        match target {
            Target::Node {
                document,
                graph,
                node,
            } => {
                let edit = Edit::Trigger(node, Box::new(trigger));
                match self.edit_at(document, graph, edit) {
                    Ok(()) | Err(GraphError::NoChange) => Ok(()),
                    Err(error) => Err(error.message()),
                }
            }
            Target::State {
                document,
                symbol,
                state,
            } => self.alter_states(document, symbol, |tree| {
                let at = usize::try_from(state).ok();
                if let Some(held) = at.and_then(|at| tree.states.get_mut(at)) {
                    held.trigger = trigger.boxed();
                }
            }),
            _ => Err("Nothing stops there"),
        }
    }

    /// Turn one breakpoint on, or off without letting go of it.
    pub(in crate::studio) fn switch_point(&mut self, target: Target, on: bool) {
        let Some(mut trigger) = self.trigger_at(target) else {
            return;
        };
        trigger.off = !on;
        self.status = match self.set_trigger(target, trigger) {
            Ok(()) if on => "Breakpoint enabled",
            Ok(()) => "Breakpoint disabled",
            Err(why) => why,
        };
    }

    pub(in crate::studio) fn remove_point(&mut self, target: Target) {
        match target {
            Target::Node {
                document,
                graph,
                node,
            } => self.remove_node_point(document, graph, node),
            Target::State {
                document,
                symbol,
                state,
            } => self.remove_state_points(document, symbol, |at| u32::try_from(at) == Ok(state)),
            _ => {}
        }
    }

    fn remove_node_point(&mut self, document: u128, graph: GraphId, node: NodeId) {
        let Some(held) = self.node_at(document, graph, node) else {
            return;
        };
        let mut properties = held.properties();
        properties.breakpoint = false;
        let edit = Edit::Properties(node, properties);
        self.status = match self.edit_at(document, graph, edit) {
            Ok(()) => "Breakpoint removed",
            Err(error) => error.message(),
        };
    }

    /// Take the breakpoint out of each state of one tree that `which` names.
    fn remove_state_points(
        &mut self,
        document: u128,
        symbol: SymbolId,
        which: impl Fn(usize) -> bool,
    ) {
        let removed = self.alter_states(document, symbol, |tree| {
            let states = tree.states.iter_mut().enumerate();
            for (_, state) in states.filter(|(at, _)| which(*at)) {
                state.breakpoint = false;
                state.trigger = None;
            }
        });
        self.status = match removed {
            Ok(()) => "Breakpoint removed",
            Err(why) => why,
        };
    }

    /// Take out every breakpoint, of nodes and of states.
    pub(in crate::studio) fn remove_every_point(&mut self) {
        let states: Vec<(u128, SymbolId)> = self
            .points()
            .iter()
            .filter_map(|point| match point.target {
                Target::State {
                    document, symbol, ..
                } => Some((document, symbol)),
                _ => None,
            })
            .collect();
        let nodes = self.workspace.every_breakpoint(None);
        let mut taken = states.clone();
        taken.dedup();
        for (document, symbol) in taken {
            self.remove_state_points(document, symbol, |_| true);
        }
        self.status = match nodes {
            Ok(0) if states.is_empty() => "The open documents have no breakpoints",
            Ok(_) => "Breakpoints cleared in the open documents",
            Err(error) => error.message(),
        };
    }

    /// Turn every breakpoint on, or off without letting go of it: those of
    /// each graph, and of each tree, as one step of its history.
    pub(in crate::studio) fn switch_every_point(&mut self, on: bool) {
        let mut trees: Vec<(u128, SymbolId)> = Vec::new();
        for point in self.points() {
            let Target::State {
                document, symbol, ..
            } = point.target
            else {
                continue;
            };
            let off = self.trigger_at(point.target).is_some_and(|held| held.off);
            if off == on && !trees.contains(&(document, symbol)) {
                trees.push((document, symbol));
            }
        }
        let nodes = self.workspace.every_breakpoint(Some(on));
        let states = trees.iter().try_for_each(|(document, symbol)| {
            self.alter_states(*document, *symbol, |tree| {
                for state in tree.states.iter_mut().filter(|state| state.breakpoint) {
                    let mut trigger = does_of(state);
                    trigger.off = !on;
                    state.trigger = trigger.boxed();
                }
            })
        });
        self.status = match (nodes, states) {
            (Err(error), _) => error.message(),
            (_, Err(why)) => why,
            (Ok(0), Ok(())) if trees.is_empty() && on => "No breakpoint is disabled",
            (Ok(0), Ok(())) if trees.is_empty() => "No breakpoint is enabled",
            (Ok(_), Ok(())) if on => "Breakpoints enabled in the open documents",
            (Ok(_), Ok(())) => "Breakpoints disabled in the open documents",
        };
    }
}
