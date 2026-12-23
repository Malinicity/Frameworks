//! The one decision about a project root, Safe Mode, and what each refuses,
//! through real openings from the hub.

use super::{NOT_SAVED, REMEMBERED, SAFE_MODE, TRUSTED};
use crate::storage::tests::Scratch;
use crate::storage::{StoreError, preferences};
use crate::studio::app::Sources;
use crate::studio::files::{Action, Dialog, FileCommand};
use crate::studio::settings::Change;
use crate::studio::welcome::{Msg, Request, Screen, Shown, Step};
use crate::studio::{Message, Studio, build, reference, run};
use crate::theme::Contrast;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use visual::document::{DocumentData, DocumentId, GraphId, NamedGraph, encode};
use visual::graph::{GraphData, Kind};

type Outcome = Result<(), Box<dyn Error>>;

const MANIFEST: &str = "frameworks-project 1\nentry graphs/main.fwdoc\n";
const BARE: &str = "frameworks-project 1\n";
const SETTINGS: &str = "config_version=5\n\n[application]\n\nconfig/name=\"Game\"\n";
const DECIDING: Screen = Screen::Welcome(Step::Trust);

/// An editor at the hub, over a folder of its own.
struct Desk {
    studio: Studio,
    base: PathBuf,
    /// Removes `base` with the desk that made it, not with a restart over it.
    folder: Option<Scratch>,
}

impl Desk {
    /// A new folder of its own, with `name` in its name.
    fn new(name: &str) -> Result<Self, Box<dyn Error>> {
        let folder = Scratch::named(&["trust-", name].concat())?;
        let mut desk = Self::start(folder.path().to_path_buf())?;
        desk.folder = Some(folder);
        Ok(desk)
    }

    /// A window start over what an earlier one left in `base`.
    fn start(base: PathBuf) -> Result<Self, Box<dyn Error>> {
        let mut studio = Studio::new().map_err(|error| error.message())?;
        studio.build.store = Some(base.join("state/builds"));
        drop(studio.start_from(Sources {
            preferences: Some(base.join("preferences.txt")),
            folder: Some(base.clone()),
            drafts: Some(base.join("recovery")),
            projects: Some(base.join("projects.txt")),
            named: None,
            asked: None,
        }));
        studio.deliver();
        Ok(Self {
            studio,
            base,
            folder: None,
        })
    }

    /// A native project `name` whose entry is its one document.
    fn game(&self, name: &str) -> Result<PathBuf, Box<dyn Error>> {
        let root = self.base.join(name);
        fs::create_dir_all(root.join("graphs"))?;
        let graph = NamedGraph {
            id: GraphId::new(0),
            name: "Main".into(),
            data: GraphData::default(),
        };
        let data = DocumentData::new(DocumentId::new(7), Vec::from([graph]));
        let document = encode(&data).map_err(|_| "the document was refused")?;
        fs::write(root.join("graphs/main.fwdoc"), document)?;
        fs::write(root.join("Game.fwks"), MANIFEST)?;
        fs::write(root.join("project.godot"), SETTINGS)?;
        Ok(root)
    }

    fn send(&mut self, message: Message) {
        drop(self.studio.update(message));
        self.studio.deliver();
    }

    fn hub(&mut self, message: Msg) {
        self.send(Message::File(Action::Hub(message)));
    }

    fn ask(&mut self, root: &Path) {
        self.hub(Msg::Ask(Request::OpenFolder(root.to_path_buf())));
    }

    fn screen(&self) -> Screen {
        self.studio.hub.screen()
    }

    fn entered(&self) -> bool {
        self.screen() == Screen::Workspace && self.studio.project_path().is_some()
    }

    fn preferences(&self) -> PathBuf {
        self.base.join("preferences.txt")
    }

    fn stored(&self) -> Vec<PathBuf> {
        preferences::read(&self.preferences()).trusted
    }

    fn safe(&self) -> bool {
        self.studio.safe_root().is_some() && self.studio.stranger().is_some()
    }
}

