//! The form of a new project against real folders: nothing is written before
//! Create, one publication runs, and what it made is opened and trusted.

use super::*;
use crate::storage::tests::Scratch;
use crate::studio::app::Sources;
use crate::studio::files::{Dialog, FileCommand};
use crate::studio::welcome::Request;
use crate::studio::welcome::document::tests::{ENGINE, keep};
use std::error::Error;
use std::fs;
use visual::graph::Kind;

type Test = Result<(), Box<dyn Error>>;

struct Desk {
    studio: Studio,
    scratch: Scratch,
    games: PathBuf,
}

impl Desk {
    /// A start at Home, with a stored catalog and an empty folder of games.
    fn new() -> Result<Self, Box<dyn Error>> {
        let scratch = Scratch::new()?;
        let store = scratch.file("state").join("builds");
        keep(&store, "0a", ENGINE, 0)?;
        let games = scratch.file("Games");
        fs::create_dir(&games)?;
        let mut studio = Studio::new().map_err(|error| error.message())?;
        studio.build.store = Some(store);
        drop(studio.start_from(Sources {
            preferences: Some(scratch.file("state").join("preferences.txt")),
            folder: Some(scratch.path().to_path_buf()),
            drafts: Some(scratch.file("state").join("recovery")),
            projects: Some(scratch.file("state").join("projects.txt")),
            named: None,
            asked: None,
        }));
        studio.deliver();
        Ok(Self {
            studio,
            scratch,
            games,
        })
    }

    fn send(&mut self, message: HubMsg) {
        drop(self.studio.update(Message::File(Action::Hub(message))));
    }

    fn form(&mut self, message: Msg) {
        self.send(HubMsg::Form(message));
    }

    /// The form with a name and a location, its catalog read.
    fn filled(&mut self, name: &str) {
        self.send(HubMsg::New);
        self.studio.deliver();
        self.studio.hub.choose_parent(self.games.clone());
        self.form(Msg::Name(String::from(name)));
    }

    fn screen(&self) -> Screen {
        self.studio.hub.screen()
    }

    fn written(&self) -> std::io::Result<usize> {
        Ok(fs::read_dir(&self.games)?.count())
    }
}

#[test]
fn nothing_is_written_before_create_and_one_publication_opens_trusted() -> Test {
    for (template, base) in [
        (ProjectTemplate::Blank2D, "Node2D"),
        (ProjectTemplate::Blank3D, "Node3D"),
    ] {
        let mut desk = Desk::new()?;
        desk.filled("Quest");
        desk.form(Msg::Template(template));
        assert!(desk.studio.hub.form().ready());
        assert!(desk.studio.hub.form().checked().is_ok());
        desk.studio.deliver();
        assert_eq!(desk.written()?, 0);

        desk.form(Msg::Create);
        assert_eq!(desk.screen(), Screen::Welcome(Step::Publishing));
        // Neither asked twice nor called back nor left behind.
        desk.form(Msg::Create);
        desk.send(HubMsg::Cancel);
        assert_eq!(desk.studio.status, PUBLISHING);
        desk.send(HubMsg::Home);
        drop(desk.studio.update(Message::Escape));
        drop(
            desk.studio
                .update(Message::File(Action::Command(FileCommand::OpenProject))),
        );
        assert!(!matches!(desk.studio.files.dialog, Some(Dialog::Browse(_))));
        desk.studio.status = "";
        drop(
            desk.studio
                .update(Message::File(Action::Command(FileCommand::Exit))),
        );
        assert_eq!(desk.studio.status, PUBLISHING);
        assert_eq!(desk.screen(), Screen::Welcome(Step::Publishing));
        desk.studio.deliver();

        let root = desk.games.join("Quest");
        assert_eq!(desk.screen(), Screen::Workspace);
        assert_eq!(desk.written()?, 1);
        let scene = fs::read_to_string(root.join("scenes").join("main.tscn"))?;
        assert!(scene.contains("type=\"MainController\""));
        for folder in ["images", "audio"] {
            assert!(root.join("assets").join(folder).is_dir(), "{folder}");
        }
        assert_eq!(
            fs::read_to_string(root.join("Quest.fwks"))?,
            "frameworks-project 1\nentry graphs/main.fwdoc\n"
        );
        let studio = &desk.studio;
        let open = studio.project_path().ok_or("no project")?;
        assert_eq!(fs::canonicalize(open)?, fs::canonicalize(&root)?);
        assert_eq!(studio.stranger(), None, "it was trusted and read back");
        let document = studio.workspace.document().ok_or("no document")?;
        let symbols = document.authoring().symbols();
        let held = symbols.natives.iter().any(|held| &*held.name == base);
        assert!(held);
        assert_eq!(symbols.settings.library.as_deref(), Some("Main"));
        let entry = studio.session().graph().nodes().next().ok_or("no node")?;
        assert!(matches!(entry.kind(), Kind::Entry(_)), "the body is shown");
    }
    Ok(())
}

