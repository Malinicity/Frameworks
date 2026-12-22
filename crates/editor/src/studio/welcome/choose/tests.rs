//! Upgrade, Repair and the offers about a folder, against real folders: what is
//! written, what never is, and what a refusal leaves.

use super::*;
use crate::storage::tests::Scratch;
use crate::studio::app::Sources;
use crate::studio::trust::NOT_SAVED;
use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use visual::document::{DocumentData, DocumentId, GraphId, NamedGraph, encode};
use visual::graph::GraphData;

type Test = Result<(), Box<dyn Error>>;
/// Every file of a folder with what it holds.
type Held = BTreeMap<PathBuf, Vec<u8>>;

const SETTINGS: &str = "config_version=5\n\n[application]\n\nconfig/name=\"Game\"\n";
const GONE: &str = "frameworks-project 1\nentry graphs/gone.fwdoc\n";

fn document() -> Result<String, Box<dyn Error>> {
    numbered(7)
}

fn numbered(id: u128) -> Result<String, Box<dyn Error>> {
    let graph = NamedGraph {
        id: GraphId::new(0),
        name: "Main".into(),
        data: GraphData::default(),
    };
    let data = DocumentData::new(DocumentId::new(id), Vec::from([graph]));
    encode(&data).map_err(|_| "the sample document was refused".into())
}

fn held(root: &Path) -> std::io::Result<Held> {
    let mut found = Held::new();
    let mut folders = Vec::from([root.to_path_buf()]);
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder)? {
            let path = entry?.path();
            if path.is_dir() {
                folders.push(path);
            } else {
                found.insert(path.clone(), fs::read(&path)?);
            }
        }
    }
    Ok(found)
}

struct Desk {
    studio: Studio,
    scratch: Scratch,
}

impl Desk {
    fn new() -> Result<Self, Box<dyn Error>> {
        let scratch = Scratch::new()?;
        let mut studio = Studio::new().map_err(|error| error.message())?;
        drop(studio.start_from(Sources {
            preferences: Some(scratch.file("state").join("preferences.txt")),
            folder: Some(scratch.path().to_path_buf()),
            drafts: Some(scratch.file("state").join("recovery")),
            projects: Some(scratch.file("state").join("projects.txt")),
            named: None,
            asked: None,
        }));
        studio.deliver();
        Ok(Self { studio, scratch })
    }

    fn folder(&self, name: &str, files: &[(&str, &str)]) -> Result<PathBuf, Box<dyn Error>> {
        let root = self.scratch.file(name);
        fs::create_dir_all(&root)?;
        for (file, text) in files {
            let path = root.join(file);
            fs::create_dir_all(path.parent().ok_or("no folder")?)?;
            fs::write(path, text)?;
        }
        Ok(root)
    }

    fn send(&mut self, message: HubMsg) {
        drop(self.studio.update(Message::File(Action::Hub(message))));
    }

    fn settled(&mut self, message: HubMsg) {
        self.send(message);
        self.studio.deliver();
    }

    fn ask(&mut self, root: &Path) {
        self.settled(HubMsg::Ask(Request::OpenFolder(root.to_path_buf())));
    }

    fn choose(&mut self, path: PathBuf) {
        self.settled(HubMsg::Choice(Msg::Choose(path)));
    }

    fn screen(&self) -> Screen {
        self.studio.hub.screen()
    }

    fn decision(&self) -> Option<&Decision> {
        match self.studio.hub.shown() {
            Shown::Decided(decision) => Some(decision),
            _ => None,
        }
    }

    fn verified(&self) -> Option<bool> {
        self.studio.hub.choice().verified().map(Result::is_ok)
    }
}