#[test]
fn an_unknown_project_is_asked_about_and_cancelling_writes_nothing() -> Outcome {
    let mut desk = Desk::new("cancel")?;
    let root = desk.game("Quest")?;
    let before = fs::read(desk.preferences()).ok();
    for leave in [Message::File(Action::Hub(Msg::Cancel)), Message::Escape] {
        desk.ask(&root);
        assert_eq!(desk.screen(), DECIDING);
        let Shown::Trust(candidate) = desk.studio.hub.shown() else {
            return Err("no decision is shown".into());
        };
        assert_eq!(candidate.root(), fs::canonicalize(&root)?);
        assert_eq!(desk.studio.project_path(), None);
        desk.send(leave);
        assert_eq!(desk.screen(), Screen::Welcome(Step::Home));
        assert_eq!(desk.studio.project_path(), None);
    }
    assert_eq!(fs::read(desk.preferences()).ok(), before);
    assert!(!desk.base.join("projects.txt").exists());
    Ok(())
}

#[test]
fn safe_mode_is_the_default_and_refuses_every_native_action() -> Outcome {
    let mut desk = Desk::new("safe")?;
    let root = desk.game("Quest")?;
    desk.ask(&root);
    // Enter takes the safe choice.
    desk.send(Message::File(Action::Default));
    assert!(desk.entered() && desk.safe());
    assert_eq!(desk.studio.status, SAFE_MODE);
    assert!(desk.stored().is_empty());

    let native = [
        Message::Build(build::Msg::Build),
        Message::Run(run::Msg::Start),
        Message::Run(run::Msg::Preview(String::from("Nothing"))),
        Message::Reference(reference::Msg::Sync),
    ];
    for message in native {
        desk.studio.status = "";
        desk.send(message);
        assert_eq!(desk.studio.status, SAFE_MODE);
        assert!(!desk.studio.build.building() && !desk.studio.run.active());
        assert!(!desk.studio.run.waiting() && !desk.studio.reference.busy());
    }
    desk.send(Message::Build(build::Msg::Export(build::Event::Ask(
        builder::Profile::Release,
    ))));
    assert!(matches!(
        desk.studio.files.dialog,
        Some(Dialog::Notice { message, .. }) if message == SAFE_MODE
    ));
    desk.studio.files.dialog = None;
    // Another document over the same project is no way around it.
    desk.studio
        .workspace
        .create()
        .map_err(|error| error.message())?;
    desk.send(Message::Run(run::Msg::Start));
    assert_eq!(desk.studio.status, SAFE_MODE);
    assert!(!desk.studio.build.building());
    // What only compiles asks nothing.
    desk.send(Message::Build(build::Msg::Compile));
    assert_ne!(desk.studio.status, SAFE_MODE);
    Ok(())
}

#[test]
fn trust_is_given_once_for_each_place_and_read_back_before_it_counts() -> Outcome {
    let mut desk = Desk::new("granted")?;
    let root = desk.game("Quest")?;
    desk.ask(&root);
    desk.hub(Msg::TrustAndOpen);
    assert!(desk.entered() && desk.studio.admitted().is_some());
    assert_eq!(desk.stored(), [fs::canonicalize(&root)?]);
    drop(desk.studio.close_project());
    desk.studio.deliver();
    desk.ask(&root);
    assert!(desk.entered(), "it was allowed: {}", desk.studio.status);
    assert!(desk.studio.admitted().is_some());
    drop(desk.studio.close_project());
    desk.studio.deliver();

    // The same content elsewhere, and the same project moved, are asked about.
    let copy = desk.game("Copy")?;
    desk.ask(&copy);
    assert_eq!(desk.screen(), DECIDING);
    let moved = desk.base.join("Moved");
    fs::rename(&root, &moved)?;
    desk.ask(&moved);
    assert_eq!(desk.screen(), DECIDING);
    Ok(())
}

