use super::super::Msg;
use super::{Answer, FAILED, IMPORTED, Look, Refused};
use crate::storage::tests::Scratch;
use crate::studio::resource_tools::compose::Listing;
use crate::studio::{Message, Studio};
use std::error::Error;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;

type Outcome = Result<(), Box<dyn Error>>;

struct Desk {
    studio: Studio,
    scratch: Scratch,
}

impl Desk {
    /// A project that may not run yet, with an engine that runs nothing and a
    /// folder of state.
    fn new() -> Result<Self, Box<dyn Error>> {
        let scratch = Scratch::new()?;
        fs::write(scratch.file("project.godot"), "config_version=5\n")?;
        let engine = scratch.file("engine");
        fs::write(&engine, "not a program")?;
        let mut studio = Studio::new().map_err(|error| error.message())?;
        studio.choose_project(Some(scratch.path().to_path_buf()));
        studio.build.store = Some(scratch.file("state").join("builds"));
        studio.prefs.engine = Some(engine);
        Ok(Self { studio, scratch })
    }

    fn trusted() -> Result<Self, Box<dyn Error>> {
        let mut desk = Self::new()?;
        desk.studio.allow_project()?;
        Ok(desk)
    }

    fn project(&self) -> Result<PathBuf, &'static str> {
        let folder = self.studio.project_folder().ok_or("no project")?;
        Ok(folder.path().to_path_buf())
    }

    fn look(&mut self) {
        drop(self.studio.take_in());
    }

    fn looking(&self) -> bool {
        self.studio.intake.looking.is_some()
    }

    fn stopped(&self) -> bool {
        let cancel = self.studio.intake.looking.as_deref();
        cancel.is_some_and(|cancel| cancel.load(Ordering::Acquire))
    }

    fn answer(&mut self, project: PathBuf, answer: Answer) {
        let answered = Message::Assets(Msg::Arrived(project, answer));
        drop(self.studio.update(answered));
    }
}

/// A look that listed nothing, having imported or not.
fn found(imported: bool) -> Answer {
    let files = Arc::new(Listing::default());
    Ok(Look { imported, files })
}

#[test]
fn a_project_that_may_not_run_is_never_imported() -> Outcome {
    let mut desk = Desk::new()?;
    desk.look();
    assert!(!desk.looking());
    desk.studio.allow_project()?;
    desk.look();
    assert!(desk.looking());
    Ok(())
}

#[test]
fn a_look_asked_for_meanwhile_is_taken_after_the_one_in_progress() -> Outcome {
    let mut desk = Desk::trusted()?;
    desk.look();
    desk.look();
    desk.answer(desk.project()?, found(false));
    assert!(desk.looking());
    desk.answer(desk.project()?, found(false));
    assert!(!desk.looking());
    Ok(())
}

#[test]
fn what_a_look_did_is_said_and_one_that_found_nothing_is_silent() -> Outcome {
    let mut desk = Desk::trusted()?;
    let project = desk.project()?;
    let before = desk.studio.status;
    desk.answer(project.clone(), found(false));
    assert_eq!(desk.studio.status, before);

    desk.studio.note_import(&project, false);
    desk.answer(project.clone(), found(true));
    assert_eq!(desk.studio.status, IMPORTED);
    assert!(!desk.studio.import_pending());

    let refused = Refused::from(String::from("a picture is broken"));
    desk.answer(project, Err(refused));
    assert_eq!(desk.studio.status, FAILED);
    let mut lines = desk.studio.build.lines.iter();
    assert!(lines.any(|line| line.text.contains("a picture is broken")));
    Ok(())
}

#[test]
fn a_change_of_project_or_safe_mode_stops_the_look_and_ignores_its_answer() -> Outcome {
    let mut desk = Desk::trusted()?;
    let project = desk.project()?;
    desk.look();
    desk.studio.withhold(true);
    assert!(desk.stopped());

    desk.answer(project.clone(), found(false));
    desk.studio.withhold(false);
    desk.look();
    let other = desk.scratch.file("other");
    fs::create_dir(&other)?;
    fs::write(other.join("project.godot"), "config_version=5\n")?;
    desk.studio.choose_project(Some(other));
    assert!(desk.stopped());

    let before = desk.studio.status;
    desk.answer(project.clone(), found(true));
    assert_eq!(desk.studio.status, before);
    assert!(!desk.looking());
    Ok(())
}

/// Against the engine: what was copied into the project is imported and listed,
/// and an import that failed is not asked for again until a file changes.
mod with_engine {
    use super::super::{Answer, import_arrived};
    use super::{Outcome, PathBuf, Scratch, fs};
    use std::sync::atomic::AtomicBool;

    const DOT: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"4\" height=\"4\"><rect width=\"4\" height=\"4\"/></svg>\n";

    fn listed(answer: Answer) -> Result<Vec<String>, String> {
        let look = answer.map_err(|refused| refused.why)?;
        let files = look.files.resources.iter();
        Ok(files.map(|(path, _class)| path.clone()).collect())
    }

    #[test]
    fn what_was_copied_into_a_project_is_imported_and_listed() -> Outcome {
        let scratch = Scratch::new()?;
        fs::write(scratch.file("project.godot"), "config_version=5\n")?;
        fs::write(scratch.file("first.svg"), DOT)?;
        let engine = PathBuf::from(std::env::var("GDRUST_GODOT_BIN")?);
        let state = scratch.file("state");
        let cancel = AtomicBool::new(false);
        let places = (state.as_path(), engine.as_path(), scratch.path());
        let look = |failed| import_arrived(None, places, failed, &cancel);

        assert_eq!(listed(look(None))?, ["res://first.svg"]);
        fs::write(scratch.file("second.svg"), DOT)?;
        let both = ["res://first.svg", "res://second.svg"];
        assert_eq!(listed(look(None))?, both);
        // A file deleted outside Godot leaves the list, though nothing is imported.
        fs::remove_file(scratch.file("second.svg"))?;
        assert_eq!(listed(look(None))?, ["res://first.svg"]);
        fs::write(scratch.file("second.svg"), DOT)?;
        assert_eq!(listed(look(None))?, both);

        // A hidden file is one Godot skips: it is neither imported nor awaited.
        fs::write(scratch.file(".hidden.svg"), DOT)?;
        assert!(!look(None).map_err(|refused| refused.why)?.imported);
        assert!(!scratch.file(".hidden.svg.import").exists());

        fs::write(scratch.file("broken.png"), "not a picture")?;
        let refused = look(None).err().ok_or("a broken picture was taken")?;
        assert!(refused.why.contains("broken.png"), "{}", refused.why);
        // Asked with what already failed, nothing is imported again.
        let again = look(refused.mark.as_ref()).map_err(|refused| refused.why)?;
        assert!(!again.imported);
        fs::remove_file(scratch.file("broken.png"))?;
        assert_eq!(listed(look(refused.mark.as_ref()))?, both);
        Ok(())
    }
}
