//! What the Help menu tells: about the selected node, and about the tools and
//! variables that a build uses.

use super::files::{COMMANDS_ID, Dialog, NO_FIELD_ID};
use super::{Message, Studio};
use iced::Task;
use visual::document::GraphId;
use visual::graph::{Edit, GraphError, Node, PinSpec, Session, ValueType};
use visual::semantic::Symbols;

/// Something the Help and the Debug menus do.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Aid {
    About,
    Node,
    Environment,
    ClearBreakpoints,
    /// Every breakpoint on, or off without letting go of it.
    SwitchBreakpoints(bool),
    /// The commands of the menus, found by name.
    Commands,
    Shortcuts,
    BuildSettings,
}

fn pins<'a>(
    title: &str,
    of: impl Iterator<Item = &'a PinSpec>,
    symbols: &Symbols,
    out: &mut String,
) {
    let mut any = false;
    for pin in of {
        if !any {
            out.extend(["\n", title, "\n"]);
            any = true;
        }
        let ty = match pin.ty {
            ValueType::Data(ty) => symbols.type_name(ty),
            ValueType::Execution => String::from("what runs next"),
            ValueType::Unknown => String::from("its declaration is missing"),
        };
        out.extend(["    ", pin.label(), "  —  ", &ty, "\n"]);
    }
}

/// When the node acts, which is what tells one that reads from one that does.
pub(super) fn acts(runs: bool) -> &'static str {
    if runs {
        "It runs when execution reaches it, in order with the others."
    } else {
        "It only gives a value, worked out when something asks for it."
    }
}

impl Studio {
    /// What the engine says of a member or a class the node uses.
    fn engine_says(&self, symbols: &Symbols, node: &Node) -> Option<String> {
        let held = self.reference.held()?;
        let mut mentioned = node.kind().mentions();
        mentioned.find_map(|id| {
            if let Some((native, member)) = symbols.native_member(id) {
                let owner = held.catalog.owner(&native.name)?;
                let entry = owner.named(&member.name).next()?;
                let cost = entry.cost(owner).map(|cost| [cost, "\n\n"].concat());
                let name = [&*native.name, ".", &*member.name, "\n\n"].concat();
                return Some([&name, &cost.into_iter().collect::<String>(), &*entry.help].concat());
            }
            let owner = held.catalog.owner(&symbols.native(id)?.name)?;
            Some([&*owner.name, "\n\n", &owner.help].concat())
        })
    }

    fn node_help(&self) -> Option<String> {
        let document = self.workspace.document()?;
        let symbols = document.authoring().symbols();
        let node = self.session().graph().node(self.selected()?)?;
        let mut text = [node.title(), "  ·  ", node.kind().category(), "\n\n"].concat();
        let all = || node.inputs().iter().chain(node.outputs());
        let runs = all().any(|pin| pin.ty == ValueType::Execution);
        text.extend([acts(runs), "\n"]);
        pins("Takes", node.inputs().iter(), symbols, &mut text);
        pins("Gives", node.outputs().iter(), symbols, &mut text);
        if let Some(said) = self.engine_says(symbols, node) {
            text.extend(["\nFrom the engine: ", &said]);
        }
        Some(text)
    }

    fn tell(&mut self, title: &'static str, message: &'static str, path: String) {
        self.files.ask(Dialog::Notice {
            title,
            message,
            path,
        });
    }

    fn environment(&self) -> String {
        let mut text = String::new();
        let mut line = |name: &str, value: &str| text.extend([name, "  —  ", value, "\n"]);
        let shown = |path: &std::path::Path| crate::storage::display(path);
        let engine = super::run::project::engine(self.prefs.engine.as_deref());
        match &engine {
            Ok(engine) => line("Godot", &shown(engine)),
            Err(why) => line("Godot", why),
        }
        match self.project_folder() {
            Some(folder) => line("Project", &shown(folder.path())),
            None => line("Project", "None chosen: the editor's own"),
        }
        if let Some(store) = &self.build.store {
            line("Built libraries", &shown(store));
        }
        match builder::tools_in_use() {
            Some(tools) => tools.iter().for_each(|(name, held)| line(name, held)),
            None => line(
                "Compiler and linker",
                "not looked for yet: the next build does, and they are used while they stay the same",
            ),
        }
        let ignored = builder::ignored_variables();
        let names = if ignored.is_empty() {
            String::from("none is set")
        } else {
            ignored.join(", ")
        };
        line("Variables a build ignores", &names);
        text
    }

