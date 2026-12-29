//! What stands between a request and the project: whose documents it is made
//! of, its project file, and the grant, asked again by every later step.

use super::{Outcome, pretend_engine, studio};
use crate::storage::tests::Scratch;
use crate::studio::build::project::Folder;
use crate::studio::build::publish::{Assets, Outcome as Published, Publication};
use crate::studio::build::tools::Kit;
use crate::studio::build::worker::{Committal, Installation};
use crate::studio::build::{Destination, Library, Product, Settings};
use crate::studio::reference::tests::shared;
use crate::studio::run::project::Game;
use crate::studio::trust::{SAFE_MODE, kept};
use crate::studio::workspace::Binding;
use crate::studio::{Studio, build::request::Source};
use builder::{CommitGate, Generation, Profile, Store};
use compiler::{Fnv, Generated};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

const BARE: &str = "frameworks-project 1\n";

/// A folder with engine settings and a project file that names no document.
fn game(at: PathBuf) -> Result<PathBuf, &'static str> {
    fs::create_dir_all(&at).map_err(|_| "no folder")?;
    fs::write(at.join("project.godot"), "config_version=5\n").map_err(|_| "no settings")?;
    fs::write(at.join("project.fwks"), BARE).map_err(|_| "no project file")?;
    Ok(at)
}

/// Save the document in front in the project at `folder`, and give the folder
/// its project file.
pub(in crate::studio) fn housed(studio: &mut Studio, folder: &Path) -> Outcome {
    fs::write(folder.join("project.fwks"), BARE).map_err(|_| "no project file")?;
    let held = studio.workspace.document().ok_or("no document")?;
    let key = held.key();
    let data = held.authoring().snapshot().map_err(|_| "no snapshot")?;
    let text = visual::document::encode(&data).map_err(|_| "it did not encode")?;
    let file = folder.join("main.fwdoc");
    fs::write(&file, text).map_err(|_| "not saved")?;
    let loaded = crate::storage::load(&crate::storage::Disk, &file);
    let loaded = loaded.map_err(|_| "not read back")?;
    let binding = Binding {
        path: loaded.path,
        base: loaded.base,
    };
    let replaced = studio.workspace.replace(key, &loaded.document, binding);
    replaced.map_err(|_| "not bound")
}

fn hex(value: u64) -> String {
    let digits = (0..16u32).rev();
    let digits = digits.filter_map(|at| char::from_digit(((value >> (at * 4)) & 0xf) as u32, 16));
    digits.collect()
}

fn summed(bytes: &[u8]) -> String {
    let mut sum = Fnv::new();
    sum.feed(bytes);
    hex(sum.finish())
}

/// The active generation of a store written by hand. Its library is not one:
/// only what refuses before loading it may be asked about it.
pub(in crate::studio) fn generation(store: &Path) -> Result<Generation, &'static str> {
    let folder = store.join("generations").join("1");
    fs::create_dir_all(&folder).map_err(|_| "no store")?;
    let library: &[u8] = b"not a library";
    let identity = hex(1);
    let size = library.len().to_string();
    let body = [
        "frameworks-generation 2\nnumber 1\nidentity ",
        &identity,
        "\nengine ",
        &identity,
        "\napi ",
        &identity,
        "\nprofile release\ntarget x86_64-pc-windows-msvc\nlibrary ",
        &size,
        " ",
        &summed(library),
        " frameworks_game_1.dll\n",
    ]
    .concat();
    let manifest = [&body, "end ", &summed(body.as_bytes()), "\n"].concat();
    let fields = [
        "active-v1 1 1 ",
        &identity,
        " ",
        &summed(manifest.as_bytes()),
    ]
    .concat();
    let receipt = [&fields, " ", &summed(fields.as_bytes()), "\n"].concat();
    let write = |file: PathBuf, held: &[u8]| fs::write(file, held).map_err(|_| "not written");
    write(folder.join("frameworks_game_1.dll"), library)?;
    write(folder.join("manifest"), manifest.as_bytes())?;
    write(store.join("active.0"), receipt.as_bytes())?;
    let active = Store::open(store).and_then(|store| store.active());
    active
        .map_err(|_| "the store was not read")?
        .ok_or("no generation")
}

/// What a native build asked now comes to, as the lines of its worker.
fn said(desk: &mut Studio) -> Result<Vec<String>, &'static str> {
    let work = desk.admit(true).ok_or("no request was taken")?;
    let token = work.token();
    let finished = work.run();
    let lines = finished
        .lines
        .iter()
        .map(|line| line.text.clone())
        .collect();
    drop(desk.conclude(token, finished));
    Ok(lines)
}

