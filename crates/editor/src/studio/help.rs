//! What the Help menu tells: about the selected node, and about the tools and
//! variables that a build uses.

use super::authoring::Msg;
use super::files::{COMMANDS_ID, Dialog, NO_FIELD_ID};
use super::{Message, Studio};
use iced::Task;
use std::path::{Path, PathBuf};
use visual::document::GraphId;
use visual::graph::{Edit, GraphError, Node, PinSpec, Session, ValueType};
use visual::semantic::Symbols;

/// Something the Help and the Debug menus do.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Aid {
    About,
    /// The manual, in the browser.
    Manual,
    /// What the selected node does.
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

fn page_of(folder: &Path) -> PathBuf {
    folder.join("docs").join("manual").join("index.html")
}

/// The manual that came with `program`: beside it in a package, or up to three
/// folders higher in a source build.
fn manual_of(program: &Path) -> Option<PathBuf> {
    let folders = program.ancestors().skip(1).take(4);
    folders.map(page_of).find(|page| page.is_file())
}

/// What the About window says of this build.
pub(in crate::studio) fn facts() -> [(&'static str, String); 5] {
    let system = match std::env::consts::OS {
        "linux" => "Linux",
        other => other,
    };
    let built = ["Rust ", env!("CARGO_PKG_RUST_VERSION"), " · Iced 0.14.0"];
    [
        ("Version", String::from(env!("CARGO_PKG_VERSION"))),
        (
            "Platform",
            [system, " (", std::env::consts::ARCH, ")"].concat(),
        ),
        ("Engine", String::from("Godot 4.8")),
        ("Built with", built.concat()),
        ("License", String::from(env!("CARGO_PKG_LICENSE"))),
    ]
}

impl Studio {
    fn open_manual(&mut self, program: &Path) -> Task<Message> {
        match manual_of(program) {
            Some(manual) => match super::authoring::open_outside(&manual) {
                Ok(asked) => {
                    self.status = "The manual opened in your browser";
                    return asked.map(|opened| Message::Authoring(Msg::Visited(opened)));
                }
                Err(_) => self.status = "The manual could not be opened",
            },
            None => {
                let looked = program.parent().map_or_else(String::new, |folder| {
                    crate::storage::display(&page_of(folder))
                });
                self.tell(
                    "Documentation",
                    "The manual was not found beside the program",
                    looked,
                );
            }
        }
        Task::none()
    }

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
            Aid::Manual => match std::env::current_exe() {
                Ok(program) => return self.open_manual(&program),
                Err(_) => self.status = "The manual could not be opened",
            },
            Aid::About => self.files.ask(Dialog::About),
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
    use super::{Aid, facts, manual_of};
    use crate::storage::tests::Scratch;
    use crate::studio::files::Dialog;
    use crate::studio::{Command, Message, Studio, bindings};
    use std::error::Error;
    use visual::graph::{Edit, GraphError, Kind, Position};

    type Outcome = Result<(), GraphError>;
    type Done = Result<(), Box<dyn Error>>;

    #[test]
    fn the_manual_is_found_beside_the_program_and_above_a_source_build() -> Done {
        let root = Scratch::named("manual")?;
        let folder = root.path().join("docs").join("manual");
        let beside = root.path().join("editor");
        assert_eq!(manual_of(&beside), None);
        std::fs::create_dir_all(&folder)?;
        std::fs::write(folder.join("index.html"), "")?;
        let built = ["target", "x86_64-unknown-linux-gnu", "release", "editor"]
            .iter()
            .fold(root.path().to_path_buf(), |path, part| path.join(part));
        for program in [beside, built] {
            assert_eq!(manual_of(&program), Some(folder.join("index.html")));
        }
        Ok(())
    }

    #[test]
    fn f1_is_the_manual_and_a_missing_one_says_where_it_was_expected() -> Done {
        assert_eq!(bindings::shown(Command::Aid(Aid::Manual)), "F1");
        let root = Scratch::named("manual")?;
        let mut studio = Studio::new().map_err(|error| error.message())?;
        drop(studio.open_manual(&root.path().join("editor")));
        let expected = root.path().join("docs").join("manual").join("index.html");
        let text = told(&studio);
        assert!(text.contains(&crate::storage::display(&expected)), "{text}");
        Ok(())
    }

    #[test]
    fn about_opens_a_window_that_names_this_build() -> Done {
        let mut studio = Studio::new().map_err(|error| error.message())?;
        drop(studio.update(Message::Aid(Aid::About)));
        assert!(matches!(studio.files.dialog, Some(Dialog::About)));
        let said: Vec<String> = facts()
            .into_iter()
            .map(|(name, value)| [name, ": ", &value].concat())
            .collect();
        let said = said.join("\n");
        for part in [
            env!("CARGO_PKG_VERSION"),
            std::env::consts::ARCH,
            "Godot 4.8",
            "MPL-2.0",
        ] {
            assert!(said.contains(part), "{part} is missing from\n{said}");
        }
        Ok(())
    }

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
