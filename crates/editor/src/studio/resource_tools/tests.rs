//! Answers that arrive late, twice or for something else than what is on screen.

use super::apply::{Direction, Pending, import};
use super::{Msg, STALE, Stage, Ticket, assets};
use crate::storage::resource_tools::{Batch, RECOVERY, Step};
use crate::storage::tests::Scratch;
use crate::studio::{Message, Studio};
use std::error::Error;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

type Outcome = Result<(), Box<dyn Error>>;

const SCENE: &str = "[gd_scene format=3]\n\n[node name=\"Top\" type=\"Node\"]\n\n[node name=\"One\" type=\"Node\" parent=\".\"]\n";

struct Desk {
    studio: Studio,
    scratch: Scratch,
}

impl Desk {
    fn new() -> Result<Self, Box<dyn Error>> {
        let scratch = Scratch::new()?;
        fs::write(scratch.file("project.godot"), "config_version=5\n")?;
        fs::write(scratch.file("top.tscn"), SCENE)?;
        let mut studio = Studio::new().map_err(|error| error.message())?;
        studio.prefs.project = Some(scratch.path().to_path_buf());
        Ok(Self { studio, scratch })
    }

    fn say(&mut self, msg: Msg) {
        drop(self.studio.update(Message::ResourceTools(msg)));
    }

    fn project(&self) -> Result<PathBuf, &'static str> {
        self.studio.resource_project().ok_or("no project")
    }

    /// The dialog's opening.
    fn open(&mut self) -> Result<u64, &'static str> {
        self.say(Msg::Open);
        Ok(self.studio.resource_form().ok_or("no dialog")?.open)
    }

    /// Answer the opening `open` with what the folder holds.
    fn read(&mut self, open: u64) -> Result<(), Box<dyn Error>> {
        let found = assets::read(self.scratch.path(), None);
        let project = self.project()?;
        self.say(Msg::Read(open, project, found));
        Ok(())
    }

    /// A write that is awaited, as if it had been started.
    fn writing(&mut self, operation: u64, batch: Option<Batch>) -> Result<(), &'static str> {
        self.studio.resources.busy = true;
        self.studio.pending_batch = Some(Pending {
            operation,
            project: self.project()?,
            batch: batch.map(|batch| (batch, Direction::Forward)),
        });
        Ok(())
    }

    fn says(&self, text: &str) -> bool {
        let mut lines = self.studio.build.lines.iter();
        lines.any(|line| line.text.contains(text))
    }
}

fn moved() -> Batch {
    Batch {
        files: Vec::new(),
        moves: vec![builder::Row {
            from: String::from("a"),
            to: String::from("b"),
            size: 0,
            sum: 0,
        }],
        pairs: Vec::new(),
    }
}

#[test]
fn the_scenes_are_kept_when_the_choice_changed_while_they_were_read() -> Outcome {
    let mut desk = Desk::new()?;
    let open = desk.open()?;
    desk.say(Msg::Tool(0));
    desk.read(open)?;
    assert!(desk.studio.resource_form().ok_or("closed")?.found.is_some());
    // The reading of a dialog that was closed answers nothing in the next one.
    desk.studio.files.dialog = None;
    let next = desk.open()?;
    assert_ne!(open, next);
    desk.read(open)?;
    assert!(desk.studio.resource_form().ok_or("closed")?.found.is_none());
    Ok(())
}

#[test]
fn a_chosen_node_is_followed_by_its_place_and_not_its_row() -> Outcome {
    let mut desk = Desk::new()?;
    let open = desk.open()?;
    desk.read(open)?;
    desk.say(Msg::Scene(0));
    desk.say(Msg::Node(1));
    // Another node takes the row the chosen one had.
    let added = SCENE.replace(
        "[node name=\"One\"",
        "[node name=\"New\" type=\"Node\" parent=\".\"]\n\n[node name=\"One\"",
    );
    fs::write(desk.scratch.file("top.tscn"), added)?;
    desk.read(open)?;
    let chosen = desk.studio.resource_form().ok_or("closed")?.chosen();
    let places: Vec<&str> = chosen.iter().map(|held| held.node.as_str()).collect();
    assert_eq!(places, ["One"]);
    // A chosen node that is gone takes the choice with it.
    fs::write(
        desk.scratch.file("top.tscn"),
        SCENE.replace("\"One\"", "\"Two\""),
    )?;
    desk.read(open)?;
    let form = desk.studio.resource_form().ok_or("closed")?;
    assert!(form.chosen().is_empty() && form.scene_path().is_none());
    assert!(form.note.is_some());
    Ok(())
}

#[test]
fn what_came_of_a_change_is_in_the_output_when_the_dialog_is_gone() -> Outcome {
    let mut desk = Desk::new()?;
    desk.writing(7, None)?;
    desk.say(Msg::Applied(7, Err(String::from("disk full")), Ok(())));
    assert!(desk.says("disk full"), "{}", desk.studio.status);
    assert!(!desk.studio.resources.busy);
    Ok(())
}

