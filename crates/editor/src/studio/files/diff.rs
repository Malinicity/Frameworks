//! Two versions of a document side by side: what differs between them, one
//! change at a time, as the Diff tool of Unreal shows two Blueprints. Nothing
//! is changed and nothing is merged.

mod facts;

use super::merge::words::{describe, holds};
use crate::graph::{CameraAction, node_bounds};
use crate::studio::build::Target;
use std::cell::Cell;
use std::fmt;
use visual::authoring::Authoring;
use visual::document::{Difference, DocumentData, Edited, GraphId, Subject, differences};
use visual::graph::{FrameId, ImportError, NodeId, Position};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Msg {
    Choose(usize),
    Previous,
    Next,
    /// Close the comparison and show the chosen change where it is.
    Go,
}

/// One thing that differs.
pub struct Change {
    pub label: String,
    pub subject: Subject,
    /// Only where something stands or what a comment says.
    pub looks: bool,
    /// Where it is in the open document. `None` for what was taken out.
    pub there: Option<Target>,
}

/// One thing said about the chosen change, on each side that has it.
#[derive(Debug, Eq, PartialEq)]
pub struct Fact {
    pub name: String,
    pub before: Option<String>,
    pub after: Option<String>,
}

impl Fact {
    pub fn differs(&self) -> bool {
        self.before != self.after
    }
}

/// What one of the two canvases shows of the chosen change.
#[derive(Clone, Copy, Debug, Default)]
pub struct Shown {
    pub graph: Option<GraphId>,
    pub node: Option<NodeId>,
    pub frame: Option<FrameId>,
    pub camera: CameraAction,
}

pub struct Side {
    pub data: DocumentData,
    pub authoring: Authoring,
}

pub struct Diff {
    pub title: String,
    /// The file, then the open document.
    pub sides: [Side; 2],
    /// What the first side is called: the saved file, or the name of another.
    pub before: String,
    /// What means something first, then what only moved.
    pub changes: Vec<Change>,
    pub chosen: usize,
    pub shown: [Shown; 2],
    pub facts: Vec<Fact>,
    /// Grows with each choice, so that each canvas moves its camera once.
    pub sequence: u64,
    pub zoom: [Cell<u16>; 2],
}

const fn node_of(subject: Subject) -> Option<(GraphId, usize)> {
    match subject {
        Subject::Node(graph, node)
        | Subject::Layout(graph, node)
        | Subject::Input(graph, node, _)
        | Subject::Output(graph, node, _) => Some((graph, node)),
        _ => None,
    }
}

/// The changes from the file to the document, what means something first.
fn changes([before, after]: &[Side; 2]) -> Vec<Change> {
    let found = differences(&before.data, &after.data);
    // Where an added or a deleted node stands is not a change of its own.
    let is_new = |graph, node| {
        let there = Subject::Node(graph, node);
        let mut all = found.iter();
        all.any(|held| held.subject == there && held.edited != Edited::Changed)
    };
    let seen = |held: &&Difference| match held.subject {
        Subject::Layout(graph, node) => !is_new(graph, node),
        _ => true,
    };
    let is_looks =
        |held: &&Difference| matches!(held.subject, Subject::Layout(..) | Subject::Frame(..));
    let (looks, means): (Vec<&Difference>, Vec<&Difference>) =
        found.iter().filter(seen).partition(is_looks);
    let all = means.into_iter().chain(looks);
    all.map(|held| change([after, before], *held)).collect()
}

fn change(sides: [&Side; 2], held: Difference) -> Change {
    let data = sides.map(|side| &side.data);
    let [after, _] = data;
    let subject = held.subject;
    let mut label = [held.edited.label(), " · "].concat();
    label.push_str(&describe(data, subject));
    // The title a node is drawn with, which its declaration may give.
    let record = |side: &Side| {
        let (graph, id) = node_of(subject)?;
        let session = side.authoring.session(graph)?;
        let mut nodes = session.graph().nodes();
        let found = nodes.find(|held| held.id().number() == id)?;
        Some((String::from(found.title()), found.position()))
    };
    let [new, old] = sides.map(record);
    if let Some((title, _)) = new.as_ref().or(old.as_ref()) {
        label.push_str("  ·  ");
        label.push_str(title);
    }
    let document = after.id.number();
    let there = held.edited != Edited::Removed && holds(after, subject);
    let target = match (subject, subject.graph()) {
        (Subject::Declaration(symbol), _) => Some(Target::Declaration { document, symbol }),
        (_, Some(graph)) => Some(Target::Graph {
            document,
            graph,
            at: new.map(|(_, position)| position),
        }),
        (_, None) => None,
    };
    Change {
        label,
        subject,
        looks: matches!(subject, Subject::Layout(..) | Subject::Frame(..)),
        there: target.filter(|_| there),
    }
}