fn compiled(desk: &mut Studio) -> Result<(Arc<Generated>, Source), &'static str> {
    let work = desk.admit(false).ok_or("no request was taken")?;
    let token = work.token();
    let finished = work.run();
    let generated = finished.generated.clone().ok_or("not compiled")?;
    // Taken up, so that another request is taken after it.
    drop(desk.conclude(token, finished));
    let source = desk.workspace.source(None).ok_or("no source")?;
    Ok((generated, source))
}

/// Give the project at `game`, the one in use, a current build that has tools,
/// as a preview asks for. Its library is not one.
pub(in crate::studio) fn tooled(
    desk: &mut Studio,
    game: &Path,
    store: &Path,
) -> Result<u64, &'static str> {
    desk.workspace.create().map_err(|_| "no document")?;
    housed(desk, game)?;
    let (generated, source) = compiled(desk)?;
    let generation = generation(store)?;
    let number = generation.number();
    let sandbox = Game::Sandbox(store.join("sandbox"));
    desk.build.product = Some(Product {
        source,
        settings: Settings {
            profile: desk.build.profile,
            engine: store.join("engine.exe"),
            destination: Destination::Run(sandbox),
            chosen: (
                desk.prefs.engine.clone(),
                desk.project_path().map(Path::to_path_buf),
            ),
        },
        generation: generation.clone(),
        crate_dir: store.join("crate"),
        generated: Arc::clone(&generated),
        tools: Kit::Built(Box::new(generation), generated),
        documents: Default::default(),
    });
    Ok(number)
}

#[test]
fn only_the_documents_of_the_project_reach_it_and_only_with_its_project_file() -> Outcome {
    let scratch = Scratch::new().map_err(|_| "no folder")?;
    let game = game(scratch.file("game"))?;
    let mut desk = studio()?;
    desk.build.store = Some(scratch.file("build"));
    pretend_engine(&mut desk, "destined")?;
    desk.reference.know(shared().map_err(|_| "no catalog")?);
    // With no project the build stays in a folder of the editor's own.
    let work = desk.admit(true).ok_or("no request was taken")?;
    assert!(work.destined.is_none());
    drop(desk.conclude(work.token(), super::Finished::default()));
    desk.choose_project(Some(game.clone()));
    desk.allow_project()?;
    // A preview runs apart from the project.
    desk.run.preview_waiting("Nothing");
    let work = desk.admit(true).ok_or("no request was taken")?;
    assert!(work.destined.is_none());
    drop(desk.conclude(work.token(), super::Finished::default()));
    desk.run.give_up();

    // A tab of elsewhere installs nothing into the project.
    assert_eq!(said(&mut desk)?, ["Select a document from this project"]);
    housed(&mut desk, &game)?;
    let file = game.join("project.fwks");
    fs::write(&file, "not a project file").map_err(|_| "not written")?;
    let header = crate::storage::manifest::Problem::Header.message();
    assert_eq!(said(&mut desk)?, [header]);
    fs::remove_file(file).map_err(|_| "not removed")?;
    let none = "The folder does not hold exactly one ordinary project file.";
    assert_eq!(said(&mut desk)?, [none]);
    assert!(!game.join("frameworks_generated").exists());
    Ok(())
}

#[test]
fn activation_and_installation_ask_the_grant_again() -> Outcome {
    let scratch = Scratch::new().map_err(|_| "no folder")?;
    let game = game(scratch.file("game"))?;
    let store = scratch.file("store");
    let mut desk = studio()?;
    desk.choose_project(Some(game));
    desk.allow_project()?;
    let (generated, source) = compiled(&mut desk)?;
    let generation = generation(&store)?;
    let warrant = desk.admitted().ok_or("not allowed")?;
    let file = desk.preferences.clone().ok_or("no preferences")?;
    fs::remove_file(file).map_err(|_| "not removed")?;

    let committal = Committal {
        token: 1,
        root: store,
        engine: scratch.file("engine.exe"),
        generation: generation.clone(),
        source,
        open: Vec::new(),
        warrant: Some(warrant.clone()),
        cancel: Arc::default(),
        gate: Arc::new(CommitGate::default()),
    };
    assert_eq!(committal.run().err().as_deref(), Some(SAFE_MODE));
    let sandbox = scratch.file("sandbox");
    let installation = Installation {
        token: 1,
        game: Game::Sandbox(sandbox.clone()),
        generation,
        generated,
        state: scratch.file("state"),
        allowed: None,
        assets: Default::default(),
        warrant: Some(warrant),
    };
    assert_eq!(installation.run().err().as_deref(), Some(SAFE_MODE));
    assert!(!sandbox.exists());
    Ok(())
}

