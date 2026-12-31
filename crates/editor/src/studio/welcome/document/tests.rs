use super::*;
use crate::studio::reference::tests::{class, entry, method};
use std::error::Error;
use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};
use visual::authoring::Authoring;
use visual::catalog::{READER, write};

type Outcome = Result<(), Box<dyn Error>>;

pub(in crate::studio) const ENGINE: &str = "Godot Engine v4.8.stable.test";

/// An engine with the classes the two templates extend.
pub(in crate::studio) fn catalog(engine: &str) -> Result<Catalog, Box<dyn Error>> {
    let ready = entry("_ready", method(Vec::new(), None, true));
    let owners = Vec::from([
        class("Node", &[], Vec::from([ready])),
        class("Node2D", &["Node"], Vec::new()),
        class("Node3D", &["Node"], Vec::new()),
    ]);
    Ok(Catalog::new(engine, owners, Vec::new()).ok_or("not well formed")?)
}

/// A stored snapshot of `engine` under the build folder `store`, written `age`
/// seconds ago.
pub(in crate::studio) fn keep(store: &Path, digest: &str, engine: &str, age: u64) -> Outcome {
    let folder = store.join("catalog");
    fs::create_dir_all(&folder)?;
    let mut name = [digest, "-0.5.6-"].concat();
    name.push_str(READER);
    name.push_str(".fwcatalog");
    let path = folder.join(name);
    fs::write(&path, write(&catalog(engine)?))?;
    let then = SystemTime::now() - Duration::from_secs(age);
    let file = fs::File::options().write(true).open(&path)?;
    Ok(file.set_modified(then)?)
}

/// The startup document of a new project.
fn build(catalog: &Catalog, classes: &[Class<'_>]) -> Result<Built, &'static str> {
    super::build(Some(catalog), Path::new("graphs/main.fwdoc"), classes)
}

fn controller(base: &str) -> Class<'_> {
    Class {
        name: "MainController",
        base,
        ready: true,
    }
}

#[test]
fn both_templates_read_back_with_their_class_base_and_empty_ready() -> Outcome {
    let catalog = catalog(ENGINE)?;
    let mut identities = Vec::new();
    for base in ["Node2D", "Node3D"] {
        let built = build(&catalog, &[controller(base)])?;
        identities.push(built.id);
        let data = decode(std::str::from_utf8(&built.bytes)?).map_err(|_| "not decoded")?;
        assert_eq!(data.id, built.id);
        let read = Authoring::restore(&data).map_err(|_| "not restored")?;
        let symbols = read.symbols();
        let [class] = symbols.classes.as_slice() else {
            return Err("one class is expected".into());
        };
        assert_eq!(&*class.name, "MainController");
        let held = class.base.and_then(|base| symbols.native(base));
        assert_eq!(held.map(|held| &*held.name), Some(base));
        let [function] = symbols.functions.as_slice() else {
            return Err("one function is expected".into());
        };
        assert_eq!(function.owner, Some(class.id));
        assert!(function.overrides.is_some());
        let body = built.body.ok_or("no body")?;
        assert_eq!(function.graph, body);
        assert!(entered(&read, function.id, body));
        let nodes = read.session(body).ok_or("no graph")?.graph().nodes();
        assert_eq!(nodes.count(), 1, "the body is empty besides its entry");
        assert!(read.graphs().any(|(_, name)| name == "Event Graph"));
    }
    assert_ne!(identities.first(), identities.get(1));
    Ok(())
}

#[test]
fn classes_without_hooks_keep_the_event_graph_and_share_a_base() -> Outcome {
    let catalog = catalog(ENGINE)?;
    let plain = |name| Class {
        name,
        base: "Node2D",
        ready: false,
    };
    let built = build(&catalog, &[plain("Door"), plain("Lamp")])?;
    assert_eq!(built.body, None);
    let data = decode(std::str::from_utf8(&built.bytes)?).map_err(|_| "not decoded")?;
    assert_eq!(data.graphs.len(), 1);
    assert_eq!(data.symbols.classes.len(), 2);
    assert_eq!(data.symbols.natives.len(), 1);
    let none = build(&catalog, &[])?;
    let data = decode(std::str::from_utf8(&none.bytes)?).map_err(|_| "not decoded")?;
    assert_eq!(data.graphs.len(), 1);
    Ok(())
}

#[test]
fn a_base_the_engine_lacks_gives_no_document() -> Outcome {
    let catalog = catalog(ENGINE)?;
    let refused = build(&catalog, &[controller("Node4D")]);
    assert_eq!(refused.err(), Some(NO_BASE));
    Ok(())
}
