//! End-to-end document flows against real temporary files. Background results
//! wait in a queue, so each test decides when a completion arrives.

use super::{Action, After, Control, Dialog, FileCommand as F, Files};
use crate::storage::tests::Scratch;
use crate::studio::{Message, Studio};
use std::{error::Error, fs};
use visual::graph::{Edit, GraphError, Kind};

mod closing;
mod comparing;
mod conflicts;
mod content;
mod documents;
mod drafts;
mod graphs;
mod hub;
mod merging;
mod openings;
mod operations;
mod projects;
mod sets;
mod spread;
mod startup;
mod tables;
mod templates;
mod unknown;
mod unverified;
type Outcome = Result<(), Box<dyn Error>>;

#[derive(Debug)]
struct Failure(&'static str);

impl std::fmt::Display for Failure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.0)
    }
}

impl Error for Failure {}

struct Editor {
    studio: Studio,
    scratch: Scratch,
}

impl Editor {
    fn new() -> Result<Self, Box<dyn Error>> {
        Self::over(Scratch::new()?)
    }

    /// A fresh editor process over an existing folder.
    fn over(scratch: Scratch) -> Result<Self, Box<dyn Error>> {
        let mut studio = Studio::new().map_err(|error| Failure(error.message()))?;
        studio.files = Files::new(
            Some(scratch.path().to_path_buf()),
            Some(scratch.file("recovery")),
        );
        Ok(Self { studio, scratch })
    }

    fn send(&mut self, message: Message) {
        drop(self.studio.update(message));
    }

    fn act(&mut self, action: Action) {
        self.send(Message::File(action));
    }

    fn command(&mut self, command: F) {
        self.act(Action::Command(command));
    }

    /// Deliver every pending background result, including the ones they cause.
    fn settle(&mut self) {
        while self.step() {}
    }

    /// Run the oldest pending background work and deliver its result.
    fn step(&mut self) -> bool {
        let work = self.studio.files.pending.pop_front();
        self.run(work)
    }

    /// Run the newest pending work first: workers are not ordered.
    fn step_newest(&mut self) -> bool {
        let work = self.studio.files.pending.pop_back();
        self.run(work)
    }

    fn run(&mut self, work: Option<super::Work>) -> bool {
        let Some(work) = work else {
            return false;
        };
        self.act((work.run)());
        true
    }

    /// The worker of the oldest pending work dies without reporting.
    fn lose(&mut self) {
        if let Some(work) = self.studio.files.pending.pop_front() {
            self.act(work.lost);
        }
    }

    fn save_as(&mut self, name: &str) {
        self.command(F::SaveAs);
        self.act(Action::Name(name.to_owned()));
        self.act(Action::Submit);
    }

    fn open(&mut self, name: &str) {
        self.command(F::Open);
        self.settle();
        self.act(Action::Name(name.to_owned()));
        self.act(Action::Submit);
        self.settle();
    }

    fn add(&mut self) {
        self.send(Message::Add(Kind::Health));
    }

    /// An edit that assigns no identity, so undoing it restores the same bytes.
    fn remove_node(&mut self) -> Outcome {
        let id = self.studio.session().graph().nodes().next();
        let id = id
            .map(|node| node.id())
            .ok_or(Failure("no node to remove"))?;
        let revision = self.studio.workspace.session().revision();
        let editing = self.studio.workspace.edit();
        let edited =
            editing.and_then(|editing| editing.apply(revision, Edit::Delete(id)).map(drop));
        edited.map_err(|error| Box::new(Failure(error.message())) as Box<dyn Error>)
    }

    fn nodes(&self) -> usize {
        self.studio.session().graph().nodes().count()
    }

    fn dirty(&self) -> bool {
        let document = self.studio.workspace.document();
        document.is_some_and(|document| document.is_dirty())
    }

    fn bound(&self) -> bool {
        let document = self.studio.workspace.document();
        document.is_some_and(|document| document.binding().is_some())
    }

    fn documents(&self) -> usize {
        self.studio.workspace.documents().len()
    }

    fn dialog(&self) -> Option<&Dialog> {
        self.studio.files.dialog.as_ref()
    }

    fn drafts(&self) -> usize {
        let Ok(entries) = fs::read_dir(self.scratch.file("recovery")) else {
            return 0;
        };
        entries
            .filter_map(Result::ok)
            .filter(|entry| {
                entry
                    .path()
                    .extension()
                    .is_some_and(|value| value == "fwdraft")
            })
            .count()
    }

    fn autosave(&mut self) {
        drop(self.studio.watch_drafts());
        self.settle();
    }
}

