//! The one way to change the content of a graph that belongs to a document.
//!
//! [`Editing`] is consumed by the operation it performs, so a history step of
//! the document is always exactly one recorded operation, and the graph's
//! session is never handed out.

use super::Authoring;
use super::history::Step;
use crate::document::GraphId;
use crate::graph::{
    Edit, FrameId, FrameRect, GraphError, Kind, MembershipEdit, NodeId, NodeTemplate, Position,
    Revision, Rewire, Session, Trigger, Watched, can_be_read,
};
use crate::semantic::Variable;

/// The right to perform one operation on one graph of a document.
#[must_use = "an edit does nothing until one operation is performed with it"]
pub struct Editing<'a> {
    authoring: &'a mut Authoring,
    graph: GraphId,
}

impl Authoring {
    /// Begin one edit of `graph`.
    pub fn edit(&mut self, graph: GraphId) -> Editing<'_> {
        Editing {
            authoring: self,
            graph,
        }
    }

    /// Whether `graph` is the body of a macro another document declares.
    pub fn is_borrowed(&self, graph: GraphId) -> bool {
        let found = self.symbols.macro_of(graph);
        found.is_some_and(|item| !item.source.is_here())
    }

    /// A new node of `kind` as it would be placed in `graph`.
    pub(crate) fn template(
        &self,
        graph: GraphId,
        kind: Kind,
        position: Position,
    ) -> Result<NodeTemplate, GraphError> {
        self.admit_kind(kind, graph)?;
        if !kind.is_resolved() {
            return Ok(NodeTemplate::new(kind, position));
        }
        let resolved = self.symbols.contract(kind, |id| self.name(id));
        let contract = resolved.ok_or(GraphError::Unresolved)?;
        Ok(NodeTemplate::resolved(kind, position, contract))
    }

    /// Run one session operation and, if it recorded anything, make it the
    /// newest step of the document.
    pub(super) fn record_edit<T>(
        &mut self,
        graph: GraphId,
        run: impl FnOnce(&mut Session) -> Result<T, GraphError>,
    ) -> Result<T, GraphError> {
        self.record_edit_with(graph, true, run)
    }

    /// [`Authoring::record_edit`]; `semantic` says whether what was edited is
    /// part of what the program means, or only how it is shown.
    fn record_edit_with<T>(
        &mut self,
        graph: GraphId,
        semantic: bool,
        run: impl FnOnce(&mut Session) -> Result<T, GraphError>,
    ) -> Result<T, GraphError> {
        self.admit_step()?;
        if self.is_borrowed(graph) {
            return Err(GraphError::DeclaredElsewhere);
        }
        let session = &mut self.slot_mut(graph)?.session;
        let before = session.content();
        let full = session.history_is_full();
        // A session reports a full history as spent capacity; the document
        // says which capacity, because the person editing can act on it.
        let result = run(session).map_err(|error| match error {
            GraphError::Capacity if full => GraphError::HistoryFull,
            other => other,
        });
        if session.content() != before {
            self.branch();
            self.history.push(Step::Graph { graph, semantic });
            self.cursor += 1;
            self.stamp += 1;
            if semantic {
                self.semantic_stamp = self.stamp;
            }
        }
        result
    }

    /// Whether `edit` changes what the program means. A position, a node's
    /// title and a breakpoint only change how it is shown or debugged.
    fn means(&self, graph: GraphId, edit: &Edit) -> bool {
        match edit {
            Edit::Move(..)
            | Edit::Rename(..)
            | Edit::Trigger(..)
            | Edit::ClearBreakpoints
            | Edit::SwitchBreakpoints(_) => false,
            Edit::Properties(id, wanted) => self
                .session(graph)
                .and_then(|session| session.graph().node(*id))
                .is_none_or(|node| {
                    let held = node.properties();
                    held.target != wanted.target || held.enabled != wanted.enabled
                }),
            _ => true,
        }
    }

    /// The variables a breakpoint of `graph` reads are locals of its function,
    /// of a type that can be read and that of what each is compared with.
    fn admit_variables(&self, graph: GraphId, trigger: &Trigger) -> Result<(), GraphError> {
        for watched in trigger.reads() {
            let Watched::Variable(id) = watched else {
                continue;
            };
            let mut held = self.locals_of(graph);
            let held = held.find(|held| held.id == id);
            let asked = trigger.condition.filter(|held| held.value == watched);
            let admitted = held.is_some_and(|held| {
                can_be_read(held.ty()) && asked.is_none_or(|asked| asked.against.ty() == held.ty())
            });
            if !admitted {
                return Err(GraphError::InvalidBreakpoint);
            }
        }
        Ok(())
    }

    /// The local variables of the function whose body is `graph`.
    pub fn locals_of(&self, graph: GraphId) -> impl Iterator<Item = &Variable> {
        let functions = self.symbols.functions.iter();
        let owner = functions.filter(move |held| held.graph == graph);
        owner.flat_map(|held| self.symbols.locals(held.id))
    }

    /// An edit as the document admits it. A node that refers to a declaration
    /// must be visible where it lands, and takes its contract from here
    /// whatever contract it arrived with.
    fn admit_edit(&self, graph: GraphId, edit: Edit) -> Result<Edit, GraphError> {
        match edit {
            Edit::Paste(template, position) => {
                let kind = template.kind();
                self.admit_kind(kind, graph)?;
                let template = match self.symbols.contract(kind, |id| self.name(id)) {
                    Some(contract) => template.with_contract(contract),
                    None => template,
                };
                Ok(Edit::Paste(template, position))
            }
            Edit::Literal(id, value) => {
                self.symbols
                    .admit_value(&value)
                    .map_err(|_| GraphError::InvalidLiteral)?;
                Ok(Edit::Literal(id, value))
            }
            // The graph judges its outputs; only the document knows variables.
            Edit::Trigger(id, trigger) => {
                self.admit_variables(graph, &trigger)?;
                Ok(Edit::Trigger(id, trigger))
            }
            Edit::Give(input, Some(value)) => {
                self.symbols
                    .admit_value(&value)
                    .map_err(|_| GraphError::InvalidLiteral)?;
                Ok(Edit::Give(input, Some(value)))
            }
            Edit::Duplicate(id) => {
                let session = self.session(graph).ok_or(GraphError::StaleRevision)?;
                let node = session.graph().node(id).ok_or(GraphError::MissingNode)?;
                self.admit_kind(node.kind(), graph)?;
                // A copy of the node alone would share the body it owns.
                if self.owns_body(node.kind()) {
                    return Err(GraphError::OutOfScope);
                }
                Ok(Edit::Duplicate(id))
            }
            other => Ok(other),
        }
    }
}