#[test]
fn a_place_filled_after_the_check_is_refused_and_left_alone() -> Test {
    let mut desk = Desk::new()?;
    desk.filled("Quest");
    desk.form(Msg::Create);
    let root = desk.games.join("Quest");
    fs::create_dir(&root)?;
    fs::write(root.join("mine.txt"), "mine")?;
    desk.studio.deliver();
    assert_eq!(desk.screen(), Screen::Welcome(Step::New));
    assert_eq!(
        desk.studio.hub.form().refused(),
        Some(Problem::Occupied.message())
    );
    assert_eq!(fs::read_dir(&root)?.count(), 1);
    assert_eq!(desk.studio.project_path(), None);
    Ok(())
}

#[test]
fn a_lost_worker_is_told_as_unknown() -> Test {
    let mut desk = Desk::new()?;
    desk.filled("Quest");
    desk.form(Msg::Create);
    desk.form(Msg::Done(desk.studio.hub.form.issued, None));
    assert!(matches!(
        desk.studio.hub.form().attempt(),
        Some(Attempt::Lost(_))
    ));
    assert_eq!(desk.studio.status, UNREPORTED);
    assert_eq!(desk.studio.project_path(), None);
    // Nothing new is confirmed over it.
    desk.form(Msg::Create);
    assert_eq!(desk.screen(), Screen::Welcome(Step::New));
    desk.form(Msg::Revise);
    assert!(desk.studio.hub.form().attempt().is_none());
    Ok(())
}

#[test]
fn a_folder_that_holds_more_than_was_written_is_asked_about() -> Test {
    let mut desk = Desk::new()?;
    desk.filled("Quest");
    let form = &desk.studio.hub.form;
    let order = Order {
        name: form.name.clone(),
        template: form.template,
        parent: Some(desk.games.clone()),
        private: form.private.clone(),
        catalog: form.catalog.clone().ok_or("no catalog")?,
    };
    desk.form(Msg::Create);
    let records = desk.studio.records();
    let made = carried(Arc::new(prepared(&order)?), &records, None);
    let Outcome::Written(job, decision, true) = made else {
        return Err("it was not written whole".into());
    };
    let foreign = Arc::new(Outcome::Written(job, decision, false));
    let id = desk.studio.hub.form.issued;
    desk.form(Msg::Done(id, Some(foreign)));
    assert_eq!(desk.screen(), Screen::Welcome(Step::Trust));
    desk.studio.deliver();
    assert!(desk.studio.prefs.trusted.is_empty());
    assert!(!desk.scratch.file("state").join("preferences.txt").exists());
    Ok(())
}

#[test]
fn without_a_stored_catalog_create_waits_for_one() -> Test {
    let mut desk = Desk::new()?;
    fs::remove_dir_all(desk.scratch.file("state").join("builds").join("catalog"))?;
    desk.filled("Quest");
    assert!(desk.studio.hub.form().looked());
    assert!(!desk.studio.hub.form().ready());
    desk.form(Msg::Create);
    assert_eq!(desk.screen(), Screen::Welcome(Step::New));
    assert_eq!(desk.written()?, 0);
    // What an engine prepares is read by the form that waited for it.
    keep(&desk.scratch.file("state").join("builds"), "0b", ENGINE, 0)?;
    drop(desk.studio.catalog_prepared());
    desk.studio.deliver();
    assert!(desk.studio.hub.form().ready());
    Ok(())
}

#[test]
fn a_new_project_opened_again_holds_its_one_class_and_the_same_bytes() -> Test {
    let mut desk = Desk::new()?;
    desk.filled("Quest");
    desk.form(Msg::Create);
    desk.studio.deliver();
    let root = desk.games.join("Quest");
    let entry = root.join("graphs").join("main.fwdoc");
    let written = fs::read(&entry)?;
    let close = Action::Command(FileCommand::CloseProject);
    drop(desk.studio.update(Message::File(close)));
    desk.studio.deliver();
    desk.send(HubMsg::Ask(Request::OpenFolder(root)));
    desk.studio.deliver();

    assert_eq!(desk.screen(), Screen::Workspace);
    assert_eq!(desk.studio.workspace.documents().len(), 1);
    let document = desk.studio.workspace.document().ok_or("no document")?;
    assert_eq!(document.authoring().symbols().classes.len(), 1);
    assert!(!document.is_dirty());
    assert_eq!(fs::read(&entry)?, written);
    Ok(())
}