#[test]
fn new_edit_save_as_modify_save_close_and_open() -> Outcome {
    let mut editor = Editor::new()?;
    editor.command(F::New);
    assert_eq!(editor.documents(), 2);
    assert!(!editor.dirty());
    editor.add();
    assert!(editor.dirty());
    editor.save_as("Combate");
    assert!(
        !editor.bound(),
        "the path changes only after the write succeeds"
    );
    editor.settle();
    assert!(editor.bound() && !editor.dirty());
    assert!(editor.studio.session().can_undo(), "saving keeps history");
    let file = editor.scratch.file("Combate.fwdoc");
    let first = fs::read_to_string(&file)?;

    editor.add();
    editor.command(F::Save);
    editor.settle();
    assert!(!editor.dirty());
    assert_ne!(fs::read_to_string(&file)?, first);

    editor.command(F::Close);
    assert_eq!(editor.documents(), 1);
    editor.open("Combate.fwdoc");
    assert!(editor.dialog().is_none());
    assert_eq!(editor.documents(), 2);
    assert_eq!(editor.nodes(), 2);
    assert!(editor.bound() && !editor.dirty());
    assert!(
        !editor.studio.session().can_undo(),
        "opening starts a new history"
    );
    Ok(())
}

#[test]
fn opening_never_writes_and_reopening_activates_the_same_document() -> Outcome {
    let mut editor = Editor::new()?;
    editor.save_as("Demo");
    editor.settle();
    let file = editor.scratch.file("Demo.fwdoc");
    let bytes = fs::read(&file)?;
    let modified = fs::metadata(&file)?.modified()?;
    editor.command(F::New);
    editor.open("Demo.fwdoc");
    assert_eq!(editor.documents(), 2);
    assert_eq!(editor.nodes(), 7);
    assert_eq!(fs::read(&file)?, bytes);
    assert_eq!(fs::metadata(&file)?.modified()?, modified);
    assert_eq!(editor.drafts(), 0);
    Ok(())
}

#[test]
fn undo_to_the_saved_content_is_clean_and_view_state_never_dirties() -> Outcome {
    let mut editor = Editor::new()?;
    editor.add();
    editor.save_as("Clean");
    editor.settle();
    editor.send(Message::SelectAll);
    editor.send(Message::Snap);
    editor.send(Message::Minimap);
    editor.send(Message::Camera(crate::graph::CameraAction::ZoomIn));
    assert!(!editor.dirty());
    editor.remove_node()?;
    assert!(editor.dirty());
    editor.send(Message::Undo);
    assert!(!editor.dirty());
    editor.send(Message::Redo);
    assert!(editor.dirty());
    Ok(())
}

#[test]
fn cancelling_save_as_writes_nothing() -> Outcome {
    let mut editor = Editor::new()?;
    editor.command(F::SaveAs);
    editor.settle();
    editor.act(Action::Name(String::from("Never")));
    editor.act(Action::Cancel);
    editor.settle();
    assert!(!editor.bound());
    assert!(!editor.scratch.file("Never.fwdoc").exists());
    Ok(())
}

#[test]
fn an_occupied_destination_needs_explicit_replacement() -> Outcome {
    let mut editor = Editor::new()?;
    let file = editor.scratch.file("Taken.fwdoc");
    fs::write(&file, "not ours")?;
    editor.save_as("Taken");
    assert!(matches!(
        editor.dialog(),
        Some(Dialog::Confirm {
            expect: crate::storage::Expect::Matches(_),
            outside: false,
            ..
        })
    ));
    editor.act(Action::Cancel);
    editor.settle();
    assert_eq!(fs::read_to_string(&file)?, "not ours");
    assert!(!editor.bound());
    editor.save_as("Taken");
    editor.act(Action::Confirm);
    editor.settle();
    assert!(editor.bound());
    assert!(fs::read_to_string(&file)?.starts_with("frameworks-document "));
    Ok(())
}

#[test]
fn a_destination_outside_the_root_needs_confirmation() -> Outcome {
    let mut editor = Editor::new()?;
    let outside = Scratch::new()?;
    editor.command(F::SaveAs);
    editor.settle();
    editor.act(Action::Location(
        outside.path().to_string_lossy().into_owned(),
    ));
    editor.act(Action::Go);
    editor.settle();
    editor.act(Action::Name(String::from("Elsewhere")));
    editor.act(Action::Submit);
    assert!(matches!(
        editor.dialog(),
        Some(Dialog::Confirm {
            expect: crate::storage::Expect::Absent,
            outside: true,
            ..
        })
    ));
    assert!(!outside.file("Elsewhere.fwdoc").exists());
    editor.act(Action::Confirm);
    editor.settle();
    assert!(outside.file("Elsewhere.fwdoc").exists());
    Ok(())
}