impl Editing<'_> {
    pub fn apply(self, expected: Revision, edit: Edit) -> Result<Option<NodeId>, GraphError> {
        let edit = self.authoring.admit_edit(self.graph, edit)?;
        let semantic = self.authoring.means(self.graph, &edit);
        self.authoring
            .record_edit_with(self.graph, semantic, |session| {
                session.apply(expected, edit)
            })
    }

    /// Place a node of `place`, if one is given, and change connections with
    /// it as one step.
    pub fn rewire(
        self,
        expected: Revision,
        place: Option<(Kind, Position)>,
        rewire: &Rewire,
    ) -> Result<Option<NodeId>, GraphError> {
        let template = match place {
            Some((kind, position)) => Some(self.authoring.template(self.graph, kind, position)?),
            None => None,
        };
        self.authoring.record_edit(self.graph, |session| {
            session.rewire(expected, template, rewire)
        })
    }

    pub fn move_nodes(
        self,
        expected: Revision,
        moves: Vec<(NodeId, Position)>,
    ) -> Result<(), GraphError> {
        self.authoring
            .record_edit_with(self.graph, false, |session| {
                session.move_nodes(expected, moves)
            })
    }

    pub fn delete_nodes(self, expected: Revision, ids: &[NodeId]) -> Result<(), GraphError> {
        self.authoring
            .record_edit(self.graph, |session| session.delete_nodes(expected, ids))
    }

    pub fn disconnect_nodes(self, expected: Revision, ids: &[NodeId]) -> Result<(), GraphError> {
        self.authoring.record_edit(self.graph, |session| {
            session.disconnect_nodes(expected, ids)
        })
    }

    pub fn add_frame(
        self,
        expected: Revision,
        title: &str,
        rect: FrameRect,
        members: &[NodeId],
    ) -> Result<FrameId, GraphError> {
        self.authoring
            .record_edit_with(self.graph, false, |session| {
                session.add_frame(expected, title, rect, members)
            })
    }

    pub fn delete_frame(self, expected: Revision, id: FrameId) -> Result<(), GraphError> {
        self.authoring
            .record_edit_with(self.graph, false, |session| {
                session.delete_frame(expected, id)
            })
    }

    pub fn rename_frame(
        self,
        expected: Revision,
        id: FrameId,
        title: &str,
    ) -> Result<(), GraphError> {
        self.authoring
            .record_edit_with(self.graph, false, |session| {
                session.rename_frame(expected, id, title)
            })
    }

    pub fn edit_frame_members(
        self,
        expected: Revision,
        id: FrameId,
        edit: MembershipEdit,
        selection: &[NodeId],
    ) -> Result<(), GraphError> {
        self.authoring
            .record_edit_with(self.graph, false, |session| {
                session.edit_frame_members(expected, id, edit, selection)
            })
    }

    pub fn layout_frame(
        self,
        expected: Revision,
        id: FrameId,
        rect: FrameRect,
    ) -> Result<(), GraphError> {
        self.authoring
            .record_edit_with(self.graph, false, |session| {
                session.layout_frame(expected, id, rect)
            })
    }
}