#[test]
fn an_older_answer_neither_frees_a_write_nor_enters_the_history() -> Outcome {
    let mut desk = Desk::new()?;
    desk.open()?;
    desk.writing(9, Some(moved()))?;
    desk.say(Msg::Applied(8, Ok(()), Ok(())));
    desk.say(Msg::Removed(8, Ok(Vec::new())));
    assert!(desk.studio.resources.busy && desk.studio.pending_batch.is_some());
    assert_eq!(desk.studio.resources.done.len(), 0);
    // Opening on another project does not free it, nor drop its history.
    let other = Scratch::new()?;
    fs::write(other.file("project.godot"), "config_version=5\n")?;
    desk.studio.files.dialog = None;
    let first = desk
        .studio
        .prefs
        .project
        .replace(other.path().to_path_buf());
    desk.open()?;
    assert!(desk.studio.resources.busy);
    desk.studio.files.dialog = None;
    desk.studio.prefs.project = first;
    desk.say(Msg::Applied(9, Ok(()), Err(String::from("no engine"))));
    assert_eq!(desk.studio.resources.done.len(), 1);
    assert!(desk.studio.import_pending());
    desk.writing(10, None)?;
    desk.say(Msg::Applied(10, Ok(()), Ok(())));
    assert!(!desk.studio.import_pending());
    Ok(())
}

#[test]
fn a_preview_answers_only_the_request_on_screen_and_the_current_build() -> Outcome {
    let mut desk = Desk::new()?;
    let open = desk.open()?;
    let ticket = Ticket {
        operation: 90,
        open,
        revision: 0,
        generation: 1,
        project: desk.project()?,
    };
    desk.studio.resource_form().ok_or("closed")?.stage = Stage::Running(91);
    desk.say(Msg::Previewed(ticket.clone(), Err(String::from("old"))));
    let form = desk.studio.resource_form().ok_or("closed")?;
    assert!(matches!(form.stage, Stage::Running(91)) && form.note.is_none());
    form.stage = Stage::Running(90);
    // No build is current for the project: what was made is not offered.
    desk.say(Msg::Previewed(ticket, Ok(Arc::default())));
    let form = desk.studio.resource_form().ok_or("closed")?;
    assert!(matches!(form.stage, Stage::Idle));
    assert_eq!(form.note.as_deref(), Some(STALE));
    Ok(())
}

#[test]
fn a_project_whose_files_are_not_settled_is_not_imported() -> Outcome {
    let desk = Desk::new()?;
    let (project, state) = (desk.project()?, desk.scratch.file("state"));
    let held = builder::Replace {
        path: String::from("top.tscn"),
        before: SCENE.as_bytes().to_vec(),
        after: b"[gd_scene format=3]\n".to_vec(),
    };
    let batch = Batch {
        files: vec![held],
        moves: Vec::new(),
        pairs: Vec::new(),
    };
    // Someone else writes the file and the change stops: it can be neither finished nor put back.
    let cut = crate::storage::resource_tools::apply(&state, &project, &batch, |step| {
        if step == Step::After(0) {
            fs::write(project.join("top.tscn"), "theirs")?;
            return Err(std::io::Error::other("cut"));
        }
        Ok(())
    });
    assert!(cut.is_err());
    let said = import(&state, &desk.scratch.file("engine.cmd"), &project)
        .err()
        .ok_or("it was imported")?;
    assert!(said.contains(RECOVERY), "{said}");
    Ok(())
}

#[test]
fn a_project_that_is_not_trusted_is_not_replayed() -> Outcome {
    let mut desk = Desk::new()?;
    desk.open()?;
    desk.studio.resources.done.push(moved());
    desk.studio.resources.at = 1;
    let engine = desk.scratch.file("engine.cmd");
    fs::write(&engine, "@exit /b 1\r\n")?;
    desk.studio.prefs.engine = Some(engine);
    desk.say(Msg::Undo);
    assert!(!desk.studio.resources.busy && desk.studio.pending_batch.is_none());
    assert_eq!(desk.studio.status, super::NEEDS_TRUST);
    Ok(())
}

#[test]
fn a_write_in_progress_holds_the_project() -> Outcome {
    let mut desk = Desk::new()?;
    let other = Scratch::new()?;
    fs::write(other.file("project.godot"), "config_version=5\n")?;
    let held = Some(desk.scratch.path().to_path_buf());
    desk.writing(1, None)?;

    // Preferences stays open on the refused change.
    drop(desk.studio.open_settings());
    let typed = other.path().to_string_lossy().into_owned();
    desk.studio
        .type_setting(crate::studio::settings::Field::Project, typed);
    drop(desk.studio.submit_settings());
    drop(desk.studio.settings_checked(desk.studio.checks, Ok(None)));
    assert_eq!(desk.studio.prefs.project, held);
    assert!(desk.studio.files.dialog.is_some());
    desk.studio.files.dialog = None;

    drop(desk.studio.close_project());
    assert_eq!(desk.studio.prefs.project, held);
    assert_eq!(desk.studio.status, crate::studio::settings::HELD);

    assert!(desk.studio.answered_write(1).is_some());
    drop(desk.studio.close_project());
    assert_eq!(desk.studio.prefs.project, None);
    Ok(())
}
