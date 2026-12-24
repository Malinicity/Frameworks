//! A scene that uses what a new library calls another way.

use super::{Outcome, housed, remove, settle, studio};
use crate::studio::build::release::{Consent, Making, listed};
use crate::studio::build::{Msg, Next};
use crate::studio::declare::{Act, Change, NewSymbol, Part};
use crate::studio::files::{Action, Dialog};
use crate::studio::{Message, Studio};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

const PROJECT: &str = "config_version=5\n\n[application]\nrun/main_scene=\"res://main.tscn\"\n";

fn declare(desk: &mut Studio, act: Act) {
    drop(desk.update(Message::Declare(act)));
}

fn named(desk: &mut Studio, name: &str) {
    declare(desk, Act::Name(name.into()));
    declare(desk, Act::CommitName);
}

/// Build what stands and hand the library to the project, up to the answer of
/// the installer.
fn publish(desk: &mut Studio) -> Result<(u64, Next), &'static str> {
    desk.run.start_waiting();
    let work = desk.admit(true).ok_or("no request was taken")?;
    let token = work.token();
    let Next::Commit(committal) = settle(desk, work) else {
        return Err("the build was not accepted");
    };
    let activated = committal.run();
    let Next::Install(installation) = desk.committed(token, activated) else {
        return Err("not installing");
    };
    let installed = installation.run();
    Ok((token, desk.installed(token, installed)))
}

#[test]
fn a_renamed_property_is_followed_into_the_scenes_or_nothing_changes() -> Outcome {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/editor-migration");
    let root = std::path::absolute(root).map_err(|_| "no state folder")?;
    remove(&root.join("game"))?;
    remove(&root.join("migrations"))?;
    let game = root.join("game");
    std::fs::create_dir_all(&game).map_err(|_| "no project")?;
    let write = |name: &str, text: &str| {
        std::fs::write(game.join(name), text).map_err(|_| "the project could not be written")
    };
    let read = || std::fs::read_to_string(game.join("main.tscn")).map_err(|_| "no scene");
    write("project.godot", PROJECT)?;

    let mut desk = studio()?;
    desk.build.store = Some(root.join("build"));
    desk.choose_project(Some(game.clone()));
    desk.allow_project()?;
    housed(&mut desk, &game)?;
    declare(&mut desk, Act::Create(NewSymbol::Class));
    named(&mut desk, "Hero");
    let hero = desk.declarations.selected().ok_or("no class")?;
    declare(&mut desk, Act::Create(NewSymbol::ClassMember(hero)));
    named(&mut desk, "speed");
    let speed = desk.declarations.selected().ok_or("no property")?;
    declare(&mut desk, Act::Export(Change::Shown(true)));
    let (_, next) = publish(&mut desk)?;
    assert!(matches!(next, Next::Launch(_)), "{}", desk.status);
    drop(next);

    let scene = "[gd_scene format=3]\n\n[node name=\"Main\" type=\"Hero\"]\nspeed = 42\n";
    write("main.tscn", scene)?;
    declare(&mut desk, Act::Select(speed));
    declare(
        &mut desk,
        Act::Export(Change::Typed(Part::Name, "pace".into())),
    );
    declare(&mut desk, Act::Export(Change::Commit(Part::Name)));
    let (token, next) = publish(&mut desk)?;
    assert!(matches!(next, Next::Nothing), "{}", desk.status);
    let Some(Dialog::Migrate(made)) = &desk.files.dialog else {
        return Err("the author was not asked");
    };
    assert_eq!(made.uses.len(), 1);
    assert_eq!(read()?, scene);

    // The author says no: the scene and the library stay as they were.
    drop(desk.update(Message::File(Action::Cancel)));
    assert!(desk.files.dialog.is_none());
    assert_eq!(desk.build_label(), "Built · not installed");
    assert!(!desk.build.building());
    let old = builder::published(&game).map_err(|_| "no contract")?;
    let old = old.ok_or("the library does not say what it offers")?;
    assert!(old.text().contains("speed"));

    // The author says yes, but Godot changed the scene meanwhile: asked again.
    let (_, next) = publish(&mut desk)?;
    assert!(matches!(next, Next::Nothing) && token > 0);
    let touched = scene.replace("42", "43");
    write("main.tscn", &touched)?;
    let token = desk.build.job.as_ref().ok_or("no job")?.request.token;
    let Next::Install(installation) = desk.migrate(true) else {
        return Err("the answer did not go on");
    };
    let answer = installation.run();
    assert!(matches!(desk.installed(token, answer), Next::Nothing));
    let Next::Install(installation) = desk.migrate(true) else {
        return Err("the second answer did not go on");
    };
    let answer = installation.run();
    assert!(matches!(desk.installed(token, answer), Next::Launch(_)));
    assert_eq!(read()?, touched.replace("speed", "pace"));
    let now = builder::published(&game).map_err(|_| "no contract")?;
    assert!(now.ok_or("no contract")?.text().contains("pace"));
    let records = std::fs::read_dir(root.join("migrations")).map_err(|_| "no record")?;
    let mut records = records.filter_map(|held| Some(held.ok()?.path()));
    assert!(records.all(|held| held.join("done").exists() && held.join("0").exists()));
    drop(desk.update(Message::Build(Msg::Cancel)));
    Ok(())
}

