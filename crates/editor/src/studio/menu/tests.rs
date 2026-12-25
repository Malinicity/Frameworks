//! The menu entries that open a dialog or write a file, driven through the
//! list of commands the menus offer.

use crate::graph::Pointed;
use crate::storage::tests::Scratch;
use crate::studio::build::tests::compiled;
use crate::studio::build::{Line, Msg};
use crate::studio::files::{Action, Files};
use crate::studio::{Command, Message, Studio};
use builder::Level;
use std::error::Error;
use std::fs;
use visual::graph::{Edit, Endpoint, Kind, Position};

type Outcome = Result<(), Box<dyn Error>>;

struct Desk {
    studio: Studio,
    scratch: Scratch,
}

impl Desk {
    fn new() -> Result<Self, Box<dyn Error>> {
        let scratch = Scratch::named("menu")?;
        let mut studio = Studio::new().map_err(|error| error.message())?;
        studio.files = Files::new(
            Some(scratch.path().to_path_buf()),
            Some(scratch.file("recovery")),
        );
        studio.workspace.create().map_err(|error| error.message())?;
        Ok(Self { studio, scratch })
    }

    fn send(&mut self, message: Message) {
        drop(self.studio.update(message));
        self.studio.deliver();
    }

    /// Whether the menus offer `name` now; it is done if so.
    fn pick(&mut self, name: &str) -> bool {
        let found = self.studio.commands(name).first().map(|held| held.command);
        let message = found.and_then(|command| command.message(&self.studio));
        match message {
            Some(message) => {
                self.send(message);
                true
            }
            None => false,
        }
    }

    /// Name a destination in the scratch folder in the open chooser.
    fn choose(&mut self, name: &str) {
        let folder = crate::storage::display(self.scratch.path());
        self.send(Message::File(Action::Location(folder)));
        self.send(Message::File(Action::Go));
        self.send(Message::File(Action::Name(name.to_owned())));
        self.send(Message::File(Action::Submit));
    }

    fn read(&self, name: &str) -> Result<String, std::io::Error> {
        fs::read_to_string(self.scratch.file(name))
    }
}

#[test]
fn build_settings_shows_the_profile_and_switches_it() -> Outcome {
    let mut desk = Desk::new()?;
    assert!(desk.pick("build settings"));
    assert!(desk.studio.files.dialog.is_some());
    desk.send(Message::Build(Msg::Profile));
    assert_eq!(desk.studio.build.profile_text(), "Profile: Release");
    assert!(desk.studio.files.dialog.is_some());
    desk.send(Message::File(Action::Cancel));
    assert!(desk.studio.files.dialog.is_none());
    Ok(())
}

#[test]
fn a_report_is_written_without_the_home_folder_the_user_or_an_address() -> Outcome {
    let mut desk = Desk::new()?;
    let home = std::env::var("USERPROFILE")?;
    let user = std::env::var("USERNAME")?;
    desk.studio.build.lines.push(Line {
        level: Level::Error,
        text: [
            &home,
            "\\game\\lib.rs failed for ",
            &user,
            " at https://token@example.com/x",
        ]
        .concat(),
        target: None,
    });
    assert!(desk.pick("report issue"));
    desk.choose("issue");
    let text = desk.read("issue.md")?;
    assert!(text.contains(env!("CARGO_PKG_VERSION")), "{text}");
    assert!(text.contains("game\\lib.rs failed"), "{text}");
    let folded = text.to_lowercase();
    assert!(!folded.contains(&home.to_lowercase()), "{text}");
    assert!(!folded.contains(&user.to_lowercase()), "{text}");
    assert!(!text.contains("://"), "{text}");
    Ok(())
}

#[test]
fn a_file_that_is_there_is_replaced_only_after_asking() -> Outcome {
    let mut desk = Desk::new()?;
    fs::write(desk.scratch.file("issue.md"), "mine")?;
    assert!(desk.pick("report issue"));
    desk.choose("issue");
    assert_eq!(desk.read("issue.md")?, "mine");
    assert!(desk.studio.files.dialog.is_some());
    desk.send(Message::File(Action::Confirm));
    assert!(desk.read("issue.md")?.contains("Frameworks"));
    assert!(desk.studio.files.dialog.is_none());
    Ok(())
}

