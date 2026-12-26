use super::Folder;
use crate::storage::manifest;
use crate::storage::tests::Scratch;
use crate::studio::build::{Level, Msg, Next};
use crate::studio::declare::{Act, NewSymbol};
use crate::studio::{Message, Studio};
use std::error::Error;
use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use visual::authoring::{Authoring, Refactor};
use visual::document::{DocumentId, encode};
use visual::semantic::Settings;

type Outcome = Result<(), Box<dyn Error>>;

/// A document with one free function, shown by the class `library`.
fn part(id: u128, library: &str) -> Result<Authoring, &'static str> {
    let mut authoring = Authoring::new(DocumentId::new(id), []).map_err(|error| error.message())?;
    let settings = Settings {
        library: Some(library.into()),
        ..Settings::default()
    };
    for refactor in [Refactor::CreateFunction, Refactor::Configure(settings)] {
        let plan = authoring.plan(&refactor).map_err(|error| error.message())?;
        authoring.commit(plan).map_err(|error| error.message())?;
    }
    Ok(authoring)
}

fn save(authoring: &Authoring, path: &Path) -> Outcome {
    let data = authoring.snapshot().map_err(|error| error.message())?;
    fs::write(
        path,
        encode(&data).map_err(|error| error.problem.message())?,
    )?;
    Ok(())
}

fn open(studio: &mut Studio, path: &Path) -> Outcome {
    let loaded = crate::storage::load(&crate::storage::Disk, path);
    let loaded = loaded.map_err(|error| error.message())?;
    let binding = crate::studio::workspace::Binding {
        path: loaded.path,
        base: loaded.base,
    };
    let name = String::from("open");
    let adopted = studio
        .workspace
        .adopt(&loaded.document, name, Some(binding));
    adopted.map_err(|error| error.message())?;
    Ok(())
}

#[test]
fn the_documents_of_a_project_are_those_the_engine_would_see() -> Outcome {
    let held = Scratch::new()?;
    for folder in ["deep/er", "other", ".hidden", "frameworks_generated"] {
        fs::create_dir_all(held.path().join(folder))?;
    }
    fs::write(held.file("other/.gdignore"), "")?;
    for name in [
        "b.fwdoc",
        "deep/er/a.FWDOC",
        "deep/notes.txt",
        "other/c.fwdoc",
        ".hidden/d.fwdoc",
        "frameworks_generated/e.fwdoc",
    ] {
        fs::write(held.file(name), "")?;
    }
    let folder = Folder::of(held.path()).ok_or("no folder")?;
    let files = folder.files(&AtomicBool::new(false))?;
    let names = files.iter().filter_map(|path| path.file_name());
    let names: Vec<_> = names.map(|name| name.to_string_lossy()).collect();
    assert_eq!(names, ["b.fwdoc", "a.FWDOC"]);
    assert!(files.iter().all(|path| folder.admits(path)));
    let resolved = crate::storage::resolve(&held.file("other/c.fwdoc"));
    let ignored = resolved.map_err(|error| error.message())?;
    assert!(folder.holds(&ignored) && !folder.admits(&ignored));
    let outside = held.path().parent().ok_or("no parent")?;
    assert!(!folder.holds(outside));
    let other_case = files.first().ok_or("no file")?.to_string_lossy();
    assert!(!folder.admits(Path::new(&other_case.to_uppercase())));
    assert!(folder.files(&AtomicBool::new(true)).is_err());
    Ok(())
}

/// A project of three documents with the first one open.
fn project(held: &Scratch) -> Result<Studio, Box<dyn Error>> {
    for (id, name) in [(1, "First"), (2, "Second"), (3, "Third")] {
        let file = held.file(&[name, ".fwdoc"].concat());
        save(&part(id, name)?, &file)?;
    }
    let mut studio = Studio::new().map_err(|error| error.message())?;
    open(&mut studio, &held.file("First.fwdoc"))?;
    studio.choose_project(Some(held.path().to_path_buf()));
    Ok(studio)
}

/// Compile the front document and take the answer.
fn compiled(studio: &mut Studio) -> Result<Vec<u128>, Box<dyn Error>> {
    let work = studio.admit(false).ok_or("nothing to do")?;
    let token = work.token();
    assert!(matches!(studio.conclude(token, work.run()), Next::Nothing));
    let generated = studio.build.generated.as_ref();
    Ok(generated
        .map(|held| held.documents.clone())
        .ok_or_else(|| {
            let lines = studio.build.lines.iter().map(|line| line.text.as_str());
            lines.collect::<Vec<_>>().join("\n")
        })?)
}

#[test]
fn every_document_of_the_project_is_built_with_only_one_open() -> Outcome {
    let held = Scratch::new()?;
    let mut studio = project(&held)?;
    assert_eq!(compiled(&mut studio)?, [1, 2, 3]);
    assert_eq!(studio.build_label(), "Compiled");

    // Another document of the project in front asks for the same program.
    open(&mut studio, &held.file("Second.fwdoc"))?;
    assert_eq!(studio.build_label(), "Compiled");
    drop(studio.update(Message::Declare(Act::Create(NewSymbol::Function))));
    assert_eq!(
        studio.build_label(),
        "Stale",
        "its session wins over its file"
    );
    Ok(())
}

