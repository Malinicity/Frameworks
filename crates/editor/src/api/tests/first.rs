//! The first project: a session on a folder that holds none yet.

use super::super::access::{Permission, Permissions, Toolchain, Workspace};
use super::super::cli;
use super::super::contract::Verb;
use super::Outcome;
use crate::storage::tests::Scratch;
use builder::{Json, parse_json};
use std::error::Error;
use std::ffi::OsString;
use std::fs;
use visual::authoring::Authoring;
use visual::catalog::{Availability, Catalog, Entry, Form, Owner, READER, write};
use visual::document::decode;
use visual::semantic::{Holding, NativeSort, Receiver};

type Made<T> = Result<T, Box<dyn Error>>;

fn request(verb: &str, params: &str) -> String {
    [
        r#"{"version":1,"id":"f","verb":""#,
        verb,
        r#"","params":"#,
        params,
        "}",
    ]
    .concat()
}

/// What the command line answers on `folder`.
fn command(folder: &Scratch, request: &str) -> Made<String> {
    let words = [
        "--allow-create",
        "--allow-compile",
        "--allow-execute",
        "--project",
    ];
    let mut args: Vec<OsString> = words.iter().map(OsString::from).collect();
    args.push(folder.path().into());
    let (mut out, mut errors) = (Vec::new(), Vec::new());
    cli::serve(args, request.as_bytes(), &mut out, &mut errors);
    Ok(String::from_utf8(out)?)
}

fn class(name: &str, lineage: &[&str], members: Vec<Entry>) -> Owner {
    Owner {
        name: name.into(),
        sort: NativeSort::Class,
        holding: Holding::Identity,
        lineage: lineage.iter().map(|held| (*held).into()).collect(),
        required: Vec::new(),
        creatable: true,
        availability: Availability::Available,
        help: Box::default(),
        members,
    }
}

/// Keep a catalog of what a 2D controller extends and overrides.
fn stored(state: &Scratch) -> Outcome {
    let ready = Entry {
        name: "_ready".into(),
        revision: 1,
        form: Form::Method {
            receiver: Receiver::Instance,
            overridable: true,
            dynamic: false,
            reads: false,
            inputs: Vec::new(),
            output: None,
        },
        availability: Availability::Available,
        help: Box::default(),
    };
    let owners = Vec::from([
        class("Node", &[], Vec::from([ready])),
        class("Node2D", &["Node"], Vec::new()),
    ]);
    let catalog = Catalog::new("Godot Engine v4.8.stable", owners, Vec::new());
    let folder = state.file("build").join("catalog");
    fs::create_dir_all(&folder)?;
    let name = ["0a-0.5.6-", READER, ".fwcatalog"].concat();
    fs::write(folder.join(name), write(&catalog.ok_or("not well formed")?))?;
    Ok(())
}

/// The answer to `verb` of a session on `folder`, with `state` of the editor.
fn answered(folder: &Scratch, state: &Scratch, verb: Verb, params: &str) -> Made<Json> {
    let given = Permissions::of(&[Permission::Create]);
    let toolchain = Toolchain {
        state: Some(state.path().to_path_buf()),
        ..Toolchain::default()
    };
    let workspace = Workspace::open_for(folder.path(), given, Some(verb));
    let workspace = workspace.map_err(|why| why.message)?.with(toolchain);
    let response = super::super::answer(&workspace, request(verb.name(), params).as_bytes());
    let written = response.write(workspace.limits().response);
    Ok(parse_json(&written.text).ok_or("not JSON")?)
}

#[test]
fn a_folder_without_a_project_is_opened_to_make_the_first_one() -> Outcome {
    let folder = Scratch::new()?;
    let asked = request("create_project", r#"{"name":"First"}"#);
    let said = command(&folder, &asked)?;
    assert!(!said.contains("not_a_project"), "{said}");
    // Everything that works on a project still needs one.
    for (verb, params) in [("list_documents", "{}"), ("sync_catalog", "{}")] {
        let said = command(&folder, &request(verb, params))?;
        assert!(said.contains("not_a_project"), "{verb}: {said}");
    }
    Ok(())
}

#[test]
fn the_first_project_is_made_beside_what_the_folder_holds() -> Outcome {
    let folder = Scratch::new()?;
    let state = Scratch::new()?;
    stored(&state)?;
    let plan = folder.file("docs").join("plan.md");
    fs::create_dir_all(folder.file("docs"))?;
    fs::write(&plan, "the plan")?;

    let name = r#"{"name":"First"}"#;
    let made = answered(&folder, &state, Verb::CreateProject, name)?;
    let outcome = made.get("outcome").and_then(Json::text);
    assert_eq!(outcome, Some("done"), "{:?}", made.write());
    assert!(folder.file("First").join("project.godot").is_file());
    assert_eq!(fs::read_to_string(&plan)?, "the plan");

    // A folder with content is never written into.
    let taken = r#"{"name":"docs"}"#;
    let made = answered(&folder, &state, Verb::CreateProject, taken)?;
    let written = made.write().ok_or("not written")?;
    assert!(written.contains("already has content"), "{written}");
    assert!(!folder.file("docs").join("project.godot").exists());
    assert_eq!(fs::read_to_string(&plan)?, "the plan");
    Ok(())
}

#[test]
fn a_new_project_is_delivered_with_its_classes_and_compiles() -> Outcome {
    let folder = Scratch::new()?;
    let state = Scratch::new()?;
    stored(&state)?;
    answered(&folder, &state, Verb::CreateProject, r#"{"name":"First"}"#)?;
    let root = folder.file("First");

    // The functions of the startup document have their class before anything
    // configures it, named like the file.
    let held = fs::read_to_string(root.join("graphs").join("main.fwdoc"))?;
    let data = decode(&held).map_err(|_| "not decoded")?;
    let document = Authoring::restore(&data).map_err(|_| "not restored")?;
    let library = document.symbols().settings.library.as_deref();
    assert_eq!(library, Some("Main"));

    let given = Permissions::of(&[Permission::Compile]);
    let workspace = Workspace::open_for(&root, given, Some(Verb::Compile));
    let workspace = workspace.map_err(|why| why.message)?;
    let asked = request("compile", "{}");
    let response = super::super::answer(&workspace, asked.as_bytes());
    let written = response.write(workspace.limits().response);
    assert!(written.done, "{}", written.text);
    Ok(())
}