impl fmt::Debug for Diff {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut held = formatter.debug_struct("Diff");
        held.field("title", &self.title).finish_non_exhaustive()
    }
}

impl Side {
    fn restore(data: DocumentData) -> Result<Self, ImportError> {
        let authoring = Authoring::restore(&data)?;
        Ok(Self { data, authoring })
    }

    /// What the canvas of this side shows of `subject`, and where it would
    /// put it if this side does not have it.
    fn focus(&self, subject: Subject) -> (Shown, Option<Position>) {
        let graph = subject.graph();
        let session = graph.and_then(|graph| self.authoring.session(graph));
        let mut shown = Shown {
            graph: graph.filter(|_| session.is_some()),
            ..Shown::default()
        };
        let Some(session) = session else {
            return (shown, None);
        };
        let held = session.graph();
        let mut place = None;
        if let Some((_, id)) = node_of(subject) {
            let found = held.nodes().find(|node| node.id().number() == id);
            shown.node = found.map(|node| node.id());
            place = found.map(|node| {
                let area = node_bounds(node);
                let (x, y) = (area.center_x(), area.center_y());
                Position::new(x as i32, y as i32)
            });
        } else if let Subject::Frame(_, id) = subject {
            let found = held.frames().find(|frame| frame.id().number() == id);
            shown.frame = found.map(|frame| frame.id());
            place = found.map(|frame| {
                let rect = frame.rect();
                let at = rect.position();
                let x = at.x().saturating_add_unsigned(rect.width() / 2);
                let y = at.y().saturating_add_unsigned(rect.height() / 2);
                Position::new(x, y)
            });
        }
        (shown, place)
    }
}

impl Diff {
    /// The comparison of `before`, a file, with `after`, the open document.
    pub fn new(
        title: String,
        before: DocumentData,
        after: DocumentData,
    ) -> Result<Self, ImportError> {
        let sides = [Side::restore(before)?, Side::restore(after)?];
        let changes = changes(&sides);
        let mut made = Self {
            title,
            sides,
            before: String::from("Saved file"),
            changes,
            chosen: 0,
            shown: Default::default(),
            facts: Vec::new(),
            sequence: 0,
            zoom: Default::default(),
        };
        made.choose(0);
        Ok(made)
    }

    pub fn choose(&mut self, index: usize) {
        let Some(change) = self.changes.get(index) else {
            return;
        };
        let subject = change.subject;
        self.chosen = index;
        self.sequence = self.sequence.saturating_add(1);
        let [(old, was), (new, is)] =
            [&self.sides[0], &self.sides[1]].map(|side| side.focus(subject));
        self.shown = [(old, was.or(is)), (new, is.or(was))].map(|(mut shown, place)| {
            shown.camera = place.map_or(CameraAction::FrameAll, CameraAction::Center);
            shown
        });
        let [before, after] = [&self.sides[0], &self.sides[1]].map(|side| facts::of(side, subject));
        self.facts = facts::paired(before, after);
    }

    /// The change before or after the chosen one, round at the ends.
    pub fn step(&mut self, back: bool) {
        let count = self.changes.len();
        if count == 0 {
            return;
        }
        let by = if back { count - 1 } else { 1 };
        self.choose((self.chosen + by) % count);
    }

    /// Where the chosen change is in the open document: the node itself when
    /// it is one and it is still there.
    pub fn there(&self) -> Option<Target> {
        let there = self.changes.get(self.chosen)?.there?;
        match (there, self.shown[1].node) {
            (
                Target::Graph {
                    document, graph, ..
                },
                Some(node),
            ) => Some(Target::Node {
                document,
                graph,
                node,
            }),
            _ => Some(there),
        }
    }
}