#[test]
fn an_upgrade_writes_only_the_project_file_and_grants_after_it() -> Test {
    let text = document()?;
    let mut desk = Desk::new()?;
    let root = desk.folder(
        "Old",
        &[("project.godot", SETTINGS), ("graphs/main.fwdoc", &text)],
    )?;
    let before = held(&root)?;
    desk.ask(&root);
    assert_eq!(desk.screen(), Screen::Welcome(Step::Upgrade));
    // The only document is taken as chosen, and nothing is written by that.
    assert_eq!(desk.verified(), Some(true));
    assert_eq!(held(&root)?, before);
    // Without a grant the single button writes nothing.
    desk.settled(HubMsg::Choice(Msg::Confirm));
    assert_eq!(held(&root)?, before);

    desk.settled(HubMsg::Cancel);
    assert_eq!(desk.screen(), Screen::Welcome(Step::Home));
    assert_eq!(held(&root)?, before);

    desk.ask(&root);
    desk.send(HubMsg::TrustAndOpen);
    // While it is written nothing is granted and nothing leads away.
    assert!(desk.studio.prefs.trusted.is_empty());
    desk.send(HubMsg::Cancel);
    assert_eq!(desk.screen(), Screen::Welcome(Step::Upgrade));
    desk.studio.deliver();
    assert_eq!(desk.screen(), Screen::Workspace);
    // The walk that confirmed the write is what the recent project counts.
    let rows = desk.studio.hub.recents().rows();
    assert!(
        rows.iter()
            .any(|row| row.details().contains("1 document ·"))
    );
    let mut after = held(&root)?;
    let manifest = after.remove(&root.join("Old.fwks"));
    assert_eq!(
        manifest.as_deref(),
        Some(&b"frameworks-project 1\nentry graphs/main.fwdoc\n"[..])
    );
    assert_eq!(after, before);
    assert_eq!(desk.studio.stranger(), None);

    // A root that is allowed already has the single button.
    fs::remove_file(root.join("Old.fwks"))?;
    desk.ask(&root);
    desk.settled(HubMsg::Choice(Msg::Confirm));
    assert_eq!(desk.screen(), Screen::Workspace);
    assert!(root.join("Old.fwks").is_file());
    assert_eq!(desk.studio.stranger(), None);
    Ok(())
}

#[test]
fn several_documents_are_chosen_by_hand_and_a_broken_one_is_refused() -> Test {
    let text = document()?;
    let mut desk = Desk::new()?;
    let files = [
        ("project.godot", SETTINGS),
        ("a.fwdoc", "broken"),
        ("b.fwdoc", text.as_str()),
    ];
    let root = desk.folder("Old", &files)?;
    let before = held(&root)?;
    desk.ask(&root);
    assert_eq!(desk.studio.hub.choice().chosen(), None);
    desk.choose(root.join("a.fwdoc"));
    assert_eq!(desk.verified(), Some(false));
    desk.settled(HubMsg::OpenSafe);
    assert_eq!(held(&root)?, before);

    desk.choose(root.join("b.fwdoc"));
    desk.settled(HubMsg::OpenSafe);
    assert_eq!(desk.screen(), Screen::Workspace);
    assert!(root.join("Old.fwks").is_file());
    assert!(desk.studio.prefs.trusted.is_empty());
    assert!(desk.studio.stranger().is_some());
    Ok(())
}

#[test]
fn a_folder_that_changed_before_the_confirmation_is_not_written() -> Test {
    let text = document()?;
    let mut desk = Desk::new()?;
    let root = desk.folder("Old", &[("project.godot", SETTINGS), ("a.fwdoc", &text)])?;
    desk.ask(&root);
    fs::write(root.join("b.fwdoc"), &text)?;
    let before = held(&root)?;
    desk.settled(HubMsg::TrustAndOpen);
    assert_eq!(held(&root)?, before);
    assert_eq!(desk.screen(), Screen::Welcome(Step::Upgrade));
    assert_eq!(desk.studio.hub.choice().note(), Some(MOVED_ON));
    assert!(desk.studio.prefs.trusted.is_empty());

    // The chosen document is read once more too.
    desk.choose(root.join("a.fwdoc"));
    fs::write(root.join("a.fwdoc"), "changed")?;
    desk.settled(HubMsg::TrustAndOpen);
    assert!(!root.join("Old.fwks").exists());
    assert!(desk.studio.hub.choice().note().is_some());
    Ok(())
}

