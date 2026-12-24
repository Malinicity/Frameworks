//! The generated lines of the game that is running, the nodes each stands for,
//! and the other way round.

use super::super::build::{Target, target_of};
use super::values::{Asked, Bodies};
use compiler::{Generated, Instanced, Origin, Position, ReceiverRole, SiteId};
use debugger::{Breakpoint, Continuation};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Mutex;
use visual::graph::SymbolId;

mod operations;

/// One breakpoint: for every time the node's code was written, its lines in
/// order. The game stops at the first of them that holds code.
pub(super) use debugger::Writings as Group;

/// A node a line was written for.
#[derive(Clone, Copy, Debug)]
struct Destination {
    document: u128,
    graph: visual::document::GraphId,
    node: visual::graph::NodeId,
    /// Which writing of its statement the line belongs to.
    occurrence: u32,
    /// Whether the line is where a use of a macro or a collapsed graph, and
    /// not a node inside it, is stopped at.
    invocation: bool,
    /// Which expansion: two uses of one macro are never one.
    expansion: usize,
    /// How many uses this one is itself inside of.
    depth: usize,
}

#[derive(Debug)]
struct Line {
    role: debugger::ReceiverRole,
    destinations: Vec<Destination>,
}

/// A state as the tree of a document writes it.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct Entered {
    pub(super) document: u128,
    pub(super) symbol: SymbolId,
    pub(super) state: u16,
    pub(super) name: Box<str>,
}

/// The lines of one compilation where execution can stop.
#[derive(Debug, Default)]
pub(super) struct Sites {
    /// The generated files that hold the code of nodes, as the compiler names
    /// them.
    files: Vec<String>,
    /// The full path of each, as the debugger is told and reports it.
    paths: Vec<String>,
    lines: BTreeMap<(usize, u32), Line>,
    /// The lines where a state of a tree is entered.
    states: BTreeMap<(usize, u32), Entered>,
    /// The lines written for a rule, a task or a query test. A debugger names
    /// them; nothing is marked there.
    parts: BTreeMap<(usize, u32), Target>,
    /// What each numbered place of the game stands for.
    origins: Vec<Origin>,
    /// The classes of the program, and that of each of its functions.
    classes: Vec<Instanced>,
    owners: Vec<Option<u32>>,
    /// Each wait with the line that continues it.
    links: Vec<Continuation>,
    /// The sites a continuation begins at.
    resumed: BTreeSet<u32>,
    /// The lines of each continuation and the site of the wait it goes on
    /// after.
    continuations: Vec<(usize, std::ops::RangeInclusive<u32>, u32)>,
    /// Where values are kept in the functions of those files.
    bodies: Bodies,
    /// The line of the stop that is at a use of a macro, and how deep; written
    /// by the thread of the session at each stop.
    view: Mutex<Option<((usize, u32), usize)>>,
}

fn role(held: ReceiverRole) -> debugger::ReceiverRole {
    match held {
        ReceiverRole::Free => debugger::ReceiverRole::Free,
        ReceiverRole::Receiver => debugger::ReceiverRole::Receiver,
        ReceiverRole::Unavailable => debugger::ReceiverRole::Unavailable,
    }
}