/// Offer to launch a library that was installed for `destination`.
fn launched(desk: &mut Studio, scratch: &Scratch, destination: Game) -> Outcome {
    let (generated, source) = compiled(desk)?;
    let generation = generation(&scratch.file("store"))?;
    let sandbox = scratch.file("sandbox");
    builder::sandbox(&sandbox, &[]).map_err(|_| "no sandbox")?;
    let installed = builder::install_for_run(&generation, &sandbox, None, &generated.contract);
    let installed = installed.map_err(|_| "not installed")?;
    let library = Library {
        installed,
        scratch: None,
        _built: generation.clone(),
    };
    desk.build.product = Some(Product {
        source,
        settings: Settings {
            profile: Profile::Release,
            engine: scratch.file("engine.exe"),
            destination: Destination::Run(destination),
            chosen: (None, None),
        },
        generation,
        crate_dir: scratch.file("crate"),
        generated,
        tools: Kit::None,
        documents: Default::default(),
    });
    drop(desk.launch_run(Arc::new(library)));
    Ok(())
}

/// A later build replaces the product and prunes the store: what a game runs
/// from has to stay held by the game itself.
#[test]
fn an_installed_library_keeps_its_generation_from_being_pruned() -> Outcome {
    let scratch = Scratch::new().map_err(|_| "no folder")?;
    let mut desk = studio()?;
    let (generated, _) = compiled(&mut desk)?;
    let generation = generation(&scratch.file("store"))?;
    let built = generation.library().to_path_buf();
    let publication = Publication {
        game: &Game::Sandbox(scratch.file("sandbox")),
        generation: &generation,
        contract: &generated.contract,
        state: &scratch.file("state"),
        allowed: None,
        assets: &Assets::default(),
        cancel: &AtomicBool::new(false),
    };
    let published = publication.run().map_err(|_| "not installed")?;
    let Published::Ready(library, _) = published else {
        return Err("it asks before installing");
    };
    drop(generation);
    assert!(fs::remove_file(&built).is_err(), "nothing holds the store");
    drop(library);
    fs::remove_file(&built).map_err(|_| "the store is still held")?;
    Ok(())
}

#[test]
fn a_game_is_not_launched_without_the_grant_of_its_own_project() -> Outcome {
    let scratch = Scratch::new().map_err(|_| "no folder")?;
    let [own, other] = ["own", "other"].map(|name| game(scratch.file(name)));
    let other = builder::Project::capture(&other?).map_err(|_| "no project")?;
    let mut desk = studio()?;
    desk.build.store = Some(scratch.file("state").join("build"));
    desk.choose_project(Some(own?));
    desk.allow_project()?;
    let refused = |desk: &Studio| {
        let lines = desk.build.lines.iter().map(|line| line.text.as_str());
        lines.eq([SAFE_MODE]) && !desk.run.active()
    };
    // The session lost the grant after the installation.
    desk.withhold(true);
    launched(&mut desk, &scratch, Game::Sandbox(scratch.file("sandbox")))?;
    assert!(refused(&desk), "{}", desk.status);
    // What one project was allowed starts no other.
    desk.withhold(false);
    desk.build.lines.clear();
    launched(&mut desk, &scratch, Game::Own(other))?;
    assert!(refused(&desk), "{}", desk.status);
    Ok(())
}

#[test]
fn the_grant_is_of_the_folder_and_not_of_the_name_of_its_project_file() -> Outcome {
    let scratch = Scratch::new().map_err(|_| "no folder")?;
    let root = game(scratch.file("game"))?;
    let mut desk = studio()?;
    desk.choose_project(Some(root.clone()));
    desk.allow_project()?;
    let warrant = desk.admitted().ok_or("not allowed")?;
    let renamed = fs::rename(root.join("project.fwks"), root.join("Other.fwks"));
    renamed.map_err(|_| "not renamed")?;
    assert!(warrant.check().is_ok() && desk.stranger().is_none());

    let moved = scratch.file("moved");
    fs::rename(&root, &moved).map_err(|_| "not moved")?;
    assert!(!kept(desk.preferences.as_deref(), &moved));
    desk.choose_project(Some(moved.clone()));
    let folder = Folder::of(&moved).ok_or("no folder")?;
    assert_eq!(desk.stranger().as_deref(), Some(folder.path()));
    assert!(desk.admitted().is_none());
    Ok(())
}
