//! Create Object for classes of another extension: a graph makes a node and a
//! counted object the host of `gas_godot` registers, in the engine. Without the
//! host the engine has neither class, and each node says so.

#[path = "engine/launch.rs"]
mod launch;
#[path = "../../compiler/tests/cases/support.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod support;

use builder::{Profile, Store, install};
use compiler::{Input, compile};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use support::{Fixture, Made, Outcome};
use visual::authoring::{Inherited, Refactor};
use visual::catalog::{Catalog, Form};
use visual::document::GraphId;
use visual::graph::{Kind, NodeId, Pin, Service, SymbolId, ValueType};

const HOST: &str = "[configuration]\nentry_symbol = \"gdext_rust_init\"\ncompatibility_minimum = \"4.8\"\nreloadable = false\n\n[libraries]\nwindows.debug.x86_64 = \"res://bin/cue_host.dll\"\n";
const HOSTED: &str = "res://cue_host.gdextension";
const SETTINGS: &str = "config_version=5\n\n[application]\nconfig/name=\"extension_objects\"\nrun/main_scene=\"res://main.tscn\"\n";
const SCENE: &str = "[gd_scene format=3]\n\n[node name=\"Maker\" type=\"Maker\"]\n";

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The library of the other extension, built from its sources.
fn host() -> Made<PathBuf> {
    let arguments = [
        "build",
        "--locked",
        "-p",
        "gas_godot",
        "--example",
        "cue_host",
    ];
    let status = Command::new(env!("CARGO"))
        .args(arguments)
        .current_dir(repository())
        .status()?;
    if !status.success() {
        return Err("the host did not build".into());
    }
    let target = std::env::var_os("CARGO_TARGET_DIR")
        .map_or_else(|| repository().join("target"), PathBuf::from);
    Ok(target.join("debug/examples/cue_host.dll"))
}

fn place_host(project: &Path, library: &Path) -> Outcome {
    fs::create_dir_all(project.join("bin"))?;
    fs::write(project.join("project.godot"), SETTINGS)?;
    fs::write(project.join("cue_host.gdextension"), HOST)?;
    fs::copy(library, project.join("bin/cue_host.dll"))?;
    Ok(())
}

/// What the engine offers with the classes of the host, asked as the editor's
/// Sync Project Catalog asks.
fn catalog(library: &Path) -> Made<Catalog> {
    let store = repository().join("target/game-catalog-extension-objects");
    let idle = AtomicBool::new(false);
    let engine = match builder::stored(&store, None, &idle).filter(|held| held.current) {
        Some(held) => held.catalog,
        None => builder::refresh(&store, None, &idle)?,
    };
    let project = repository().join("target/game-project-extension-objects-catalog");
    launch::clear(&project)?;
    place_host(&project, library)?;
    let ours: [String; 0] = [];
    let found = builder::refresh_classes(&store, None, (&project, &ours), &engine, &idle)?;
    Ok(engine.joined(&found.catalog))
}

/// The body of `_ready` as it is written, one node after another.
struct Body<'c> {
    fixture: Fixture,
    catalog: &'c Catalog,
    graph: GraphId,
    last: (NodeId, Pin),
}

impl Body<'_> {
    fn class(&mut self, name: &str) -> Made<SymbolId> {
        if let Some(held) = self.fixture.authoring.symbols().native_named(name) {
            return Ok(held.id);
        }
        let offer = self.catalog.offer_class(name).ok_or("no class")?;
        self.fixture.declare(&Refactor::Take(Box::new(offer)))
    }

    /// The first pin of `node` that gives a value.
    fn given(&self, node: NodeId) -> Made<(NodeId, Pin)> {
        let session = self
            .fixture
            .authoring
            .session(self.graph)
            .ok_or("no body")?;
        let held = session.graph().node(node).ok_or("no node")?;
        let mut outputs = held.outputs().iter();
        let found = outputs.find(|spec| matches!(spec.ty, ValueType::Data(_)));
        Ok((node, found.ok_or("nothing is given")?.pin))
    }

    fn then(&mut self, node: NodeId) -> Outcome {
        self.fixture
            .connect_in(self.graph, self.last, (node, Pin::Enter))?;
        self.last = (node, Pin::Next);
        Ok(())
    }

    /// Make an object of `class` and print what the engine says its class is.
    fn make(&mut self, class: &str) -> Outcome {
        let of = self.class(class)?;
        let made = Kind::Service(Service::Create, Some(of));
        let made = self.fixture.place_in(self.graph, made)?;
        self.then(made)?;
        let asked = self.catalog.member("Object", "get_class", |form| {
            matches!(form, Form::Method { .. })
        });
        let (owner, member) = asked.ok_or("no get_class")?;
        let offer = self.catalog.offer(owner, member).ok_or("no offer")?;
        let symbols = self.fixture.authoring.symbols();
        let held = symbols.native_named("Object");
        let held = held.and_then(|held| held.members.iter().find(|m| *m.name == *"get_class"));
        let id = match held {
            Some(held) => held.id,
            None => self.fixture.declare(&Refactor::Take(Box::new(offer)))?,
        };
        let call = self.fixture.place_in(self.graph, Kind::Call(id))?;
        let object = self.given(made)?;
        self.fixture
            .connect_in(self.graph, object, (call, Pin::Target))?;
        let session = self
            .fixture
            .authoring
            .session(self.graph)
            .ok_or("no body")?;
        let node = session.graph().node(call).ok_or("no node")?;
        if node.inputs().iter().any(|spec| spec.pin == Pin::Enter) {
            self.then(call)?;
        }
        let name = self.given(call)?;
        let print = self.fixture.place_in(self.graph, Kind::Print)?;
        self.fixture
            .connect_in(self.graph, name, (print, Pin::Message))?;
        self.then(print)
    }
}

