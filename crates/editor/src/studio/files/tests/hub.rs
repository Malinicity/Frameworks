//! The welcome hub against real project folders: the start, the one resolution,
//! entering a project, recovery, and what is taken while no graph is in front.

use super::*;
use crate::studio::app::Sources;
use crate::studio::welcome::{Decision, Msg, Request, Screen, Shown, Step};
use std::path::{Path, PathBuf};
use visual::document::{DocumentData, DocumentId, GraphId, NamedGraph, encode};
use visual::graph::GraphData;

mod entered;
mod recovery;

const BARE: &str = "frameworks-project 1\n";
const ENTRY: &str = "frameworks-project 1\nentry graphs/main.fwdoc\n";
pub(super) const SETTINGS: &str = "config_version=5\n\n[application]\n\nconfig/name=\"Game\"\n";
const HOME: Screen = Screen::Welcome(Step::Home);

pub(super) fn document(id: u128) -> Result<String, Box<dyn Error>> {
    let graph = NamedGraph {
        id: GraphId::new(0),
        name: "Main".into(),
        data: GraphData::default(),
    };
    let data = DocumentData::new(DocumentId::new(id), Vec::from([graph]));
    encode(&data).map_err(|_| Box::from(Failure("the sample document was refused")))
}

/// A folder `name` of the scratch folder holding `files`.
pub(super) fn folder(
    scratch: &Scratch,
    name: &str,
    files: &[(&str, &str)],
) -> Result<PathBuf, Box<dyn Error>> {
    let root = scratch.file(name);
    fs::create_dir_all(&root)?;
    for (file, text) in files {
        let path = root.join(file);
        fs::create_dir_all(path.parent().ok_or(Failure("no folder"))?)?;
        fs::write(path, text)?;
    }
    Ok(root)
}

/// A native project whose entry is its one document.
pub(super) fn game(scratch: &Scratch, name: &str) -> Result<PathBuf, Box<dyn Error>> {
    let entry = document(7)?;
    folder(
        scratch,
        name,
        &[
            ("Game.fwks", ENTRY),
            ("project.godot", SETTINGS),
            ("graphs/main.fwdoc", &entry),
        ],
    )
}

pub(super) fn bare_game(scratch: &Scratch, name: &str) -> Result<PathBuf, Box<dyn Error>> {
    folder(
        scratch,
        name,
        &[("Game.fwks", BARE), ("project.godot", SETTINGS)],
    )
}

/// A window start, after a session that left `remembered` in the preferences.
pub(super) fn started(
    scratch: Scratch,
    remembered: Option<&Path>,
    reopen: bool,
    asked: Option<Request>,
) -> Result<Editor, Box<dyn Error>> {
    let preferences = scratch.file("preferences.txt");
    let mut before = Editor::over(scratch)?;
    before.studio.preferences = Some(preferences.clone());
    before.studio.prefs.reopen_last_project = reopen;
    before
        .studio
        .choose_project(remembered.map(Path::to_path_buf));
    let mut editor = Editor::over(before.scratch)?;
    editor.studio.build.store = Some(editor.scratch.file("state/builds"));
    drop(editor.studio.start_from(Sources {
        preferences: Some(preferences),
        folder: Some(editor.scratch.path().to_path_buf()),
        drafts: Some(editor.scratch.file("recovery")),
        projects: Some(editor.scratch.file("projects.txt")),
        named: None,
        asked,
    }));
    Ok(editor)
}

/// A settled start that opens nothing.
pub(super) fn at_home(scratch: Scratch) -> Result<Editor, Box<dyn Error>> {
    let mut editor = started(scratch, None, false, None)?;
    editor.settle();
    Ok(editor)
}

pub(super) fn hub(editor: &mut Editor, message: Msg) {
    editor.act(Action::Hub(message));
}

fn ask(editor: &mut Editor, root: &Path) {
    hub(editor, Msg::Ask(Request::OpenFolder(root.to_path_buf())));
    editor.settle();
    allow(editor);
}

