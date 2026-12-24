//! What a stop, an exit and the breakpoints of the document say, as the
//! interface shows them.

use super::Place;
use super::judge::Rule;
use super::sites::Group;
use crate::studio::Studio;
use crate::studio::build::{Line, Target};
use builder::Level;
use debugger::Frame;
use std::sync::mpsc;
use visual::authoring::Version;
use visual::document::GraphId;
use visual::graph::{NodeId, SymbolId};
use visual::semantic::TreeState;

impl Place {
    /// What the status says is held there.
    pub(super) fn held(&self) -> &'static str {
        match self.targets.first() {
            Some(Target::State { .. }) => "Stopped · the game is held before the state acts",
            Some(Target::Part { .. }) => "Stopped · the game is held in a part of a tree or query",
            _ => "Stopped · the game is held before the node acts",
        }
    }
}

impl Studio {
    pub(super) fn place_of(
        &self,
        reason: &'static str,
        frame: &Frame,
        instance: Option<u64>,
    ) -> Place {
        let found = frame
            .file
            .as_deref()
            .zip(frame.line)
            .map_or_else(Vec::new, |(file, line)| self.run.sites.targets(file, line));
        // The nodes that asked to stop here come first: a line that stands
        // for two nodes leads to the one whose breakpoint was reached.
        let (mut targets, others): (Vec<Target>, Vec<Target>) =
            found.into_iter().partition(|held| self.marked(*held));
        if targets.is_empty() {
            targets = others;
        }
        let position = frame.file.as_deref().map(|file| {
            let tail = match file.rsplit(['/', '\\']).next() {
                Some(tail) => tail,
                None => file,
            };
            match frame.line {
                Some(line) => [tail, ":", &line.to_string()].concat(),
                None => tail.to_owned(),
            }
        });
        let position = position.map(|held| {
            if targets.is_empty() {
                [held.as_str(), " (unmapped)"].concat()
            } else {
                held
            }
        });
        Place {
            reason,
            function: frame.function.clone(),
            position,
            instance,
            targets,
        }
    }

    /// The faults of the game, and then the lines of the engine's own log.
    pub(super) fn engine_lines(&self, ended: &str) -> Vec<Line> {
        let note = |text: String| Line {
            level: Level::Note,
            text,
            target: None,
        };
        let mut lines = vec![note([ended, ". Engine output:"].concat())];
        if let Ok(log) = std::fs::read_to_string(&self.run.log) {
            lines = self.faults(&log).into_iter().chain(lines).collect();
            let all: Vec<&str> = log.lines().collect();
            let from = all.len().saturating_sub(200);
            lines.extend(all.iter().skip(from).map(|held| Line {
                target: self.written_at(held),
                ..note((*held).to_owned())
            }));
        }
        lines
    }

    /// Show what the engine said until the game `ended`, in place of what the
    /// build said but for its warnings, after what the logpoints wrote.
    pub(super) fn said(&mut self, ended: &str) {
        self.take_logged();
        let named = if self.run.several() {
            ["Game ", &self.run.number.to_string(), " · ", ended].concat()
        } else {
            String::from(ended)
        };
        let output = self.engine_lines(&named);
        self.run.live.clear();
        // What another game of this run said as it ended stays with it.
        if !std::mem::replace(&mut self.run.told, true) {
            self.build
                .lines
                .retain(|line| matches!(line.level, Level::Warning));
        }
        self.build.lines.extend(self.run.logged.drain(..));
        self.build.lines.extend(output);
    }

    /// Whether the document marks a breakpoint on the node or state of
    /// `target` that is on.
    fn marked(&self, target: Target) -> bool {
        let (document, graph, node) = match target {
            Target::Node {
                document,
                graph,
                node,
            } => (document, graph, node),
            Target::State {
                document,
                symbol,
                state,
            } => {
                let marked = |_: &TreeState, at| u32::try_from(at) == Ok(state);
                return self.stops_at(document, symbol, marked);
            }
            Target::Declaration { .. }
            | Target::Beat { .. }
            | Target::Machine { .. }
            | Target::Part { .. }
            | Target::Graph { .. } => {
                return false;
            }
        };
        let node = self.node_at(document, graph, node);
        node.is_some_and(|held| held.properties().breakpoint && !held.trigger().off)
    }

    /// The node an open document holds there.
    pub(in crate::studio) fn node_at(
        &self,
        document: u128,
        graph: GraphId,
        node: NodeId,
    ) -> Option<&visual::graph::Node> {
        let documents = self.workspace.documents().iter();
        let mut held = documents.filter(|held| held.id().number() == document);
        let session = held.next()?.authoring().session(graph)?;
        session.graph().node(node)
    }

    /// Whether the tree `symbol` of `document` marks a breakpoint on the state
    /// that `is` answers for.
    fn stops_at(
        &self,
        document: u128,
        symbol: SymbolId,
        is: impl Fn(&TreeState, usize) -> bool,
    ) -> bool {
        let documents = self.workspace.documents().iter();
        let mut held = documents.filter(|held| held.id().number() == document);
        let symbols = held.next().map(|held| held.authoring().symbols());
        let contents = symbols.into_iter().flat_map(|held| held.contents.iter());
        let mut trees = contents.filter(|held| held.id == symbol);
        let tree = trees.next().and_then(|held| held.state_tree());
        let states = tree
            .into_iter()
            .flat_map(|tree| tree.states.iter().enumerate());
        let mut states = states.filter(|(at, state)| is(state, *at));
        states.any(|(_, state)| state.breakpoint)
    }