/// The names of a path, so that two spellings of it compare: either
/// separator, any case, no extended-length prefix.
fn parts(path: &str) -> Vec<String> {
    let path = path.strip_prefix(r"\\?\").map_or(path, |held| held);
    path.split(['/', '\\'])
        .filter(|part| !part.is_empty())
        .map(str::to_lowercase)
        .collect()
}

impl Sites {
    pub(super) fn new(generated: &Generated, crate_dir: &Path) -> Self {
        let origins = generated.map.sites.iter();
        let mut sites = Self {
            origins: origins.map(|(_, origin)| origin.clone()).collect(),
            classes: generated.map.classes.clone(),
            owners: generated.map.owners.clone(),
            ..Self::default()
        };
        let mut expansions = BTreeMap::new();
        for position in generated.positions() {
            if !position.stop {
                continue;
            }
            let file = sites.file(position.file, crate_dir);
            let line = sites.lines.entry((file, position.line));
            let line = line.or_insert_with(|| Line {
                role: role(position.role),
                destinations: Vec::new(),
            });
            if line.role != role(position.role) {
                line.role = debugger::ReceiverRole::Unavailable;
            }
            let origin = generated.map.sites.get(position.site);
            if let Some(Origin::State {
                document,
                symbol,
                state,
                name,
            }) = origin
            {
                let entered = Entered {
                    document: *document,
                    symbol: *symbol,
                    state: *state,
                    name: name.clone(),
                };
                sites.states.insert((file, position.line), entered);
                continue;
            }
            if let Some(origin @ Origin::Part { .. }) = origin {
                let named = target_of(origin).map(|target| ((file, position.line), target));
                sites.parts.extend(named);
                continue;
            }
            let Some(Origin::Node {
                document,
                graph,
                node,
                through,
                ..
            }) = origin
            else {
                continue;
            };
            let next = expansions.len();
            let expansion = *expansions.entry(through.clone()).or_insert(next);
            let used = through.iter().map(|step| (step.graph, step.node, true));
            let written = used.chain([(*graph, *node, false)]).enumerate();
            for (depth, (graph, node, invocation)) in written {
                line.destinations.push(Destination {
                    document: *document,
                    graph,
                    node,
                    occurrence: position.occurrence,
                    invocation,
                    expansion,
                    depth,
                });
            }
        }
        for held in generated.continuations() {
            let wait = sites.breakpoint(held.wait, crate_dir);
            let resume = sites.breakpoint(held.resume, crate_dir);
            sites.resumed.insert(held.resume.site.number());
            let site = held.wait.site.number();
            let within = sites.file(held.resume.file, crate_dir);
            let lines = held.resume.line..=held.end.line;
            sites.continuations.push((within, lines, site));
            if let (Some(wait), Some(resume)) = (wait, resume) {
                sites.links.push(Continuation { wait, resume, site });
            }
        }
        let files = sites.files.clone();
        sites.bodies = Bodies::new(generated, |name| files.iter().position(|held| held == name));
        sites
    }

    fn breakpoint(&mut self, at: Position<'_>, crate_dir: &Path) -> Option<Breakpoint> {
        let file = self.file(at.file, crate_dir);
        Some(Breakpoint {
            file: self.paths.get(file)?.clone(),
            line: at.line,
            role: role(at.role),
            use_depth: None,
        })
    }

    /// The waits a step goes over to their continuation.
    pub(super) fn links(&self) -> Vec<Continuation> {
        self.links.clone()
    }

    /// The class of function number `function`, by its place among those of the
    /// program.
    pub(super) fn class_of(&self, function: u32) -> Option<u32> {
        let at = usize::try_from(function).ok()?;
        self.owners.get(at).copied().flatten()
    }

    pub(super) fn class(&self, at: u32) -> Option<&Instanced> {
        self.classes.get(usize::try_from(at).ok()?)
    }

    /// Whether the code of `site` begins a continuation.
    pub(super) fn resumes(&self, site: u32) -> bool {
        self.resumed.contains(&site)
    }

    fn file(&mut self, name: &str, crate_dir: &Path) -> usize {
        if let Some(at) = self.files.iter().position(|held| held == name) {
            return at;
        }
        let path = crate_dir.join(name.replace('/', "\\"));
        self.files.push(name.to_owned());
        self.paths.push(path.to_string_lossy().into_owned());
        self.files.len() - 1
    }

    pub(super) fn origin(&self, site: u32) -> Option<&Origin> {
        self.origins.get(usize::try_from(site).ok()?)
    }

    /// Where the node or declaration of `site` is.
    pub(super) fn target(&self, site: SiteId) -> Option<Target> {
        target_of(self.origin(site.number())?)
    }

    /// The same for the number a site has in the running library.
    pub(super) fn target_at(&self, site: u32) -> Option<Target> {
        target_of(self.origin(site)?)
    }

    /// The values to read at a line the debugger reports.
    pub(super) fn asked(&self, reported: &str, line: u32) -> Vec<Asked<'_>> {
        match self.found(reported) {
            Some(file) => self.bodies.asked(file, line),
            None => Vec::new(),
        }
    }

    /// The wait the code of this line goes on after, when it is that of a
    /// continuation.
    pub(super) fn continues(&self, reported: &str, line: u32) -> Option<Target> {
        let file = self.found(reported)?;
        let mut held = self.continuations.iter();
        let found = held.find(|(at, lines, _)| *at == file && lines.contains(&line))?;
        self.target_at(found.2)
    }

    /// The generated files a stop is wanted in.
    pub(super) fn files(&self) -> &[String] {
        &self.files
    }

    /// The file the debugger reports. A full path must be that of a generated
    /// file; a tail of one is taken only when no other file ends so.
    fn found(&self, reported: &str) -> Option<usize> {
        let wanted = parts(reported);
        if wanted.is_empty() {
            return None;
        }
        let same = |path: &String| parts(path) == wanted;
        if let Some(at) = self.paths.iter().position(same) {
            return Some(at);
        }
        let ends = |path: &String| parts(path).ends_with(&wanted);
        let mut held = self.paths.iter().enumerate().filter(|(_, path)| ends(path));
        let first = held.next()?;
        held.next().is_none().then_some(first.0)
    }

    fn line(&self, reported: &str, line: u32) -> Option<&Line> {
        self.lines.get(&(self.found(reported)?, line))
    }

    /// What the frame at a line keeps of the instance it runs for.
    pub(super) fn role(&self, reported: &str, line: u32) -> debugger::ReceiverRole {
        match self.line(reported, line) {
            Some(held) => held.role,
            None => debugger::ReceiverRole::Unavailable,
        }
    }

    /// The nodes whose code is at a line the debugger reports, each once, or
    /// the part of a tree or of a query written there, or
    /// the state entered there.
    pub(super) fn targets(&self, reported: &str, line: u32) -> Vec<Target> {
        let at = self.found(reported).map(|file| (file, line));
        if let Some(entered) = at.and_then(|at| self.states.get(&at)) {
            return vec![Target::State {
                document: entered.document,
                symbol: entered.symbol,
                state: u32::from(entered.state),
            }];
        }
        if let Some(part) = at.and_then(|at| self.parts.get(&at)) {
            return vec![*part];
        }
        // Stopped at a use of a macro, not at the node it begins with.
        if let Some(used) = at.and_then(|at| self.used_at(at)) {
            return vec![used];
        }
        let mut targets: Vec<Target> = Vec::new();
        let held = self.line(reported, line);
        for held in held.into_iter().flat_map(|line| &line.destinations) {
            let target = Target::Node {
                document: held.document,
                graph: held.graph,
                node: held.node,
            };
            if !held.invocation && !targets.contains(&target) {
                targets.push(target);
            }
        }
        targets
    }

    pub(super) fn mapped(
        &self,
    ) -> std::collections::BTreeSet<(u128, visual::document::GraphId, visual::graph::NodeId)> {
        self.lines
            .values()
            .flat_map(|line| &line.destinations)
            .map(|at| (at.document, at.graph, at.node))
            .collect()
    }

    /// The breakpoints of the states `stops` answers for: every place a state
    /// was written, its own tree and every tree that runs it.
    pub(super) fn state_groups(&self, stops: impl Fn(&Entered) -> bool) -> Vec<(&Entered, Group)> {
        let mut states: BTreeMap<&Entered, Vec<Vec<Breakpoint>>> = BTreeMap::new();
        for ((file, line), entered) in &self.states {
            let Some(path) = self.paths.get(*file).filter(|_| stops(entered)) else {
                continue;
            };
            states.entry(entered).or_default().push(vec![Breakpoint {
                file: path.clone(),
                line: *line,
                role: debugger::ReceiverRole::Free,
                use_depth: None,
            }]);
        }
        states.into_iter().collect()
    }

    /// The breakpoints of the nodes `marked` answers for, each with its node.
    pub(super) fn groups(&self, marked: impl Fn(Target) -> bool) -> Vec<(Target, Group)> {
        // By node, then by writing of its code.
        type Writing = (usize, usize, u32);
        let mut nodes: BTreeMap<_, BTreeMap<Writing, Vec<Breakpoint>>> = BTreeMap::new();
        for ((file, line), held) in &self.lines {
            let Some(path) = self.paths.get(*file) else {
                continue;
            };
            for destination in &held.destinations {
                let target = Target::Node {
                    document: destination.document,
                    graph: destination.graph,
                    node: destination.node,
                };
                if !marked(target) {
                    continue;
                }
                // A use of a macro is stopped at where its expansion begins,
                // and not again for each statement of it.
                let occurrence = if destination.invocation {
                    0
                } else {
                    destination.occurrence
                };
                let node = (destination.document, destination.graph, destination.node);
                let writing = (destination.expansion, *file, occurrence);
                let lines = nodes.entry(node).or_default().entry(writing).or_default();
                let point = Breakpoint {
                    file: path.clone(),
                    line: *line,
                    role: held.role,
                    use_depth: destination.invocation.then_some(destination.depth),
                };
                if !lines.contains(&point) {
                    lines.push(point);
                }
            }
        }
        nodes
            .into_iter()
            .map(|((document, graph, node), writings)| {
                let target = Target::Node {
                    document,
                    graph,
                    node,
                };
                (target, writings.into_values().collect())
            })
            .collect()
    }
}

#[cfg(test)]
mod tests;
