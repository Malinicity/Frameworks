//! What a stop, an exit and the breakpoints of the document say, as the
//! interface shows them.

use super::{Place, project};
use crate::studio::Studio;
use crate::studio::build::{Line, Target};
use builder::Level;
use debugger::{Breakpoint, Frame};

impl Studio {
    pub(super) fn place_of(
        &self,
        reason: &'static str,
        frame: &Frame,
        instance: Option<u64>,
    ) -> Place {
        let target = frame
            .file
            .as_deref()
            .zip(frame.line)
            .and_then(|(file, line)| project::node_at(&self.run.sites, file, line));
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
        Place {
            reason,
            function: frame.function.clone(),
            position,
            instance,
            target,
        }
    }

    /// The lines of the engine's own log, after the game ended.
    pub(super) fn engine_lines(&self, code: u32) -> Vec<Line> {
        let note = |text: String| Line {
            level: Level::Note,
            text,
            target: None,
        };
        let head = [
            "The game ended with exit code ",
            &code.to_string(),
            ". Engine output:",
        ]
        .concat();
        let mut lines = vec![note(head)];
        if let Ok(log) = std::fs::read_to_string(&self.run.log) {
            let all: Vec<&str> = log.lines().collect();
            let from = all.len().saturating_sub(200);
            lines.extend(all.iter().skip(from).map(|held| note((*held).to_owned())));
        }
        lines
    }

    /// The breakpoints the document holds, as lines of generated source.
    pub(super) fn breakpoints(&self) -> Vec<Breakpoint> {
        let marked = |target: Target| {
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
        };
        self.run
            .sites
            .iter()
            .filter(|site| marked(site.target))
            .map(|site| Breakpoint {
                file: site.path.clone(),
                line: site.line,
            })
            .collect()
    }
}