    pub(super) fn report_missing_sites(&mut self, source: &super::Source) {
        for (document, graph, node) in self.uncoded(source) {
            self.build.lines.push(Line {
                level: Level::Warning,
                text: String::from(
                    "This node has no code of its own to stop at: its value is worked out where it is used. Mark the node that uses it.",
                ),
                target: Some(Target::Node {
                    document,
                    graph,
                    node,
                }),
            });
        }
    }

    /// The marked nodes of `source` that the generated code has no line for.
    fn uncoded(&self, source: &super::Source) -> Vec<(u128, GraphId, NodeId)> {
        let mapped = self.run.sites.mapped();
        let mut uncoded = Vec::new();
        for key in source.keys() {
            let Some(open) = self.workspace.get(key) else {
                continue;
            };
            let document = open.id().number();
            for (graph, _) in open.authoring().graphs() {
                let Some(session) = open.authoring().session(graph) else {
                    continue;
                };
                let nodes = session.graph().nodes();
                let on = |node: &&visual::graph::Node| {
                    node.properties().breakpoint && !node.trigger().off
                };
                for held in nodes.filter(on) {
                    let at = (document, graph, held.id());
                    if !mapped.contains(&at) {
                        uncoded.push(at);
                    }
                }
            }
        }
        uncoded
    }

    /// What follows every message, whatever it changed.
    pub(in crate::studio) fn settle(&mut self) -> iced::Task<crate::studio::Message> {
        self.arm_breakpoints();
        self.run.follow_edits(&self.workspace);
        self.watch_drafts()
    }

    /// Give each running game the breakpoints the documents hold now, when
    /// they are no longer the ones it was given.
    pub(in crate::studio) fn arm_breakpoints(&mut self) {
        self.arm_selected();
        for at in 0..self.run.parked.len() {
            self.on_kept(at, Self::arm_selected);
        }
    }

    fn arm_selected(&mut self) {
        let worker = self.run.worker.as_mut();
        let Some(mut marks) = worker.and_then(|worker| worker.marks.take()) else {
            return;
        };
        if marks.moved(self) {
            let points = self.breakpoints();
            let source = self.run.built.as_ref();
            let uncoded = source.map_or(0, |source| self.uncoded(source).len());
            if uncoded > marks.uncoded {
                self.status =
                    "A marked node has no code in the running game: it stops from the next Run";
            }
            marks.uncoded = uncoded;
            if points != marks.held {
                marks.held.clone_from(&points);
                // A session that is gone holds nothing to keep in step.
                if marks.send.send(points).is_err() {
                    return;
                }
            }
        }
        if let Some(worker) = self.run.worker.as_mut() {
            worker.marks = Some(marks);
        }
    }

    pub(super) fn unresolved_lines(&mut self, missing: Vec<debugger::Breakpoint>) {
        for point in missing {
            let target = self
                .run
                .sites
                .targets(&point.file, point.line)
                .first()
                .copied();
            self.build.lines.push(Line {
                level: Level::Warning,
                text: [
                    "Breakpoint partially resolved; no code at ",
                    &point.file,
                    ":",
                    &point.line.to_string(),
                ]
                .concat(),
                target,
            });
        }
    }

    /// The breakpoints the documents hold that are on, each as the lines of
    /// generated source its node became. What each node's does when reached
    /// is told to the judge of the run first.
    pub(super) fn breakpoints(&self) -> Vec<Group> {
        let nodes = self.run.sites.groups(|target| self.marked(target));
        let mut groups = Vec::with_capacity(nodes.len());
        let mut rules = Vec::with_capacity(nodes.len());
        for (target, group) in nodes {
            let Target::Node {
                document,
                graph,
                node,
            } = target
            else {
                continue;
            };
            let held = self.node_at(document, graph, node);
            let trigger = held.map(|held| held.trigger().clone());
            let trigger = trigger.into_iter();
            rules.extend(trigger.map(|held| Rule::new(target, group.clone(), held)));
            groups.push(group);
        }
        // A table nobody can take holds the game at every breakpoint.
        if let Ok(mut held) = self.run.rules.lock() {
            held.replace(rules);
        }
        groups.extend(self.run.sites.state_groups(|entered| {
            let named = |state: &TreeState, _| state.name == entered.name;
            self.stops_at(entered.document, entered.symbol, named)
        }));
        groups
    }
}

/// What the running game holds of the breakpoints of the documents.
pub(super) struct Marks {
    send: mpsc::Sender<Vec<Group>>,
    held: Vec<Group>,
    /// The documents as they were when `held` was last looked at.
    seen: Vec<(u64, Version)>,
    /// Marked nodes that the running code has no line for.
    uncoded: usize,
}

impl Marks {
    pub(super) fn new(send: mpsc::Sender<Vec<Group>>, held: Vec<Group>) -> Self {
        Self {
            send,
            held,
            seen: Vec::new(),
            uncoded: 0,
        }
    }

    /// Whether a document changed since the last look, which this becomes.
    fn moved(&mut self, studio: &Studio) -> bool {
        let documents = studio.workspace.documents();
        let same = self.seen.len() == documents.len()
            && documents
                .iter()
                .zip(&self.seen)
                .all(|(held, (key, seen))| held.key() == *key && held.is_at(seen));
        if !same {
            self.seen.clear();
            for held in documents {
                let mut version = Version::default();
                held.record(&mut version);
                self.seen.push((held.key(), version));
            }
        }
        !same
    }
}
