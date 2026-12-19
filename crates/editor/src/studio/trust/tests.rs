use crate::studio::files::{Action, Dialog};
use crate::studio::{Message, Studio, build, reference, run};
use std::error::Error;
use std::path::PathBuf;

type Outcome = Result<(), Box<dyn Error>>;

/// An editor with a project of its own in a folder called `name`.
fn editor(name: &str) -> Result<(Studio, PathBuf), Box<dyn Error>> {
    let dir = std::env::temp_dir().join(["frameworks-trust-", name].concat());
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join("project.godot"), "config_version=5\n")?;
    let mut studio = Studio::new().map_err(|error| error.message())?;
    studio.workspace.create().map_err(|error| error.message())?;
    studio.prefs.project = Some(dir.clone());
    Ok((studio, dir))
}

const fn asks(studio: &Studio) -> bool {
    matches!(studio.files.dialog, Some(Dialog::Trust(_)))
}

#[test]
fn nothing_of_a_project_runs_before_its_author_allows_it() -> Outcome {
    let (mut studio, _) = editor("first")?;
    for message in [
        Message::Build(build::Msg::Build),
        Message::Run(run::Msg::Start),
        Message::Reference(reference::Msg::Sync),
    ] {
        drop(studio.update(message));
        assert!(asks(&studio), "{}", studio.status);
        drop(studio.update(Message::File(Action::Cancel)));
        assert!(!studio.build.building() && !studio.run.active());
        assert!(studio.stranger().is_some(), "cancelling allows nothing");
    }
    Ok(())
}

#[test]
fn a_project_is_asked_about_once_for_each_place_it_is_at() -> Outcome {
    let (mut studio, first) = editor("before")?;
    drop(studio.update(Message::Reference(reference::Msg::Sync)));
    drop(studio.update(Message::File(Action::Confirm)));
    assert!(studio.stranger().is_none());
    drop(studio.update(Message::Reference(reference::Msg::Sync)));
    assert!(!asks(&studio), "it was allowed");

    let (_, second) = editor("after")?;
    studio.prefs.project = Some(second);
    assert!(studio.stranger().is_some(), "it is somewhere else");
    studio.prefs.project = Some(first);
    assert!(studio.stranger().is_none());
    Ok(())
}

#[test]
fn a_document_that_only_compiles_asks_nothing() -> Outcome {
    let (mut studio, _) = editor("compile")?;
    drop(studio.update(Message::Build(build::Msg::Compile)));
    assert!(!asks(&studio));
    drop(studio.update(Message::Build(build::Msg::Cancel)));
    Ok(())
}
