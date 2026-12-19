//! What a stop, an exit and the breakpoints of the document say, as the
//! interface shows them.

use super::Place;
use super::sites::Group;
use crate::studio::Studio;
use crate::studio::build::{Line, Target};
use builder::Level;
use debugger::Frame;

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
    /// build said but for its warnings.
    pub(super) fn said(&mut self, ended: &str) {
        let output = self.engine_lines(ended);
        self.run.live.clear();
        self.build
            .lines
            .retain(|line| matches!(line.level, Level::Warning));
        self.build.lines.extend(output);
    }

    /// Whether the document marks a breakpoint on the node of `target`.
    fn marked(&self, target: Target) -> bool {
        let Target::Node {
            document,
            graph,
            node,
        } = target
        else {
            return false;
        };
        self.workspace
            .documents()
            .iter()
            .find(|held| held.id().number() == document)
            .and_then(|held| held.authoring().session(graph))
            .and_then(|session| session.graph().node(node))
            .is_some_and(|held| held.properties().breakpoint)
    }

    pub(super) fn report_missing_sites(&mut self, source: &super::Source) {
        let mapped = self.run.sites.mapped();
        for key in source.keys() {
            let Some(open) = self.workspace.get(key) else {
                continue;
            };
            let document = open.id().number();
            for (graph, _) in open.authoring().graphs() {
                let Some(session) = open.authoring().session(graph) else {
                    continue;
                };
                for held in session
                    .graph()
                    .nodes()
                    .filter(|node| node.properties().breakpoint)
                {
                    let node = held.id();
                    if !mapped.contains(&(document, graph, node)) {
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
            }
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

    /// The breakpoints the documents hold, each as the lines of generated
    /// source its node became.
    pub(super) fn breakpoints(&self) -> Vec<Group> {
        self.run.sites.groups(|target| self.marked(target))
    }
}