/// Answer the decision about a root not allowed yet with Trust and Open.
pub(super) fn allow(editor: &mut Editor) {
    if screen(editor) == Screen::Welcome(Step::Trust) {
        hub(editor, Msg::TrustAndOpen);
        editor.settle();
    }
}

pub(super) fn screen(editor: &Editor) -> Screen {
    editor.studio.hub.screen()
}

pub(super) fn same(first: Option<&Path>, second: &Path) -> bool {
    first.is_some_and(|first| fs::canonicalize(first).ok() == fs::canonicalize(second).ok())
}

pub(super) fn open_in(editor: &Editor, root: &Path) -> bool {
    same(editor.studio.project_path(), root)
}

fn recent(editor: &Editor) -> Option<&Path> {
    let list = editor.studio.hub.projects()?;
    list.entries().first().map(|entry| entry.root())
}

fn count(editor: &Editor) -> usize {
    editor.studio.workspace.documents().len()
}

pub(super) fn decided(editor: &Editor) -> Option<&Decision> {
    match editor.studio.hub.shown() {
        Shown::Decided(decision) => Some(decision),
        _ => None,
    }
}

#[test]
fn a_start_shows_home_and_neither_opens_nor_reads_anything() -> Outcome {
    let scratch = Scratch::new()?;
    let dir = game(&scratch, "Quest")?;
    let mut editor = started(scratch, Some(&dir), false, None)?;
    editor.settle();
    assert_eq!(screen(&editor), HOME);
    assert_eq!(editor.studio.project_path(), None);
    assert_eq!(count(&editor), 1);
    assert!(!editor.studio.reference.read_kept());
    // What acts on a graph is not taken behind the hub.
    editor.add();
    editor.command(F::Save);
    assert!(editor.dialog().is_none());
    assert!(!editor.studio.workspace.documents()[0].is_dirty());
    assert!(!editor.studio.reference.read_kept());
    // The first document shown reads what was kept of the engine.
    hub(&mut editor, Msg::Resume);
    assert_eq!(screen(&editor), Screen::Workspace);
    assert!(editor.studio.reference.read_kept());
    Ok(())
}

#[test]
fn a_named_manifest_wins_over_reopening_and_enters_its_entry() -> Outcome {
    let scratch = Scratch::new()?;
    let last = bare_game(&scratch, "Last")?;
    let dir = game(&scratch, "Quest")?;
    let asked = Request::OpenManifest {
        path: dir.join("Game.fwks"),
        replacing: None,
    };
    let mut editor = started(scratch, Some(&last), true, Some(asked))?;
    editor.settle();
    // A file that was asked for is no authority: the decision comes first.
    assert_eq!(editor.studio.project_path(), None);
    allow(&mut editor);
    assert_eq!(screen(&editor), Screen::Workspace);
    assert!(open_in(&editor, &dir));
    // The untouched example made way for the entry.
    assert_eq!(count(&editor), 1);
    let entry = editor.studio.workspace.documents()[0].path();
    assert!(same(entry, &dir.join("graphs/main.fwdoc")));
    assert!(same(recent(&editor), &dir));
    Ok(())
}

#[test]
fn a_manifest_that_cannot_be_read_is_said_and_nothing_else_is_opened() -> Outcome {
    let scratch = Scratch::new()?;
    let last = bare_game(&scratch, "Last")?;
    let asked = Request::OpenManifest {
        path: scratch.file("Gone/Game.fwks"),
        replacing: None,
    };
    let mut editor = started(scratch, Some(&last), true, Some(asked))?;
    editor.settle();
    assert_eq!(screen(&editor), HOME);
    assert!(decided(&editor).is_some());
    assert_eq!(editor.studio.project_path(), None);
    Ok(())
}