#[test]
fn a_repair_replaces_the_project_file_and_grants_nothing() -> Test {
    let text = document()?;
    let mut desk = Desk::new()?;
    let files = [
        ("Game.fwks", GONE),
        ("project.godot", SETTINGS),
        ("other.fwdoc", text.as_str()),
    ];
    let root = desk.folder("Quest", &files)?;
    let manifest = root.join("Game.fwks");
    desk.ask(&root);
    assert_eq!(desk.screen(), Screen::Welcome(Step::Repair));
    assert_eq!(desk.verified(), Some(true));

    // Another program writes it between what was shown and the confirmation.
    let external = "frameworks-project 1\nentry graphs/else.fwdoc\n";
    fs::write(&manifest, external)?;
    desk.settled(HubMsg::Choice(Msg::Confirm));
    assert_eq!(fs::read_to_string(&manifest)?, external);
    assert_eq!(desk.screen(), Screen::Welcome(Step::Repair));
    let shown = match desk.decision() {
        Some(Decision::Repair(candidate, _)) => candidate.manifest(),
        _ => None,
    };
    let shown = shown.and_then(|held| held.entry()).ok_or("no entry")?;
    assert!(same_file(shown, Path::new("graphs/else.fwdoc")));
    assert!(desk.studio.hub.choice().note().is_some());

    let before = held(&root)?;
    desk.settled(HubMsg::TrustAndOpen);
    assert_eq!(held(&root)?, before, "a repair takes no consent");
    desk.settled(HubMsg::Choice(Msg::Confirm));
    let mut after = held(&root)?;
    assert_eq!(
        after.remove(&manifest).as_deref(),
        Some(&b"frameworks-project 1\nentry other.fwdoc\n"[..])
    );
    let mut before = before;
    before.remove(&manifest);
    assert_eq!(after, before);
    // The normal decision about a root not known yet, once.
    assert_eq!(desk.screen(), Screen::Welcome(Step::Trust));
    assert!(desk.studio.prefs.trusted.is_empty());
    Ok(())
}

#[test]
fn a_project_file_of_a_newer_format_is_left_alone() -> Test {
    let text = document()?;
    let mut desk = Desk::new()?;
    let files = [
        ("Game.fwks", "frameworks-project 2\n"),
        ("project.godot", SETTINGS),
        ("other.fwdoc", text.as_str()),
    ];
    let root = desk.folder("Quest", &files)?;
    let before = held(&root)?;
    desk.ask(&root);
    assert!(matches!(desk.decision(), Some(Decision::Rejected(_))));
    desk.choose(root.join("other.fwdoc"));
    desk.settled(HubMsg::Choice(Msg::Confirm));
    assert_eq!(held(&root)?, before);
    Ok(())
}

#[test]
fn an_import_of_a_project_only_offers_to_open_it() -> Test {
    let text = document()?;
    let mut desk = Desk::new()?;
    let files = [
        ("Game.fwks", "frameworks-project 1\nentry a.fwdoc\n"),
        ("project.godot", SETTINGS),
        ("a.fwdoc", text.as_str()),
    ];
    let root = desk.folder("Quest", &files)?;
    let before = held(&root)?;
    desk.settled(HubMsg::Ask(Request::ImportFolder(root.clone())));
    assert_eq!(desk.screen(), Screen::Welcome(Step::Home));
    assert!(matches!(desk.decision(), Some(Decision::Open(..))));
    assert_eq!(desk.studio.project_path(), None);
    desk.ask(&root);
    assert_eq!(desk.screen(), Screen::Welcome(Step::Trust));
    assert_eq!(held(&root)?, before);
    Ok(())
}

#[test]
fn what_an_unfinished_new_project_leaves_is_told_and_kept() -> Test {
    let text = document()?;
    let mut desk = Desk::new()?;
    let root = desk.folder("Half", &[("graphs/main.fwdoc", &text)])?;
    fs::create_dir(root.join("scenes"))?;
    let before = held(&root)?;
    desk.ask(&root);
    assert!(matches!(desk.decision(), Some(Decision::Partial(_))));
    assert_eq!(desk.screen(), Screen::Welcome(Step::Home));
    assert_eq!(held(&root)?, before);

    // Anything else in it, or a file out of order, is not that pattern.
    fs::write(root.join("notes.txt"), "mine")?;
    desk.ask(&root);
    assert!(matches!(desk.decision(), Some(Decision::Documents(_))));
    let odd = desk.folder("Odd", &[("export_presets.cfg", "")])?;
    fs::create_dir(odd.join("graphs"))?;
    fs::create_dir(odd.join("scenes"))?;
    desk.ask(&odd);
    assert!(matches!(desk.decision(), Some(Decision::NoProject(_))));
    Ok(())
}