#[test]
fn the_last_generated_crate_is_copied_and_said_to_be_stale_after_an_edit() -> Outcome {
    let mut desk = Desk::new()?;
    assert!(!desk.pick("rust source"), "nothing has been generated");
    compiled(&mut desk.studio)?;
    assert!(desk.pick("rust source"));
    desk.choose("out");
    let generated = desk.studio.build.generated.clone().ok_or("no source")?;
    for file in generated.files.iter().chain(&generated.cores) {
        assert_eq!(desk.read(&["out/", &file.path].concat())?, file.text);
    }
    assert!(
        !desk.studio.status.contains("older"),
        "{}",
        desk.studio.status
    );

    fs::write(desk.scratch.file("out/Cargo.toml"), "edited by hand")?;
    desk.studio
        .workspace
        .place(Kind::Print, Position::new(0, 0))
        .map_err(|error| error.message())?;
    assert!(desk.pick("rust source"));
    desk.choose("out");
    assert_eq!(desk.read("out/Cargo.toml")?, "edited by hand");
    desk.send(Message::File(Action::Confirm));
    assert_ne!(desk.read("out/Cargo.toml")?, "edited by hand");
    assert!(
        desk.studio.status.contains("older"),
        "{}",
        desk.studio.status
    );
    Ok(())
}

#[test]
fn a_copy_of_the_document_leaves_the_tab_on_its_own_file() -> Outcome {
    let mut desk = Desk::new()?;
    assert!(desk.pick("save as"));
    desk.choose("own");
    let before = desk.studio.workspace.document().ok_or("no document")?;
    let own = before.path().map(std::path::Path::to_path_buf);
    assert!(own.is_some());
    desk.studio
        .workspace
        .place(Kind::Print, Position::new(0, 0))
        .map_err(|error| error.message())?;

    assert!(desk.pick("graph document"));
    desk.choose("copy");
    let after = desk.studio.workspace.document().ok_or("no document")?;
    assert_eq!(after.path().map(std::path::Path::to_path_buf), own);
    assert!(after.is_dirty());
    let copy = desk.read("copy.fwdoc")?;
    assert_ne!(copy, desk.read("own.fwdoc")?);
    assert!(visual::document::decode(&copy).is_ok());

    // Its own file is written by Save, and by nothing else.
    let saved = desk.read("own.fwdoc")?;
    assert!(desk.pick("graph document"));
    desk.choose("own");
    assert_eq!(desk.read("own.fwdoc")?, saved);
    Ok(())
}

#[test]
fn insert_reroute_splits_the_wire_the_pointer_rested_on() -> Outcome {
    let mut desk = Desk::new()?;
    let place = |desk: &mut Desk, kind, at| {
        let placed = desk.studio.workspace.place(kind, Position::new(at, 0));
        placed.map_err(|error| error.message())?.ok_or("no node")
    };
    let first = place(&mut desk, Kind::Print, 0)?;
    let second = place(&mut desk, Kind::Print, 400)?;
    let graph = desk.studio.session().graph();
    let out = graph.node(first).and_then(|node| node.outputs().first());
    let input = graph.node(second).and_then(|node| node.inputs().first());
    let (out, input) = out.zip(input).ok_or("no pins")?;
    let edit = Edit::Connect(
        Endpoint {
            node: first,
            pin: out.pin,
        },
        Endpoint {
            node: second,
            pin: input.pin,
        },
    );
    let revision = desk.studio.session().revision();
    desk.send(Message::Commit(
        desk.studio.workspace.active,
        revision,
        edit,
    ));
    assert!(!desk.pick("insert reroute"), "no wire was pointed at");

    let link = desk
        .studio
        .session()
        .graph()
        .edges()
        .next()
        .ok_or("no wire")?;
    let mut pointed = Pointed {
        tab: desk.studio.workspace.active,
        revision: desk.studio.session().revision(),
        link,
        position: Position::new(200, 0),
        under: false,
    };
    desk.studio.pointed.set(Some(pointed));
    let key = Command::Reroute { hovered: true };
    assert!(
        key.message(&desk.studio).is_none(),
        "R needs the pointer on it"
    );
    pointed.under = true;
    desk.studio.pointed.set(Some(pointed));
    assert!(key.message(&desk.studio).is_some());

    let before = desk.studio.session().graph().nodes().count();
    assert!(desk.pick("insert reroute"));
    assert_eq!(desk.studio.session().graph().nodes().count(), before + 1);
    assert_eq!(desk.studio.session().graph().edges().count(), 2);
    assert!(!desk.pick("insert reroute"), "that wire is gone");
    Ok(())
}