#[test]
fn trust_project_elevates_the_session_without_doing_anything_else() -> Outcome {
    let mut desk = Desk::new("elevate")?;
    let root = desk.game("Quest")?;
    desk.ask(&root);
    desk.hub(Msg::OpenSafe);
    let open = desk.studio.workspace.documents().len();
    // The grant is written at once and counts only after it was read back.
    drop(
        desk.studio
            .update(Message::File(Action::Hub(Msg::TrustProject))),
    );
    assert_eq!(desk.stored().len(), 1);
    assert!(desk.safe());
    desk.studio.deliver();
    assert!(!desk.safe() && desk.studio.admitted().is_some());
    assert_eq!(desk.studio.status, TRUSTED);
    assert!(!desk.studio.build.building() && !desk.studio.run.active());
    assert_eq!(desk.studio.workspace.documents().len(), open);

    // A grant gone before it is read back shows no access.
    desk.studio.withhold(true);
    drop(
        desk.studio
            .update(Message::File(Action::Hub(Msg::TrustProject))),
    );
    fs::remove_file(desk.preferences())?;
    desk.studio.deliver();
    assert!(desk.safe());
    assert_eq!(desk.studio.status, NOT_SAVED);
    Ok(())
}

#[test]
fn a_grant_that_cannot_be_saved_opens_in_safe_mode_and_evicts_nothing() -> Outcome {
    let mut desk = Desk::new("unsaved")?;
    let root = desk.game("Quest")?;
    let others = (0..REMEMBERED).map(|at| desk.base.join(at.to_string()));
    desk.studio.prefs.trusted = others.collect();
    desk.studio.store_preferences();
    let full = desk.studio.prefs.trusted.clone();
    desk.ask(&root);
    desk.hub(Msg::OpenSafe);
    // Another editor wrote the file since it was read.
    let written = fs::read(desk.preferences())?;
    let expected = desk.studio.preferences_expected;
    let mut theirs = written.clone();
    theirs.push(b'\n');
    fs::write(desk.preferences(), theirs)?;
    desk.hub(Msg::TrustProject);
    assert!(desk.entered() && desk.safe());
    assert_eq!(desk.studio.status, NOT_SAVED);
    assert_eq!(desk.studio.prefs.trusted, full);
    assert_eq!(desk.stored(), full);

    // Once it can be written, the oldest goes and only once.
    fs::write(desk.preferences(), written)?;
    desk.studio.preferences_expected = expected;
    for _ in 0..2 {
        desk.studio
            .remember_trust(&root)
            .map_err(StoreError::message)?;
        assert_eq!(desk.studio.prefs.trusted.len(), REMEMBERED);
        assert_eq!(desk.studio.prefs.trusted.first(), full.get(1));
    }
    // A root that is not the one in use is not allowed by it.
    let stranger = desk.game("Other")?;
    assert_eq!(
        desk.studio.remember_trust(&stranger),
        Err(StoreError::Moved)
    );
    Ok(())
}

#[test]
fn a_reopen_without_a_grant_is_safe_and_with_one_is_not() -> Outcome {
    let mut desk = Desk::new("reopen")?;
    let root = desk.game("Quest")?;
    desk.ask(&root);
    desk.studio.prefs.reopen_last_project = true;
    desk.hub(Msg::OpenSafe);

    let mut again = Desk::start(desk.base.clone())?;
    assert!(again.entered() && again.safe(), "{}", again.studio.status);
    again.hub(Msg::TrustProject);
    let last = Desk::start(again.base.clone())?;
    assert!(last.entered() && !last.safe(), "{}", last.studio.status);
    assert!(last.studio.admitted().is_some());
    Ok(())
}

#[test]
fn a_decision_does_not_hold_for_a_project_that_changed() -> Outcome {
    let mut desk = Desk::new("changed")?;
    let root = desk.game("Quest")?;
    desk.ask(&root);
    // Another manifest is there by the time the decision is made.
    fs::write(root.join("Game.fwks"), BARE)?;
    fs::remove_dir_all(root.join("graphs"))?;
    desk.hub(Msg::TrustAndOpen);
    assert_eq!(desk.screen(), DECIDING);
    assert_eq!(desk.studio.project_path(), None);
    assert!(desk.stored().is_empty());
    Ok(())
}

#[test]
fn a_chosen_safe_session_is_not_lifted_from_outside() -> Outcome {
    let mut desk = Desk::new("outside")?;
    let root = desk.game("Quest")?;
    desk.ask(&root);
    desk.hub(Msg::OpenSafe);
    let mut other = Desk::start(desk.base.clone())?;
    other.ask(&root);
    other.hub(Msg::TrustAndOpen);
    assert_eq!(other.stored().len(), 1);
    desk.send(Message::File(Action::Preference(Change::Reload)));
    assert_eq!(desk.studio.prefs.trusted.len(), 1);
    assert!(desk.safe(), "{}", desk.studio.status);
    // A new explicit opening takes the stored grant.
    desk.ask(&root);
    assert!(desk.entered() && !desk.safe());
    Ok(())
}