#[test]
fn a_write_that_reports_an_error_over_a_project_file_says_why_and_claims_nothing() -> Test {
    let text = document()?;
    let mut desk = Desk::new()?;
    let files = [
        ("Game.fwks", "frameworks-project 1\nentry a.fwdoc\n"),
        ("project.godot", SETTINGS),
        ("a.fwdoc", text.as_str()),
    ];
    let root = desk.folder("Quest", &files)?;
    // What the fresh look finds after a write whose read-back failed.
    let found = resolve(
        Request::OpenFolder(root),
        &desk.studio.records(),
        &AtomicBool::new(false),
    );
    assert!(matches!(found, Decision::Open(..)));
    desk.studio.hub.choice.writing = Some((900, None));
    let outcome = Outcome {
        decision: found,
        result: Err(Refusal::Write(String::from("not read back"))),
    };
    desk.settled(HubMsg::Choice(Msg::Written(900, Some(Arc::new(outcome)))));
    assert_eq!(desk.screen(), Screen::Welcome(Step::Home));
    assert_eq!(desk.studio.status, UNCONFIRMED);
    assert!(matches!(
        &desk.studio.files.dialog,
        Some(Dialog::Notice { path, .. }) if path == "not read back"
    ));
    Ok(())
}

#[test]
fn a_document_used_lately_is_not_preselected_and_only_the_chosen_one_is_declared() -> Test {
    let mut desk = Desk::new()?;
    let root = desk.folder("Old", &[("project.godot", SETTINGS)])?;
    fs::create_dir(root.join("graphs"))?;
    for at in 0..12 {
        let name = ["graphs/", &at.to_string(), ".fwdoc"].concat();
        fs::write(root.join(name), numbered(at + 1)?)?;
    }
    let used = root.join("graphs/7.fwdoc");
    drop(desk.studio.open_path(&used));
    desk.studio.deliver();
    let listed = crate::storage::recent::read(&desk.scratch.file("state").join("recent.txt"));
    let listed = listed.map_err(|error| error.message())?;
    assert!(listed.iter().any(|path| same_file(path, &used)));
    let before = held(&root)?;
    desk.ask(&root);
    assert_eq!(desk.studio.hub.choice().chosen(), None);
    assert_eq!(desk.verified(), None);
    desk.choose(root.join("graphs/3.fwdoc"));
    desk.settled(HubMsg::OpenSafe);
    let mut after = held(&root)?;
    assert_eq!(
        after.remove(&root.join("Old.fwks")).as_deref(),
        Some(&b"frameworks-project 1\nentry graphs/3.fwdoc\n"[..])
    );
    assert_eq!(after, before);
    Ok(())
}

#[test]
fn a_cancelled_repair_leaves_the_tree_and_lists_nothing() -> Test {
    let text = document()?;
    let mut desk = Desk::new()?;
    let files = [
        ("Game.fwks", GONE),
        ("project.godot", SETTINGS),
        ("other.fwdoc", text.as_str()),
    ];
    let root = desk.folder("Quest", &files)?;
    let before = held(&root)?;
    desk.ask(&root);
    assert_eq!(desk.verified(), Some(true));
    desk.settled(HubMsg::Cancel);
    assert_eq!(desk.screen(), Screen::Welcome(Step::Home));
    assert_eq!(held(&root)?, before);
    assert!(desk.studio.hub.recents().rows().is_empty());
    Ok(())
}

#[test]
fn an_upgrade_grants_nothing_that_was_not_saved() -> Test {
    let text = document()?;
    let mut desk = Desk::new()?;
    let root = desk.folder("Old", &[("project.godot", SETTINGS), ("a.fwdoc", &text)])?;
    desk.ask(&root);
    // The project file is not registered.
    let found = resolve(
        Request::OpenFolder(root.clone()),
        &desk.studio.records(),
        &AtomicBool::new(false),
    );
    desk.studio.hub.choice.writing = Some((900, Some(Consent::Trust)));
    let outcome = Outcome {
        decision: found,
        result: Err(Refusal::Write(String::from("refused"))),
    };
    desk.settled(HubMsg::Choice(Msg::Written(900, Some(Arc::new(outcome)))));
    assert_eq!(desk.screen(), Screen::Welcome(Step::Upgrade));
    assert!(desk.studio.prefs.trusted.is_empty());

    // It is registered, and the preferences are another program's by then.
    let preferences = desk.studio.preferences.clone().ok_or("no file")?;
    fs::create_dir_all(preferences.parent().ok_or("no folder")?)?;
    fs::write(preferences, "theirs")?;
    desk.choose(root.join("a.fwdoc"));
    desk.settled(HubMsg::TrustAndOpen);
    assert_eq!(desk.screen(), Screen::Workspace);
    assert!(root.join("Old.fwks").is_file());
    assert!(desk.studio.prefs.trusted.is_empty());
    assert!(desk.studio.stranger().is_some());
    assert_eq!(desk.studio.status, NOT_SAVED);
    Ok(())
}
