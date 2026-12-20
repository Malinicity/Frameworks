//! A build of documents that use what scripts of the project declare, checked
//! against what the project says when it is built.

use super::remove;
use crate::studio::build::Making;
use crate::support::{Fixture, port};
use builder::Profile;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use visual::authoring::{Refactor, Usage, Use};
use visual::catalog::{Catalog, Form};
use visual::graph::{Kind, Literal, Pin, Position};

const SCRIPT: &str =
    "class_name Enemy\nextends Node\n\nstatic func twice(value: int) -> int:\n\treturn value * 2\n";

/// A function of a class of the document that asks the script for `twice`.
fn document(known: &Catalog) -> Result<String, Box<dyn std::error::Error>> {
    let mut held = Fixture::new(0x9b1)?;
    let hunter = held.class("Hunter")?;
    let gives = vec![port("left", Literal::Integer(0))];
    let mut body = held.method(hunter, "go", vec![], gives)?;
    let wanted = |form: &Form| matches!(form, Form::Method { .. });
    let (owner, entry) = known.member("Enemy", "twice", wanted).ok_or("no twice")?;
    // The second call is wired to nothing: a warning the build has to place.
    for height in [900, 600] {
        held.commit(&Refactor::Use(Box::new(Use {
            offer: known.offer(owner, entry).ok_or("not offered")?,
            usage: Usage::Call,
            graph: body.graph,
            position: Position::new(0, height),
            wire: None,
        })))?;
    }
    let session = held.authoring.session(body.graph).ok_or("no body")?;
    let mut nodes = session.graph().nodes();
    let call = nodes.find(|node| matches!(node.kind(), Kind::Call(_)));
    let call = call.ok_or("no call")?.id();
    drop(nodes);
    let ret = held.returns(&mut body)?;
    let session = held.authoring.session(body.graph).ok_or("no body")?;
    let made = session.graph().node(call).ok_or("no call")?;
    let given = made.outputs().iter().find(|spec| spec.pin != Pin::Next);
    let given = given.ok_or("no result")?.pin;
    let out = held.port_of(body.id, false, 0)?;
    held.connect_in(body.graph, (body.entry, Pin::Next), (call, Pin::Enter))?;
    held.connect_in(body.graph, (call, given), (ret, out))?;
    held.connect_in(body.graph, (call, Pin::Next), (ret, Pin::Enter))?;
    let data = held.authoring.snapshot().map_err(|error| error.message())?;
    Ok(visual::document::encode(&data).map_err(|_| "the document did not encode")?)
}

#[test]
fn a_project_is_built_only_with_what_its_scripts_declare_now()
-> Result<(), Box<dyn std::error::Error>> {
    let state = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/editor-scripted");
    let state = std::path::absolute(state)?;
    let project = state.join("project");
    remove(&project)?;
    std::fs::create_dir_all(&project)?;
    std::fs::write(project.join("project.godot"), "config_version=5\n")?;
    std::fs::write(project.join("enemy.gd"), SCRIPT)?;
    let engine = crate::studio::run::project::engine(None)?;
    let root = state.join("build");
    let cancel = Arc::new(AtomicBool::new(false));
    let known = builder::refresh(&root, Some(&engine), &cancel)?;
    let place = (project.as_path(), &[][..]);
    let own = builder::refresh_scripts(&root, Some(&engine), place, &known, &cancel)?;
    let text = document(&known.joined(&own.catalog))?;
    std::fs::write(project.join("hunter.fwdoc"), text)?;
    let making = Making {
        state,
        project: project.clone(),
        engine,
        profile: Profile::Debug,
        accept_changes: false,
    };
    let made = making.run(&cancel)?;
    assert!(made.generation.is_some());
    // Without a window a warning says where by its words.
    let placed = |line: &String| line.contains(" · hunter.fwdoc · Hunter.go · ");
    let warned = made.notes.iter().filter(|line| line.starts_with("FW"));
    let warned: Vec<_> = warned.collect();
    assert!(!warned.is_empty(), "{:?}", made.notes);
    assert!(warned.iter().all(|line| placed(line)), "{warned:?}");
    // The script no longer has what the document calls.
    std::fs::write(project.join("enemy.gd"), SCRIPT.replace("twice", "thrice"))?;
    let refused = making.run(&cancel).map(|_| ()).err();
    let refused = refused.ok_or("a stale member was built")?;
    assert!(refused.starts_with("FC0031"), "{refused}");
    let named = [" · Hunter.go · ", " (node ", " · Enemy.twice"];
    assert!(named.iter().all(|part| refused.contains(part)), "{refused}");
    // Each node that uses it says so, not only the first.
    assert_eq!(refused.matches("FC0031").count(), 2, "{refused}");
    Ok(())
}