#[test]
fn files_changed_for_a_library_that_never_came_are_put_back() -> Outcome {
    use crate::storage::migration;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/editor-migration-undo");
    let root = std::path::absolute(root).map_err(|_| "no state folder")?;
    remove(&root)?;
    let [records, journals, game] = ["migrations", "journals", "game"].map(|name| root.join(name));
    for folder in [&journals, &game] {
        std::fs::create_dir_all(folder).map_err(|_| "no folder")?;
    }
    let path = game.join("a.tscn");
    let edit = builder::Edit {
        path: path.clone(),
        before: "[gd_scene format=3]\n[node name=\"A\" type=\"Old\"]\n".into(),
        after: "[gd_scene format=3]\n[node name=\"A\" type=\"New\"]\n".into(),
    };
    std::fs::write(&path, &edit.before).map_err(|_| "no scene")?;
    let edits = [edit];
    migration::keep(&records, &game, 7, &edits).map_err(|error| error.message())?;
    migration::change(&journals, &edits).map_err(|_| "not changed")?;
    let read = || std::fs::read_to_string(&path).map_err(|_| "no scene");
    let [edit] = &edits;
    assert_eq!(read()?, edit.after);
    // The editor stopped here. What it left says which files were changed.
    let open = migration::pending(&records, &game);
    let [held] = open.as_slice() else {
        return Err("another number of records");
    };
    assert_eq!(held.target, 7);
    held.undo(&journals).map_err(|_| "not undone")?;
    assert_eq!(read()?, edit.before);
    assert!(migration::pending(&records, &game).is_empty());
    Ok(())
}

#[test]
fn without_a_window_the_scenes_change_only_when_the_command_says_so() -> Outcome {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/editor-migration-headless");
    let root = std::path::absolute(root).map_err(|_| "no state folder")?;
    remove(&root)?;
    let game = root.join("game");
    std::fs::create_dir_all(&game).map_err(|_| "no project")?;
    let write = |name: &str, text: &str| {
        std::fs::write(game.join(name), text).map_err(|_| "the project could not be written")
    };
    let read = || std::fs::read_to_string(game.join("main.tscn")).map_err(|_| "no scene");
    write("project.godot", PROJECT)?;

    let mut desk = studio()?;
    declare(&mut desk, Act::Create(NewSymbol::Class));
    named(&mut desk, "Hero");
    let hero = desk.declarations.selected().ok_or("no class")?;
    declare(&mut desk, Act::Create(NewSymbol::ClassMember(hero)));
    named(&mut desk, "speed");
    let speed = desk.declarations.selected().ok_or("no property")?;
    declare(&mut desk, Act::Export(Change::Shown(true)));
    // What a command line builds is what the files of the project say.
    let save = |desk: &Studio| {
        let held = desk.workspace.document().ok_or("no document")?;
        let data = held.authoring().snapshot().map_err(|_| "no snapshot")?;
        let text = visual::document::encode(&data).map_err(|_| "it did not encode")?;
        write("game.fwdoc", &text)
    };
    let engine = crate::studio::run::project::engine(None).map_err(|_| "no engine")?;
    let making = |consent| Making {
        state: root.join("state"),
        project: game.clone(),
        engine: engine.clone(),
        profile: builder::Profile::Debug,
        consent,
        warrant: None,
    };
    let cancel = Arc::new(AtomicBool::new(false));
    save(&desk)?;
    making(Consent::Unasked)
        .run(&cancel)
        .map_err(|_| "the first build failed")?;

    let scene = "[gd_scene format=3]\n\n[node name=\"Main\" type=\"Hero\"]\nspeed = 42\n";
    write("main.tscn", scene)?;
    declare(&mut desk, Act::Select(speed));
    let pace = Change::Typed(Part::Name, "pace".into());
    declare(&mut desk, Act::Export(pace));
    declare(&mut desk, Act::Export(Change::Commit(Part::Name)));
    save(&desk)?;

    let refused = making(Consent::Unasked).run(&cancel).map(drop).err();
    let refused = refused.ok_or("the scene was changed without being asked")?;
    assert!(refused.contains("--accept-changes"), "{refused}");
    assert!(refused.contains("main.tscn"), "{refused}");
    assert_eq!(read()?, scene);

    let stale = Consent::Listed(String::from("0"));
    assert!(making(stale).run(&cancel).is_err());
    assert_eq!(read()?, scene);
    let seen = listed(&refused).ok_or("no digest")?.to_owned();
    let made = making(Consent::Listed(seen)).run(&cancel);
    let made = made.map_err(|_| "the accepted build failed")?;
    assert_eq!(read()?, scene.replace("speed", "pace"));
    let changed = made.notes.iter().any(|line| line.contains("main.tscn"));
    assert!(changed, "{:?}", made.notes);
    Ok(())
}
