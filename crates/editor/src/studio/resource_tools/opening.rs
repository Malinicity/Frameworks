//! Opening the dialog: on what was applied, or on one tool and, when it was asked from a node, on
//! that node.

use super::{Form, Stage, tool_label};
use crate::studio::assets::{Found, NO_PROJECT};
use crate::studio::files::Dialog;
use crate::studio::{Message, Studio};
use iced::Task;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// The tool a dialog runs, and what it was asked to run it on.
#[derive(Debug)]
pub struct Run {
    pub label: String,
    /// The scene, as `res://`, and the node it was asked from.
    pub on: Option<(String, String)>,
    /// Whether the scenes and nodes are offered to be chosen.
    pub picking: bool,
    /// Whether `on` still waits for the project to be read.
    pub(super) unread: bool,
}

impl Run {
    /// Whether what it was opened on is not chosen yet.
    pub const fn waiting(&self) -> bool {
        self.unread && !self.picking
    }
}

impl Studio {
    /// Open the history of changes, or the run of the tool at `asked` on its node.
    pub(super) fn open_dialog(
        &mut self,
        asked: Option<(usize, Option<(String, String)>)>,
    ) -> Task<Message> {
        if self.files.dialog.is_some() {
            return Task::none();
        }
        let Some(root) = self.resource_project() else {
            self.status = NO_PROJECT;
            return Task::none();
        };
        let tools = self.offered_tools();
        if asked.as_ref().is_some_and(|(at, _)| *at >= tools.len()) {
            return Task::none();
        }
        self.history_for(&root);
        let kit = self.build.product.as_ref().map(|product| &product.tools);
        let left_out = kit.map_or_else(Vec::new, |kit| kit.left_out());
        let tool = asked.as_ref().map(|(at, _)| *at);
        let run = asked.map(|(at, on)| Run {
            label: tool_label(&tools, at),
            picking: on.is_none(),
            unread: on.is_some(),
            on,
        });
        let open = self.operation();
        let mut form = Form {
            tools,
            left_out,
            run,
            tool: None,
            values: Vec::new(),
            found: None,
            scene: None,
            nodes: Vec::new(),
            stage: Stage::Idle,
            note: None,
            legacy: None,
            aside: Vec::new(),
            interrupted: false,
            trouble: None,
            open,
            revision: 0,
            cancel: Arc::new(AtomicBool::new(false)),
        };
        if let Some(at) = tool {
            form.pick_tool(at);
        }
        self.files.ask(Dialog::ResourceTools(Box::new(form)));
        // A change that was cut off is shown; recovering it is asked for.
        Task::batch([
            Self::read_scenes(open, root.clone()),
            self.look_at(open, root),
        ])
    }

    /// Take the scenes of the project for the opening `open`. The node the dialog was opened on is
    /// chosen in them, and a tool that takes nothing then shows at once what it would change.
    pub(super) fn scenes_read(
        &mut self,
        open: u64,
        project: &Path,
        found: Result<Arc<Found>, String>,
    ) -> Task<Message> {
        let here = self.resource_project().as_deref() == Some(project);
        let Some(form) = self
            .resource_form()
            .filter(|form| here && form.open == open)
        else {
            return Task::none();
        };
        form.found = Some(found);
        // What was applied may have taken the chosen nodes with it: its answer stays.
        if matches!(form.stage, Stage::Applied) {
            return Task::none();
        }
        form.follow();
        let chosen = form.choose_asked();
        let takes_nothing = form
            .chosen_tool()
            .is_some_and(|tool| tool.params.is_empty());
        let clear = matches!(
            &self.files.dialog,
            Some(Dialog::ResourceTools(form)) if self.tools_blocked(form).is_none()
        );
        if chosen && takes_nothing && clear {
            self.preview_tool()
        } else {
            Task::none()
        }
    }
}