#[test]
fn a_file_changed_during_a_build_is_noticed_before_it_is_published() -> Outcome {
    let held = Scratch::new()?;
    let mut studio = project(&held)?;
    compiled(&mut studio)?;
    let source = studio.build.compiled.clone().ok_or("nothing compiled")?;
    let folder = source.folder().ok_or("not a project")?.clone();
    let open = [crate::storage::resolve(&held.file("First.fwdoc")).map_err(|e| e.message())?];
    let never = AtomicBool::new(false);
    assert!(folder.unchanged(&open, source.closed(), &never)?);
    save(&part(2, "Changed")?, &held.file("Second.fwdoc"))?;
    assert!(!folder.unchanged(&open, source.closed(), &never)?);
    save(&part(2, "Second")?, &held.file("Second.fwdoc"))?;
    assert!(folder.unchanged(&open, source.closed(), &never)?);
    save(&part(4, "Fourth")?, &held.file("Fourth.fwdoc"))?;
    assert!(!folder.unchanged(&open, source.closed(), &never)?);
    Ok(())
}

/// The project file says only which document opens: naming another one leaves
/// the program, every class of it and the start of the game as they were.
#[test]
fn another_startup_document_leaves_the_program_and_the_start_of_the_game() -> Outcome {
    let held = Scratch::new()?;
    let settings = "config_version=5\n\n[application]\nrun/main_scene=\"res://main.tscn\"\n";
    fs::write(held.file("project.godot"), settings)?;
    let start = |entry: &str| -> Outcome {
        let bytes = manifest::encode(Some(Path::new(entry))).map_err(|why| why.message())?;
        fs::write(held.file("game.fwks"), bytes)?;
        Ok(())
    };
    start("Second.fwdoc")?;
    let mut studio = project(&held)?;
    assert_eq!(compiled(&mut studio)?, [1, 2, 3]);
    let made = studio.build.generated.clone().ok_or("nothing made")?;
    for class in ["First", "Second", "Third"] {
        assert!(
            made.files.iter().any(|file| file.text.contains(class)),
            "{class}"
        );
    }
    let source = studio.build.compiled.clone().ok_or("nothing compiled")?;
    let folder = source.folder().ok_or("not a project")?.clone();
    let open = [crate::storage::resolve(&held.file("First.fwdoc")).map_err(|e| e.message())?];

    start("Third.fwdoc")?;
    assert_eq!(studio.build_label(), "Compiled");
    assert!(folder.unchanged(&open, source.closed(), &AtomicBool::new(false))?);
    assert_eq!(compiled(&mut studio)?, [1, 2, 3]);
    let again = studio.build.generated.as_ref().ok_or("nothing made")?;
    assert_eq!(again.files, made.files);
    assert_eq!(fs::read_to_string(held.file("project.godot"))?, settings);
    Ok(())
}

#[test]
fn a_copy_of_a_document_stops_the_build_and_names_both_files() -> Outcome {
    let held = Scratch::new()?;
    let mut studio = project(&held)?;
    save(&part(3, "Copy")?, &held.file("Copy.fwdoc"))?;
    assert!(compiled(&mut studio).is_err());
    let line = studio.build.lines.first().ok_or("nothing was said")?;
    assert_eq!(line.level, Level::Error);
    assert!(
        line.text.contains("Copy.fwdoc") && line.text.contains("Third.fwdoc"),
        "{}",
        line.text
    );
    drop(studio.update(Message::Build(Msg::Cancel)));
    Ok(())
}

#[test]
fn a_document_saved_into_the_project_names_its_functions_after_its_file() -> Outcome {
    let held = Scratch::new()?;
    let mut studio = Studio::new().map_err(|error| error.message())?;
    studio.choose_project(Some(held.path().to_path_buf()));
    let path = crate::storage::resolve(&held.file("boss fight 2.fwdoc"));
    let path = path.map_err(|error| error.message())?;
    let outside = held.path().parent().ok_or("no parent")?.join("other.fwdoc");
    let settings = |studio: &Studio| {
        let authoring = studio.authoring();
        authoring.map(|held| held.symbols().settings.clone())
    };
    for (file, name) in [(&outside, None), (&path, Some("BossFight2"))] {
        studio.workspace.create().map_err(|error| error.message())?;
        let key = studio.workspace.active.document();
        studio.name_library(key, file);
        let library = settings(&studio).ok_or("no document")?.library;
        assert_eq!(library.as_deref(), name);
    }
    Ok(())
}

#[test]
fn tools_are_made_beside_the_game_and_never_in_it() -> Outcome {
    let held = Scratch::new()?;
    let mut studio = project(&held)?;
    let mut tool = part(2, "Second")?;
    let settings = Settings {
        tool: true,
        ..tool.symbols().settings.clone()
    };
    let plan = tool.plan(&Refactor::Configure(settings));
    let done = tool.commit(plan.map_err(|error| error.message())?);
    done.map_err(|error| error.message())?;
    save(&tool, &held.file("Second.fwdoc"))?;
    assert_eq!(compiled(&mut studio)?, [1, 3]);
    // In front of its own document, what is shown is the tool.
    open(&mut studio, &held.file("Second.fwdoc"))?;
    assert_eq!(compiled(&mut studio)?, [2]);
    // Alone it makes nothing a game could run.
    studio.choose_project(None);
    assert_eq!(compiled(&mut studio)?, [2]);
    assert!(
        studio
            .build
            .generated
            .as_ref()
            .is_some_and(|made| made.tools)
    );
    Ok(())
}