type Contents = Vec<(PathBuf, Vec<u8>)>;

/// Every file under `folder` with what it holds.
fn contents(folder: &Path) -> Result<Contents, Box<dyn Error>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() {
            found.extend(contents(&path)?);
        } else {
            let bytes = fs::read(&path)?;
            found.push((path, bytes));
        }
    }
    found.sort();
    Ok(found)
}

#[test]
fn an_edit_and_a_save_made_in_safe_mode_survive_trust_project() -> Outcome {
    let mut desk = Desk::new("edited")?;
    let root = desk.game("Quest")?;
    desk.ask(&root);
    desk.hub(Msg::OpenSafe);
    let entry = root.join("graphs/main.fwdoc");
    let before = fs::read(&entry)?;
    desk.send(Message::Add(Kind::Health));
    desk.send(Message::File(Action::Command(FileCommand::Save)));
    let saved = fs::read(&entry)?;
    assert_ne!(saved, before);
    desk.send(Message::Add(Kind::Health));

    desk.hub(Msg::TrustProject);
    assert!(!desk.safe(), "{}", desk.studio.status);
    assert_eq!(desk.studio.session().graph().nodes().count(), 2);
    let document = desk.studio.workspace.document();
    assert!(document.is_some_and(|document| document.is_dirty()));
    assert_eq!(fs::read(&entry)?, saved);
    assert!(!desk.studio.build.building() && !desk.studio.run.active());
    Ok(())
}

#[test]
fn a_project_with_a_library_and_legacy_files_is_opened_without_running() -> Outcome {
    let mut desk = Desk::new("passive")?;
    let root = desk.game("Quest")?;
    fs::create_dir_all(root.join("bin"))?;
    fs::create_dir_all(root.join("addons/frameworks"))?;
    fs::write(root.join("bin/game.dll"), "not a library")?;
    fs::write(root.join("game.gdextension"), "[libraries]\n")?;
    fs::write(root.join("addons/frameworks/plugin.cfg"), "[plugin]\n")?;
    let before = contents(&root)?;

    desk.ask(&root);
    desk.hub(Msg::OpenSafe);
    assert!(desk.entered() && desk.safe(), "{}", desk.studio.status);
    desk.send(Message::Run(run::Msg::Start));
    assert_eq!(desk.studio.status, SAFE_MODE);
    assert!(!desk.studio.build.building() && !desk.studio.run.active());
    assert!(!desk.studio.reference.busy() && desk.studio.admitted().is_none());
    assert!(!desk.base.join("state/builds").exists());
    assert_eq!(contents(&root)?, before);
    Ok(())
}

#[test]
fn a_first_start_and_old_preferences_open_home_and_looking_writes_nothing() -> Outcome {
    let desk = Desk::new("startup")?;
    assert_eq!(desk.screen(), Screen::Welcome(Step::Home));
    assert_eq!(desk.studio.project_path(), None);
    assert!(!desk.preferences().exists());

    // What an earlier version wrote: nothing of reopening or of trust.
    let root = desk.game("Quest")?;
    let shown = root.display().to_string();
    let old = [
        "frameworks-preferences 1\ncontrast high\nproject ",
        &shown,
        "\n",
    ]
    .concat();
    fs::write(desk.preferences(), &old)?;
    let before = contents(&root)?;
    let mut again = Desk::start(desk.base.clone())?;
    assert_eq!(again.screen(), Screen::Welcome(Step::Home));
    assert_eq!(again.studio.project_path(), None);
    assert_eq!(again.studio.prefs.contrast, Contrast::High);

    again.ask(&root);
    assert_eq!(again.screen(), DECIDING);
    assert_eq!(contents(&root)?, before);
    assert_eq!(fs::read_to_string(again.preferences())?, old);
    assert!(!again.base.join("state/builds").exists());
    Ok(())
}