    pub(super) fn aid(&mut self, aid: Aid) -> Task<Message> {
        match aid {
            Aid::Node => match self.node_help() {
                Some(text) => self.tell("Documentation", "The selected node", text),
                None => self.status = "Select a node to read what it does",
            },
            Aid::Environment => {
                let text = self.environment();
                self.tell("Environment", "What a build uses on this computer", text);
            }
            Aid::BuildSettings => {
                self.files.ask(Dialog::BuildSettings);
                return iced::widget::operation::focus(NO_FIELD_ID);
            }
            Aid::Commands => {
                self.files.ask(Dialog::Commands(String::new()));
                return iced::widget::operation::focus(COMMANDS_ID);
            }
            Aid::Shortcuts => return self.open_shortcuts(),
            Aid::About => {
                self.status = "Frameworks · Rust / Iced 0.14.0 · Godot 4.8 target";
            }
            Aid::ClearBreakpoints => self.remove_every_point(),
            Aid::SwitchBreakpoints(on) => self.switch_every_point(on),
        }
        Task::none()
    }
}

impl super::workspace::Workspace {
    /// Turn the node breakpoints of every open graph on or off, or take them
    /// out with `None`, as one step of history in each. How many graphs
    /// changed.
    pub(super) fn every_breakpoint(&mut self, on: Option<bool>) -> Result<usize, GraphError> {
        let mut changed = 0;
        for (key, graph) in self.with_breakpoints() {
            let tab = self.tab(key, graph.number());
            let revision = self
                .get(key)
                .and_then(|held| held.authoring().session(graph))
                .map(Session::revision)
                .ok_or(GraphError::StaleRevision)?;
            let edit = on.map_or(Edit::ClearBreakpoints, Edit::SwitchBreakpoints);
            match self.edit_in(tab)?.apply(revision, edit) {
                Ok(_) => changed += 1,
                // A graph already as asked.
                Err(GraphError::NoChange) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(changed)
    }

    fn with_breakpoints(&self) -> Vec<(u64, GraphId)> {
        let mut found = Vec::new();
        for document in self.documents() {
            let authoring = document.authoring();
            for (graph, _) in authoring.graphs() {
                let session = authoring.session(graph);
                let mut nodes = session.into_iter().flat_map(|held| held.graph().nodes());
                if !authoring.is_borrowed(graph) && nodes.any(|node| node.properties().breakpoint) {
                    found.push((document.key(), graph));
                }
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::Aid;
    use crate::studio::files::Dialog;
    use crate::studio::{Message, Studio};
    use visual::graph::{Edit, GraphError, Kind, Position};

    type Outcome = Result<(), GraphError>;

    fn told(studio: &Studio) -> &str {
        match &studio.files.dialog {
            Some(Dialog::Notice { path, .. }) => path,
            _ => "",
        }
    }

    #[test]
    fn the_help_of_a_node_says_when_it_runs_and_what_its_pins_are() -> Outcome {
        let mut studio = Studio::new()?;
        studio.workspace.create()?;
        let print = studio.workspace.place(Kind::Print, Position::new(0, 0))?;
        studio.select(print);
        drop(studio.update(Message::Aid(Aid::Node)));
        let text = told(&studio);
        assert!(text.contains("It runs when execution reaches it"), "{text}");
        assert!(text.contains("Message  —  "), "{text}");
        Ok(())
    }

    #[test]
    fn clearing_breakpoints_is_one_step_and_means_nothing_to_the_program() -> Outcome {
        let mut studio = Studio::new()?;
        studio.workspace.create()?;
        for at in 0..3 {
            let id = studio.workspace.place(Kind::Print, Position::new(at, 0))?;
            studio.select(id);
            drop(studio.update(Message::SetBreakpoint(true)));
        }
        let marked = |studio: &Studio| {
            let nodes = studio.session().graph().nodes();
            nodes.filter(|node| node.properties().breakpoint).count()
        };
        assert_eq!(marked(&studio), 3);
        drop(studio.update(Message::Aid(Aid::ClearBreakpoints)));
        assert_eq!(marked(&studio), 0);
        drop(studio.update(Message::Undo));
        assert_eq!(marked(&studio), 3);
        let revision = studio.session().revision();
        let redone = studio
            .workspace
            .edit()?
            .apply(revision, Edit::ClearBreakpoints);
        assert!(redone.is_ok());
        Ok(())
    }
}