#[test]
fn invalid_names_stay_in_the_form() -> Outcome {
    let mut editor = Editor::new()?;
    for name in ["", "   ", "..", "a/b", "a\\b", "what?"] {
        editor.command(F::SaveAs);
        editor.settle();
        editor.act(Action::Name(name.to_owned()));
        editor.act(Action::Submit);
        assert!(
            matches!(editor.dialog(), Some(Dialog::Browse(browser)) if browser.error().is_some()),
            "{name:?} was accepted"
        );
        editor.act(Action::Cancel);
    }
    Ok(())
}

#[test]
fn edits_made_while_a_save_is_in_flight_stay_dirty() -> Outcome {
    let mut editor = Editor::new()?;
    editor.command(F::New);
    editor.add();
    editor.save_as("Race");
    editor.remove_node()?;
    editor.settle();
    assert!(editor.bound());
    assert!(editor.dirty());
    editor.send(Message::Undo);
    assert!(!editor.dirty());
    Ok(())
}

#[test]
fn a_second_save_waits_for_the_first() -> Outcome {
    let mut editor = Editor::new()?;
    editor.save_as("Once");
    editor.settle();
    editor.add();
    editor.command(F::Save);
    editor.command(F::Save);
    assert_eq!(editor.studio.files.pending.len(), 1);
    editor.settle();
    assert!(!editor.dirty());
    Ok(())
}

#[test]
fn a_rejected_file_reports_its_line_and_changes_nothing() -> Outcome {
    let mut editor = Editor::new()?;
    editor.save_as("Good");
    editor.settle();
    let text = fs::read_to_string(editor.scratch.file("Good.fwdoc"))?;
    let broken = text.replacen("counters nodes=", "counters knots=", 1);
    fs::write(editor.scratch.file("Broken.fwdoc"), broken)?;
    editor.send(Message::SelectAll);
    let selected = editor.studio.selection.clone();
    let active = editor.studio.workspace.active;
    editor.open("Broken.fwdoc");
    let Some(Dialog::Browse(browser)) = editor.dialog() else {
        return Err(Box::new(Failure("the chooser closed on a rejected file")));
    };
    assert_eq!(browser.error().and_then(|(_, line)| line), Some(14));
    assert_eq!(editor.documents(), 1);
    assert_eq!(editor.studio.workspace.active, active);
    assert_eq!(editor.studio.selection, selected);
    Ok(())
}

#[test]
fn a_load_that_finishes_after_cancelling_is_ignored() -> Outcome {
    let mut editor = Editor::new()?;
    editor.save_as("Late");
    editor.settle();
    editor.command(F::New);
    editor.command(F::Close);
    editor.command(F::Open);
    editor.settle();
    editor.act(Action::Name(String::from("Late.fwdoc")));
    editor.act(Action::Submit);
    let before = editor.documents();
    editor.act(Action::Cancel);
    editor.settle();
    assert_eq!(editor.documents(), before);
    assert!(editor.dialog().is_none());
    Ok(())
}

#[test]
fn a_pending_decision_blocks_editing() -> Outcome {
    let mut editor = Editor::new()?;
    editor.command(F::SaveAs);
    editor.add();
    editor.send(Message::Delete);
    editor.command(F::New);
    assert_eq!(editor.nodes(), 7);
    assert_eq!(editor.documents(), 1);
    editor.send(Message::DismissPopup);
    assert!(editor.dialog().is_none());
    Ok(())
}

#[test]
fn save_all_writes_bound_documents_and_asks_for_unbound_ones() -> Outcome {
    let mut editor = Editor::new()?;
    editor.save_as("Bound");
    editor.settle();
    editor.add();
    editor.command(F::New);
    editor.add();
    editor.command(F::SaveAll);
    editor.settle();
    let Some(Dialog::Browse(browser)) = editor.dialog() else {
        return Err(Box::new(Failure(
            "the unbound document was not offered a path",
        )));
    };
    assert!(browser.name().starts_with("Untitled"));
    editor.act(Action::Name(String::from("Second")));
    editor.act(Action::Submit);
    editor.settle();
    assert!(
        editor
            .studio
            .workspace
            .documents()
            .iter()
            .all(|document| !document.is_dirty())
    );
    Ok(())
}