#[test]
fn reopen_waits_for_an_open_decision_and_is_taken_once() -> Outcome {
    let scratch = Scratch::new()?;
    let dir = bare_game(&scratch, "Quest")?;
    let mut editor = started(scratch, Some(&dir), true, None)?;
    editor.command(F::Preferences);
    editor.settle();
    assert_eq!(editor.studio.project_path(), None);
    editor.act(Action::Cancel);
    editor.settle();
    assert!(open_in(&editor, &dir));
    assert!(editor.studio.bare());
    editor.command(F::CloseProject);
    editor.settle();
    assert_eq!(screen(&editor), HOME);
    assert_eq!(editor.studio.project_path(), None);
    Ok(())
}

#[test]
fn going_elsewhere_gives_up_the_reopen() -> Outcome {
    let scratch = Scratch::new()?;
    let dir = bare_game(&scratch, "Quest")?;
    let mut editor = started(scratch, Some(&dir), true, None)?;
    hub(&mut editor, Msg::Home);
    editor.settle();
    assert_eq!(screen(&editor), HOME);
    assert_eq!(editor.studio.project_path(), None);
    Ok(())
}

#[test]
fn a_reopen_that_finds_something_to_decide_stops_at_home() -> Outcome {
    let scratch = Scratch::new()?;
    let dir = folder(&scratch, "Plain", &[("project.godot", SETTINGS)])?;
    let mut editor = started(scratch, Some(&dir), true, None)?;
    editor.settle();
    assert_eq!(screen(&editor), HOME);
    assert!(matches!(decided(&editor), Some(Decision::Review(_))));
    assert_eq!(editor.studio.project_path(), None);
    Ok(())
}

#[test]
fn each_decision_leads_to_its_step_and_cancel_goes_back() -> Outcome {
    let scratch = Scratch::new()?;
    let text = document(7)?;
    let doc = ("x.fwdoc", text.as_str());
    let engine = ("project.godot", SETTINGS);
    let cases = [
        (folder(&scratch, "Upgrade", &[engine, doc])?, Step::Upgrade),
        (folder(&scratch, "Review", &[engine])?, Step::Review),
        (folder(&scratch, "Loose", &[doc])?, Step::ChooseDocument),
        (
            folder(&scratch, "Repair", &[("Game.fwks", BARE), engine, doc])?,
            Step::Repair,
        ),
        (folder(&scratch, "Empty", &[])?, Step::Home),
    ];
    let mut editor = at_home(scratch)?;
    for (root, step) in &cases {
        ask(&mut editor, root);
        assert_eq!(screen(&editor), Screen::Welcome(*step), "{root:?}");
        assert!(decided(&editor).is_some());
        hub(&mut editor, Msg::Cancel);
        assert_eq!(screen(&editor), HOME);
    }
    // Asked from the Workspace, Cancel leads back to it.
    hub(&mut editor, Msg::Resume);
    ask(&mut editor, &cases[0].0);
    assert!(editor.studio.hub.over_workspace());
    hub(&mut editor, Msg::Cancel);
    assert_eq!(screen(&editor), Screen::Workspace);
    Ok(())
}

#[test]
fn only_the_newest_answer_counts_and_a_lost_worker_is_said() -> Outcome {
    let scratch = Scratch::new()?;
    let first = bare_game(&scratch, "First")?;
    let second = bare_game(&scratch, "Second")?;
    let mut editor = at_home(scratch)?;
    hub(&mut editor, Msg::Ask(Request::OpenFolder(first.clone())));
    hub(&mut editor, Msg::Cancel);
    editor.settle();
    assert_eq!(screen(&editor), HOME);
    assert_eq!(editor.studio.project_path(), None);

    hub(&mut editor, Msg::Ask(Request::OpenFolder(first.clone())));
    editor.lose();
    assert_eq!(screen(&editor), HOME);
    assert!(matches!(editor.studio.hub.shown(), Shown::Lost));
    assert!(editor.studio.hub.asked().is_some());
    assert!(!editor.studio.hub.busy());

    hub(&mut editor, Msg::Ask(Request::OpenFolder(first)));
    hub(&mut editor, Msg::Ask(Request::OpenFolder(second.clone())));
    editor.step_newest();
    editor.settle();
    allow(&mut editor);
    assert!(open_in(&editor, &second));
    Ok(())
}