/// A class `Maker` whose `_ready` makes a node and a counted object of the host.
fn author(catalog: &Catalog) -> Made<Fixture> {
    let mut fixture = Fixture::new(0xE07)?;
    let class = fixture.class("Maker")?;
    let offer = catalog.offer_class("Node").ok_or("no class")?;
    fixture.declare(&Refactor::Take(Box::new(offer)))?;
    let found = catalog.member("Node", "_ready", |form| matches!(form, Form::Method { .. }));
    let (owner, member) = found.ok_or("no _ready")?;
    let offer = catalog.offer(owner, member).ok_or("no offer")?;
    let inherited = Inherited::Offered(Box::new(offer));
    let made = fixture.commit(&Refactor::Override { class, inherited })?;
    let (graph, id) = made.graph.zip(made.symbol).ok_or("no function")?;
    let session = fixture.authoring.session(graph).ok_or("no body")?;
    let mut nodes = session.graph().nodes();
    let entry = nodes.find(|node| node.kind() == Kind::Entry(id));
    let entry = entry.ok_or("no entry")?.id();
    drop(nodes);
    let mut body = Body {
        fixture,
        catalog,
        graph,
        last: (entry, Pin::Next),
    };
    body.make("CueQuiet")?;
    body.make("CueNote")?;
    Ok(body.fixture)
}

/// Run the project for a few frames and return what was printed.
fn run(project: &Path) -> Made<String> {
    let engine = Command::new(launch::godot()?)
        .args(["--headless", "--quit-after", "10", "--path"])
        .arg(project)
        .output()?;
    let printed = [engine.stdout, engine.stderr].concat();
    // The console build of the engine ends its lines as the system does.
    let printed = String::from_utf8_lossy(&printed).replace("\r\n", "\n");
    if !engine.status.success() {
        return Err(["the engine failed:\n", &printed].concat().into());
    }
    Ok(printed)
}

/// Say which extensions the engine loads in `project`.
fn list(project: &Path, hosted: bool) -> Outcome {
    let path = project.join(".godot/extension_list.cfg");
    let held = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error.into()),
    };
    let mut listed: Vec<&str> = held.lines().filter(|line| *line != HOSTED).collect();
    if hosted {
        listed.push(HOSTED);
    }
    fs::create_dir_all(project.join(".godot"))?;
    fs::write(&path, listed.join("\n"))?;
    Ok(())
}

#[test]
fn a_graph_makes_objects_of_the_classes_of_another_extension() -> Outcome {
    let library = host()?;
    let catalog = catalog(&library)?;
    let fixture = author(&catalog)?;
    let input = Input::capture(&fixture.authoring, |_| None)?;
    let generated = compile(&input.agreeing(&catalog, true)?)?;
    let store = Store::open(&repository().join("target/game-store-debug"))?;
    let built = store.build(&generated, Profile::Debug, &AtomicBool::new(false))?;
    let project = repository().join("target/game-project-extension-objects");
    launch::clear(&project)?;
    install(&built.generation, &project)?;
    place_host(&project, &library)?;
    fs::write(project.join("main.tscn"), SCENE)?;

    list(&project, true)?;
    let printed = run(&project)?;
    assert!(printed.contains("\nCueQuiet\nCueNote\n"), "{printed}");
    assert!(!printed.contains("Frameworks fault"), "{printed}");

    fs::remove_file(project.join("cue_host.gdextension"))?;
    list(&project, false)?;
    let printed = run(&project)?;
    let said = "the engine cannot create an object of the class CueQuiet";
    assert!(printed.contains(said), "{printed}");
    assert!(!printed.contains("\nCueQuiet\n"), "{printed}");
    Ok(())
}
