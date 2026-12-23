//! Where the running game has been, as the graph shows it.

use super::super::Studio;
use super::super::build::Target;
use super::super::workspace::Workspace;
use crate::graph::Lit;
use debugger::Passage;
use std::collections::BTreeMap;
use std::time::Instant;
use visual::document::GraphId;
use visual::graph::{EdgeId, NodeId, ValueType};

/// The wires of execution that lead into each node of a graph.
type Feeds = BTreeMap<NodeId, Vec<(EdgeId, NodeId)>>;

fn feeds(workspace: &Workspace, document: u128, graph: GraphId) -> Feeds {
    let mut feeds = Feeds::new();
    let mut held = workspace.documents().iter();
    let found = held.find(|held| held.id().number() == document);
    let session = found.and_then(|held| held.authoring().session(graph));
    let Some(graph) = session.map(|session| session.graph()) else {
        return feeds;
    };
    for link in graph.edges() {
        let executes = graph.node(link.from.node).is_some_and(|node| {
            let mut outputs = node.outputs().iter();
            outputs.any(|spec| spec.pin == link.from.pin && spec.ty == ValueType::Execution)
        });
        if executes {
            let into = feeds.entry(link.to.node).or_default();
            into.push((link.id, link.from.node));
        }
    }
    feeds
}

impl Studio {
    /// Light what execution arrived at since the last look, for the instance
    /// chosen when one is.
    pub(super) fn lit_by(&mut self, passage: &Passage) {
        let now = Instant::now();
        let mut graphs: BTreeMap<(u128, GraphId), Feeds> = BTreeMap::new();
        for pass in &passage.passes {
            if let Some(only) = self.run.only
                && pass.instance != 0
                && pass.instance != only
            {
                continue;
            }
            let Some(Target::Node {
                document,
                graph,
                node,
            }) = self.run.sites.target_at(pass.site)
            else {
                continue;
            };
            let workspace = &self.workspace;
            let found = graphs
                .entry((document, graph))
                .or_insert_with(|| feeds(workspace, document, graph));
            let into = found.get(&node).map(Vec::as_slice);
            let none: &[(EdgeId, NodeId)] = &[];
            let into = match into {
                Some(into) => into,
                None => none,
            };
            self.run.lit.arrive((document, graph, node), into, now);
        }
        self.run.lit.dropped += passage.dropped;
    }

    /// The marks to draw on the graph in front, and the document they are of.
    pub(in crate::studio) fn run_lit(&self) -> Option<(&Lit, u128)> {
        let document = self.workspace.document()?;
        Some((&self.run.lit, document.id().number()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::studio::draft::{Draft, Outcome};
    use std::time::Duration;
    use visual::graph::{Kind, Pin};

    #[test]
    fn the_path_of_a_run_stays_lit_until_the_run_ends() -> Outcome {
        let mut draft = Draft::new(9)?;
        let (_, graph, entry) = draft.function("said")?;
        let start = Instant::now();
        let second = Duration::from_secs(1);
        let mut run = crate::studio::run::State::new();
        run.lit = Lit::new(second * 4);
        run.lit.arrive((9, graph, entry), &[], start);
        let later = start + second * 600;
        let kept: Vec<_> = run.lit.nodes(9, graph, later).collect();
        assert_eq!(kept, [(entry, 0.625)]);
        assert!(run.lit.animating(later));
        run.end();
        assert_eq!(run.lit.nodes(9, graph, later).count(), 0);
        assert!(!run.lit.animating(later));
        // With the highlight off nothing is shown at all.
        let mut off = Lit::new(Duration::ZERO);
        off.arrive((9, graph, entry), &[], start);
        assert_eq!(off.nodes(9, graph, start).count(), 0);
        assert!(!off.animating(start));
        Ok(())
    }

    #[test]
    fn the_wire_lit_is_the_one_execution_came_through_and_both_dim() -> Outcome {
        // Two prints that lead into the same return.
        let mut draft = Draft::new(9)?;
        let (id, graph, entry) = draft.function("said")?;
        let [branch, other] = [
            draft.place(graph, Kind::Print)?,
            draft.place(graph, Kind::Print)?,
        ];
        let joined = draft.place(graph, Kind::Return(id))?;
        draft.connect(graph, (entry, Pin::Next), (branch, Pin::Enter))?;
        draft.connect(graph, (branch, Pin::Next), (joined, Pin::Enter))?;
        draft.connect(graph, (other, Pin::Next), (joined, Pin::Enter))?;
        let held = draft.authoring.session(graph).ok_or("no graph")?;
        let links = held.graph().edges().filter(|link| link.to.node == joined);
        let feeds: Vec<_> = links.map(|link| (link.id, link.from.node)).collect();
        let came = feeds.iter().find(|(_, from)| *from == branch);
        let came = came.ok_or("not connected")?.0;
        let start = Instant::now();
        let second = Duration::from_secs(1);
        let mut lit = Lit::new(second * 4);
        lit.arrive((9, graph, other), &[], start);
        lit.arrive((9, graph, branch), &[], start);
        lit.arrive((9, graph, joined), &feeds, start);
        let wires: Vec<_> = lit.wires(9, graph, start + second).collect();
        assert_eq!(wires, [(came, 0.90625)]);
        assert_eq!(lit.nodes(9, graph, start + second).count(), 3);
        assert_eq!(lit.nodes(8, graph, start).count(), 0);
        assert!(lit.animating(start + second));
        // While the game is stopped nothing fades.
        lit.hold(Some(start + second));
        let held: Vec<_> = lit.wires(9, graph, start + second * 60).collect();
        assert_eq!(held, [(came, 0.90625)]);
        assert!(!lit.animating(start + second * 60));
        lit.hold(None);
        let dimmed: Vec<_> = lit.wires(9, graph, start + second * 5).collect();
        assert_eq!(dimmed, [(came, 0.625)]);
        assert!(lit.animating(start + second * 5));
        Ok(())
    }
}
