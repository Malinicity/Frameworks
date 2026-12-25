use super::WireAct;
use super::build::Timed;
use super::fields::{Origin, origin};
use super::files::{Action, Dialog};
use super::reference::Msg::{Seek, Taken};
use super::{MenuKey, Message, Studio, keys};
use crate::graph::CameraRequest;
use held::leaves_the_build_alone;
use iced::{Task, widget::operation};
use visual::graph::{Edit, GraphError};

mod held;

impl Studio {
    pub(super) fn advance(&mut self, message: Message) -> Task<Message> {
        let narrowed = self.narrows();
        let shown = self.beside();
        let asked = self.files.dialog.is_some();
        let deciding = matches!(self.files.dialog, Some(Dialog::Impact { .. }));
        let about = self.palette_about();
        let layer = self.layer();
        let task = self.handle(message);
        if deciding && self.files.dialog.is_none() {
            // The canvas takes the keyboard after this decision, below.
            self.files.invoker = None;
        }
        let task = self.beneath(layer, task);
        self.follow_declarations();
        if about != self.palette_about() {
            self.seek_palette();
        }
        self.watch_request();
        let task = Task::batch([task, self.follow_reference()]);
        let task = if self.files.dialog.is_none()
            && let Some(reply) = self.build.resume_reply()
        {
            Task::batch([task, self.build_message(reply)])
        } else {
            task
        };
        let task = if shown == self.beside() {
            task
        } else {
            Task::batch([task, self.reset_side_scroll()])
        };
        if !narrowed && self.narrows() {
            return Task::batch([task, operation::focus(keys::OFFER_ID)]);
        }
        if !asked && matches!(self.files.dialog, Some(Dialog::Impact { .. })) {
            // A field behind the decision would otherwise capture Enter.
            return Task::batch([task, operation::focus(super::files::NO_FIELD_ID)]);
        }
        if deciding && self.files.dialog.is_none() {
            // Undo is a canvas shortcut, and the decision took the focus.
            return Task::batch([task, operation::focus(crate::graph::CANVAS_ID)]);
        }
        task
    }

