//! What each call the game is stopped inside of holds, as the debugger read
//! it from the frames: the values of pins and of local variables.

use super::super::build::{Target, part_named};
use super::super::declare::full_name;
use super::super::{Message, Studio};
use crate::graph::Bubble;
use compiler::{Generated, Label, Readable, Scalar, SiteId};
use debugger::{Frame, Local, Session};
use iced::Task;
use std::collections::BTreeMap;

/// A value a node or a local variable holds in one call.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::studio) struct Reading {
    pub target: Target,
    pub label: Label,
    /// As it is written; none when the frame did not give it.
    pub value: Option<String>,
}

/// One call the game is stopped inside of.
#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    pub(in crate::studio) function: Option<String>,
    /// The nodes its line stands for.
    pub(in crate::studio) targets: Vec<Target>,
    pub(in crate::studio) readings: Vec<Reading>,
}

/// The functions of one compilation that hold values, by generated file and
/// the lines of each.
#[derive(Debug, Default)]
pub(super) struct Bodies {
    held: Vec<(usize, std::ops::RangeInclusive<u32>, Readable)>,
    /// The site a stop at each line is at.
    stops: BTreeMap<(usize, u32), SiteId>,
}

impl Bodies {
    /// `file` answers the number the caller knows a generated file by.
    pub(super) fn new(generated: &Generated, file: impl Fn(&str) -> Option<usize>) -> Self {
        let mut bodies = Self::default();
        for position in generated.positions() {
            let Some(at) = file(position.file).filter(|_| position.stop) else {
                continue;
            };
            let site = bodies.stops.entry((at, position.line));
            site.or_insert(position.site);
        }
        for readable in &generated.map.readable {
            let found = usize::try_from(readable.file).ok();
            let Some(source) = found.and_then(|at| generated.files.get(at)) else {
                continue;
            };
            let line = |offset: u32| {
                let end = usize::try_from(offset).ok()?;
                let before = source.text.get(..end)?;
                u32::try_from(before.matches('\n').count() + 1).ok()
            };
            let (Some(at), Some(first), Some(last)) =
                (file(&source.path), line(readable.start), line(readable.end))
            else {
                continue;
            };
            bodies.held.push((at, first..=last, readable.clone()));
        }
        bodies
    }

    /// The values to read at `line` of `file`, each once, with what each is.
    pub(super) fn asked(&self, file: usize, line: u32) -> Vec<(SiteId, Label, &str, Scalar)> {
        let body = self
            .held
            .iter()
            .find(|(at, lines, _)| *at == file && lines.contains(&line));
        let site = self.stops.get(&(file, line));
        let (Some((.., readable)), Some(site)) = (body, site) else {
            return Vec::new();
        };
        // Of several locals for one pin, the last one is the one worked out last.
        let mut held = BTreeMap::new();
        for at in readable.stops.get(site).into_iter().flatten() {
            let found = usize::try_from(*at).ok();
            if let Some(value) = found.and_then(|at| readable.values.get(at)) {
                let read = (value.local.as_str(), value.scalar);
                held.insert((value.site, value.label), read);
            }
        }
        held.into_iter()
            .map(|((site, label), (local, scalar))| (site, label, local, scalar))
            .collect()
    }
}

/// How a value of `scalar` reads from the word, or byte, the frame holds.
pub(super) fn written(scalar: Scalar, held: Local) -> Option<String> {
    let Local::Known(word) = held else {
        return None;
    };
    Some(match scalar {
        Scalar::Integer => word.cast_signed().to_string(),
        Scalar::Float => f64::from_bits(word).to_string(),
        Scalar::Boolean => (word & 0xff != 0).to_string(),
    })
}

pub(super) const fn size(scalar: Scalar) -> u64 {
    match scalar {
        Scalar::Integer | Scalar::Float => 8,
        Scalar::Boolean => 1,
    }
}

/// The calls of the last stop that are inside the code of nodes.
pub(super) fn levels(session: &mut Session, sites: &super::sites::Sites) -> Vec<Call> {
    let Ok(frames) = session.stack() else {
        return Vec::new();
    };
    let numbered = frames.iter().enumerate();
    numbered
        .filter_map(|(depth, frame)| level(session, sites, depth, frame))
        .collect()
}