    fn handle(&mut self, message: Message) -> Task<Message> {
        // What nobody did dismisses nothing and is neither held back nor lost.
        let unprompted = origin(&message) == Origin::Itself;
        if !unprompted && self.held_off(&message) {
            return Task::none();
        }
        // Assistive technology is served beside the interaction: its own traffic
        // dismisses nothing and is not held back by a pending decision.
        let message = match message {
            Message::Access(signal) => return self.assist(signal),
            Message::Resize(msg) => return self.resize(msg),
            // What the engine answers is not lost to a decision it did not ask.
            Message::Reference(answer @ Taken(..)) => return self.reference(answer),
            Message::Authoring(msg) => return self.authoring_message(msg),
            Message::Assets(msg) => return self.assets_message(msg),
            Message::ResourceTools(msg) => return self.resource_tools_message(msg),
            Message::Designer(msg) => return self.designer_message(msg),
            Message::Run(event) if unprompted => return self.run_message(event),
            Message::Run(stop @ super::run::Msg::Stop) => return self.run_message(stop),
            Message::Build(super::build::Msg::Export(event)) => {
                if !unprompted {
                    (self.menu, self.submenu) = (None, None);
                }
                return self.export_message(event);
            }
            Message::Build(stop @ super::build::Msg::Cancel) => return self.build_message(stop),
            Message::Build(
                reply @ (super::build::Msg::Done(..)
                | super::build::Msg::Committed(..)
                | super::build::Msg::Installed(..)),
            ) => {
                if self.files.dialog.is_some() {
                    if let Some(token) = self.build.defer(reply) {
                        // What follows waits for the user; its times are apart.
                        self.note_stage(token, Timed::Deferred, None);
                    }
                    return Task::none();
                }
                return self.build_message(reply);
            }
            Message::DismissPopup if self.files.dialog.is_some() => {
                return self.file_action(Action::Cancel);
            }
            Message::File(Action::Cancel)
                if self.files.dialog.is_some() && self.build.holding() =>
            {
                return self.file_action(Action::Cancel);
            }
            other => other,
        };
        // The question about the scenes is part of what is being activated.
        let asking = matches!(self.files.dialog, Some(Dialog::Migrate(_)));
        if self.build.holding() && !asking && !unprompted && !leaves_the_build_alone(&message) {
            self.status = "The build is being activated · try again in a moment";
            return Task::none();
        }
        if !unprompted
            && !matches!(
                &message,
                Message::DockScroll(..)
                    | Message::Menu(_)
                    | Message::Submenu(_)
                    | Message::MenuKey(_)
                    | Message::Shortcut(super::Command::MenuBar)
                    | Message::File(Action::Default)
                    | Message::Search(_)
                    | Message::Seek(_)
                    | Message::Name(_)
            )
        {
            self.menu = None;
            self.submenu = None;
            self.menu_cursor = None;
        }
        if !unprompted && !matches!(message, Message::DockScroll(..)) {
            self.context = None;
            if !matches!(
                message,
                Message::Wire(WireAct::Choose(_)) | Message::Reference(Seek(_))
            ) {
                self.offer = None;
            }
            if !matches!(message, Message::Given(_) | Message::FocusStep(_)) {
                self.leave_value(&message);
            }
        }
        if self.files.dialog.is_some() && !unprompted {
            match &message {
                Message::DismissPopup => return self.file_action(Action::Cancel),
                Message::File(_) | Message::FocusStep(_) | Message::DockScroll(..) => {}
                // The preferences and the build settings have these buttons.
                Message::Contrast | Message::Build(super::build::Msg::Profile) => {}
                // A pending file decision owns the interaction.
                _ => return Task::none(),
            }
        }
        let revision = self.session().revision();
        match message {
            Message::MenuKey(key) => return self.menu_key(key),
            Message::File(Action::Default) if self.menu.is_some() => {
                return self.menu_key(MenuKey::Activate);
            }
            Message::File(action) => return self.file_action(action),
            Message::DockScroll(dock, graph, offset) => {
                if self.dock == dock && self.workspace.active == graph {
                    self.dock_scroll = offset;
                }
            }
            Message::Shortcut(command) => {
                if let Some(message) = self.hub_chord(command).message(self) {
                    return self.update(message);
                }
            }
            Message::FocusCanvas => {
                self.declarations.explored = false;
                return operation::focus(crate::graph::CANVAS_ID);
            }
            Message::Outside(command) => return super::selection::outside(command),
            Message::FocusStep(reverse) => {
                if self.files.step_focus(reverse) {
                    return Task::none();
                }
                return super::selection::step(self.files.dialog.is_some(), reverse);
            }
            Message::FocusSearch => {
                self.explorer = true;
                return operation::focus(keys::SEARCH_ID);
            }
            Message::FocusPalette => return self.open_palette(None),
            Message::BeginRename => return self.begin_rename(),
            Message::CycleTab(reverse) => {
                let next = self.workspace.next_open(reverse);
                return self.update(Message::OpenGraph(next));
            }
            Message::CycleGraph(reverse) => return self.cycle_graph(reverse),
            Message::CycleNode(reverse, extend) => return self.cycle_node(reverse, extend),
            Message::Nudge(direction) => self.nudge_selection(direction),
            Message::AddFrame => self.add_frame(),
            Message::FrameContext(tab, expected, id, action) => {
                if self.current(tab, expected) {
                    if self.session().graph().frame(id).is_none() {
                        self.status = GraphError::MissingFrame.message();
                    } else {
                        return self.frame_action(id, action);
                    }
                }
            }
            Message::SelectFrame(tab, expected, id) => {
                if self.current(tab, expected) {
                    self.select_frame(id);
                }
            }
            Message::FrameCommit(tab, expected, id, rect) => {
                if self.current(tab, expected) {
                    self.layout_frame(id, rect);
                }
            }
            Message::OpenContext(request) => {
                if request.tab == self.workspace.active && request.revision == revision {
                    if let crate::graph::ContextTarget::Frame(id) = request.target {
                        // Keep the node selection for explicit membership commands.
                        if self.selection.is_empty() {
                            self.select_frame(id);
                        }
                    } else if let Some(id) = request.target.node()
                        && self.selection.binary_search(&id).is_err()
                    {
                        self.select(Some(id));
                    }
                    self.context = Some(request);
                } else {
                    self.status = GraphError::StaleRevision.message();
                }
            }
            Message::Wire(act) => self.wire(act),
            Message::Given(message) => return self.give(message),
            Message::Reference(message) => return self.reference(message),
            Message::Reject(error) => self.status = error.message(),
            Message::Copy => self.copy_selection(false),
            Message::Cut => self.copy_selection(true),
            Message::Paste(position) => self.paste(position),
            // Add Node of the graph's menu: what is picked goes where it was opened.
            Message::AddHere(position) => return self.open_palette(Some(position)),
            Message::GraphMenu(tab) => {
                self.graph_menu = if self.graph_menu == tab { None } else { tab };
            }
            Message::Access(_)
            | Message::Resize(_)
            | Message::Authoring(_)
            | Message::Assets(_)
            | Message::ResourceTools(_)
            | Message::Designer(_)
            | Message::DismissPopup
            | Message::Escape => {}
            Message::Contrast => {
                let chosen = crate::theme::contrast().toggled();
                crate::theme::set_contrast(chosen);
                self.prefs.contrast = chosen;
                // One short line in the state folder; a failure only loses
                // the preference for the next start.
                self.store_preferences();
            }
            Message::Nav(nav) => return self.navigate(nav),
            Message::OpenGraph(tab) => {
                self.graph_menu = None;
                let old = self.workspace.active;
                if self.workspace.get(tab.document()).is_some() {
                    self.leave(tab);
                }
                self.workspace.open(tab);
                if old != self.workspace.active {
                    return self.shown("Graph opened");
                }
            }
            Message::CloseGraph(tab) => {
                if self.workspace.is_last_tab_of_document(tab) {
                    return self.close_document(tab.document());
                }
                let old = self.workspace.active;
                self.workspace.close(tab);
                if old != self.workspace.active {
                    return self.shown("Graph opened");
                }
            }
            Message::ToggleGroup(group) => self.toggle_group(group),
            Message::ReadModules => self.read_modules(),
            Message::Declare(act) => return self.declare(act),
            Message::Content(message) => return self.content_message(message),
            Message::Snap => self.snap = !self.snap,
            Message::Menu(menu) => {
                self.menu = (self.menu != Some(menu)).then_some(menu);
                self.submenu = None;
                self.menu_cursor = None;
            }
            Message::Submenu(menu) => {
                self.submenu = (self.submenu != Some(menu)).then_some(menu);
                self.menu_cursor = None;
            }
            Message::Right(tab) => {
                self.add_position = None;
                self.right = tab;
                self.inspector = true;
            }
            Message::Dock(tab) => {
                let changed = self.dock != tab;
                self.dock = tab;
                self.diagnostics = true;
                let read = self.dock_opened(tab);
                if changed {
                    return Task::batch([read, self.reset_dock_scroll()]);
                }
                return read;
            }
            Message::Camera(action) => {
                if let Some(sequence) = self.camera.sequence.checked_add(1) {
                    self.camera = CameraRequest { sequence, action };
                } else {
                    self.status = GraphError::Exhausted.message();
                }
            }
            Message::Minimap => self.minimap = !self.minimap,
            Message::Focus => {
                let visible = !self.explorer && !self.inspector;
                self.explorer = visible;
                self.inspector = visible;
                self.diagnostics = visible;
            }
            Message::Select(id) => self.select(id),
            Message::SelectNode(tab, expected, id, combine) => {
                if self.current(tab, expected) {
                    self.select_nodes(&[id], combine);
                }
            }
            Message::SelectAll => self.select_all(),
            Message::SelectLinked(reach) => self.select_linked(reach),
            Message::SelectArea(tab, expected, area, combine) => {
                if self.current(tab, expected) {
                    self.select_area(area, combine);
                }
            }
            Message::MoveGroup(tab, expected, anchor, position) => {
                if self.current(tab, expected) {
                    self.move_selection(anchor, position);
                }
            }
            Message::DisconnectSelection => self.disconnect_selection(),
            Message::Arrange(arrangement) => self.arrange_selection(arrangement),
            Message::Create(tab, revision, made, at) => {
                return self.create(tab, revision, made, at);
            }
            Message::Commit(tab, revision, edit) => {
                if tab == self.workspace.active {
                    self.commit(revision, edit);
                } else {
                    self.status = GraphError::StaleRevision.message();
                }
            }
            Message::SetEnabled(_) | Message::SetBreakpoint(_) | Message::SetDevelopment(_) => {
                if let Some(node) = self
                    .selected()
                    .and_then(|id| self.session().graph().node(id))
                {
                    let id = node.id();
                    let mut properties = node.properties();
                    match message {
                        Message::SetEnabled(enabled) => properties.enabled = enabled,
                        Message::SetBreakpoint(breakpoint) => properties.breakpoint = breakpoint,
                        Message::SetDevelopment(only) => properties.development = only,
                        _ => {}
                    }
                    self.commit(revision, Edit::Properties(id, properties));
                }
            }
            Message::Add(kind) => {
                if let Some(node) = self.declarations.replacing.take() {
                    self.add_position = None;
                    self.replace_with(node, kind);
                    return Task::none();
                }
                let position = match self.add_position.take() {
                    Some(position) => position,
                    None => self.next_position(kind),
                };
                self.place(kind, position);
            }
            Message::Delete => self.delete_selection(),
            Message::Duplicate => self.duplicate_selection(),
            Message::Undo | Message::Redo => {
                let result = if matches!(message, Message::Undo) {
                    self.workspace.undo(revision)
                } else {
                    self.workspace.redo(revision)
                };
                if result == Ok(true) {
                    return self.shown("History updated in another graph");
                }
                self.refresh_selection_keeping_symbol();
                self.status = match result {
                    Ok(_) => "History updated · new revision",
                    Err(error) => error.message(),
                };
            }
            Message::AddFirst => {
                if let Some(first) = self.first_in_palette() {
                    return self.update(first);
                }
            }
            Message::Search(value) => {
                self.search = value;
                self.seek_palette();
                return self.reset_side_scroll();
            }
            Message::Seek(value) => self.sought = value,
            Message::Name(value) => {
                self.name = value;
                self.clear_name_error();
            }
            Message::Rename => {
                if let Some(id) = self.selected_frame {
                    self.rename_frame(id);
                } else if let Some(id) = self.selected() {
                    self.commit(revision, Edit::Rename(id, self.name.clone()));
                }
            }
            Message::Inspector => self.inspector = !self.inspector,
            Message::Explorer => self.explorer = !self.explorer,
            Message::ResetWorkspace => {
                (self.explorer, self.inspector, self.diagnostics) = (true, true, true);
                self.sizes.reset();
            }
            Message::Diagnostics => self.diagnostics = !self.diagnostics,
            Message::Build(message) => return self.build_message(message),
            Message::Run(message) => return self.run_message(message),
            Message::Validate => {
                self.status = if self.declarations.findings().is_empty() {
                    "No findings in variables and functions"
                } else {
                    "This document has findings, listed in Diagnostics"
                };
            }
            Message::Aid(aid) => return self.aid(aid),
        }
        Task::none()
    }
}

#[cfg(test)]
mod tests;