fn level(
    session: &Session,
    sites: &super::sites::Sites,
    depth: usize,
    frame: &Frame,
) -> Option<Call> {
    let (file, line) = frame.file.as_deref().zip(frame.line)?;
    let targets = sites.targets(file, line);
    if targets.is_empty() {
        return None;
    }
    let readings = sites
        .asked(file, line)
        .into_iter()
        .filter_map(|(site, label, local, scalar)| {
            let target = sites.target(site)?;
            let value = written(scalar, session.local_of(depth, local, size(scalar)));
            Some(Reading {
                target,
                label,
                value,
            })
        })
        .collect();
    Some(Call {
        function: frame.function.clone(),
        targets,
        readings,
    })
}

impl Studio {
    /// The values of the stopped frame that belong to the graph in front.
    pub(in crate::studio) fn run_values(&self) -> Vec<&Bubble> {
        let Some(document) = self.workspace.document() else {
            return Vec::new();
        };
        let (document, graph) = (document.id().number(), self.workspace.active.graph());
        let held = self.run.held.bubbles.iter();
        held.filter(|held| held.document == document && held.graph == graph)
            .collect()
    }

    /// The values of `level` at the outputs that gave them.
    pub(in crate::studio) fn bubbles(&self, level: Option<&Call>) -> Vec<Bubble> {
        let readings = level.into_iter().flat_map(|held| &held.readings);
        readings
            .filter_map(|reading| {
                let value = reading.value.clone()?;
                let (
                    Target::Node {
                        document,
                        graph,
                        node,
                    },
                    Label::Output(pin),
                ) = (reading.target, reading.label)
                else {
                    return None;
                };
                let authoring = self.open_authoring(document)?;
                let found = authoring.session(graph)?.graph().node(node)?;
                let output = found.outputs().iter().position(|spec| spec.pin == pin)?;
                Some(Bubble::new((document, graph, node), output, value))
            })
            .collect()
    }

    /// Show what the call `level` of the stack holds, and go to its node.
    pub(super) fn show_level(&mut self, level: usize) -> Task<Message> {
        let Some(found) = self.run.held.levels.get(level) else {
            return Task::none();
        };
        let target = found.targets.first().copied();
        let bubbles = self.bubbles(Some(found));
        self.run.held.shown = level;
        self.run.held.bubbles = bubbles;
        target
            .map(Target::message)
            .map_or_else(Task::none, Task::done)
    }

    /// The open document that has the number `document`.
    fn open_authoring(&self, document: u128) -> Option<&visual::authoring::Authoring> {
        let held = self.workspace.documents().iter();
        let mut held = held;
        let found = held.find(|held| held.id().number() == document)?;
        Some(found.authoring())
    }

    /// The title of the node `target` leads to, in an open document.
    pub(in crate::studio) fn node_title(&self, target: Target) -> Option<&str> {
        let Target::Node {
            document,
            graph,
            node,
        } = target
        else {
            return None;
        };
        let authoring = self.open_authoring(document)?;
        Some(authoring.session(graph)?.graph().node(node)?.title())
    }

    /// The name of the graph a node is in.
    pub(in crate::studio) fn graph_title(&self, target: Target) -> Option<&str> {
        let Target::Node {
            document, graph, ..
        } = target
        else {
            return None;
        };
        self.open_authoring(document)?.name(graph)
    }

    /// The tree and the state `target` leads to, or the part of a tree or of a
    /// query, in an open document.
    pub(in crate::studio) fn state_title(&self, target: Target) -> Option<String> {
        if let Target::Part {
            document,
            symbol,
            part,
        } = target
        {
            let authoring = self.open_authoring(document)?;
            return part_named(authoring, symbol, part).map(|(_, said)| said);
        }
        let Target::State {
            document,
            symbol,
            state,
        } = target
        else {
            return None;
        };
        let authoring = self.open_authoring(document)?;
        let tree = authoring.symbols().content(symbol)?.state_tree()?;
        let state = tree.states.get(usize::try_from(state).ok()?)?;
        let name = full_name(authoring, symbol)?;
        Some([&name, " · ", &state.name].concat())
    }

    /// What a reading is of, in the words of the graph.
    pub(in crate::studio) fn reading_name(&self, reading: &Reading) -> Option<String> {
        let authoring = self.open_authoring(reading.target.document())?;
        match reading.label {
            Label::Variable(id) => {
                let variable = authoring.symbols().variable(id)?;
                Some(variable.name.to_string())
            }
            Label::Output(pin) => {
                let Target::Node { graph, node, .. } = reading.target else {
                    return None;
                };
                let node = authoring.session(graph)?.graph().node(node)?;
                let spec = node.outputs().iter().find(|spec| spec.pin == pin)?;
                let label = match spec.label() {
                    "" => "Value",
                    label => label,
                };
                Some([node.title(), " · ", label].concat())
            }
        }
    }
}
