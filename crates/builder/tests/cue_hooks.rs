//! The hooks of a cue replaced by a graph: three classes built by the compiler,
//! each the `CueHooks` child of cue scenes that the host of `gas_godot` plays
//! through GAS, once and as lasting ones, or on a node placed by hand, in the
//! engine. The host also prints what the dispatch of a hook allocates.

#[path = "engine/launch.rs"]
mod launch;
#[path = "../../compiler/tests/cases/support.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod support;

use builder::{Profile, Store, install};
use compiler::{Input, compile};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};
use support::{Fixture, Function, Made, Outcome, port};
use visual::authoring::{PortDraft, Refactor};
use visual::catalog::{Catalog, Form};
use visual::graph::{Float, Kind, Literal, NodeId, Pin, Refer, SymbolId, ValueType};

const HOST: &str = "[configuration]\nentry_symbol = \"gdext_rust_init\"\ncompatibility_minimum = \"4.8\"\nreloadable = false\n\n[libraries]\nwindows.debug.x86_64 = \"res://bin/cue_host.dll\"\n";
const SETTINGS: &str = "config_version=5\n\n[application]\nconfig/name=\"cue_hooks\"\nrun/main_scene=\"res://main.tscn\"\n";
const SCENE: &str = "[gd_scene format=3]\n\n\
[node name=\"Host\" type=\"CueHost\"]\n\n\
[node name=\"Hero\" type=\"Node\" parent=\".\"]\n\n\
[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Hero\"]\n";

/// What a hook asks the cue for after it has printed its mark.
#[derive(Clone, Copy, PartialEq)]
enum Asks {
    Nothing,
    /// The hook of the same name, at once.
    Same,
    /// The `default_` method of the hook, after a wait: a signal of the class is
    /// emitted and its handler waits, prints and asks.
    Later,
}

/// Each hook of a class, what it prints and what it then asks for.
type Hooks = &'static [(&'static str, &'static str, Asks)];

/// Every hook: two ask for the default, the others replace it.
const MARKS: Hooks = &[
    ("executed", "EXECUTED", Asks::Same),
    ("play_cue", "PLAY_CUE", Asks::Nothing),
    ("on_active", "ON_ACTIVE", Asks::Same),
    ("while_active", "WHILE_ACTIVE", Asks::Nothing),
    ("on_removed", "ON_REMOVED", Asks::Nothing),
];
/// One hook only, so the others do their default.
const ASKS: Hooks = &[("on_removed", "ON_REMOVED_ASKING", Asks::Same)];
/// Every hook waits before it asks for its default.
const LATE: Hooks = &[
    ("executed", "LATE_EXECUTED", Asks::Later),
    ("play_cue", "LATE_PLAY_CUE", Asks::Later),
    ("on_active", "LATE_ON_ACTIVE", Asks::Later),
    ("while_active", "LATE_WHILE_ACTIVE", Asks::Later),
    ("on_removed", "LATE_ON_REMOVED", Asks::Later),
];
/// Seconds a late hook waits: less than the destroy delay of the cue.
const WAIT: f64 = 0.01;

const SAID: &[&str] = &[
    // No child.
    "CASE Cue.Bare",
    "HAPTICS burst",
    "PLAYED true",
    "HAPTICS applied",
    "HAPTICS looping",
    "RECURRED true HELD 1",
    "HAPTICS removal",
    "LEFT 0 0",
    // A child with one method, which asks for the default.
    "CASE Cue.Asked",
    "HAPTICS burst",
    "PLAYED true",
    "HAPTICS applied",
    "HAPTICS looping",
    "RECURRED true HELD 1",
    "ON_REMOVED_ASKING",
    "HAPTICS removal",
    "LEFT 0 0",
    // Every hook replaced: `executed` asks for its default, which calls the
    // replaced `play_cue`, so no burst; the removal set is not played, and what
    // looped and recurred is gone all the same.
    "CASE Cue.Hooked",
    "EXECUTED",
    "PLAY_CUE",
    "PLAYED true",
    "ON_ACTIVE",
    "HAPTICS applied",
    "HAPTICS looping",
    "WHILE_ACTIVE",
    "RECURRED true HELD 1",
    "ON_REMOVED",
    "LEFT 0 0",
    // Every hook waits and asks for its `default_` method, which plays once and
    // runs no method of the hook again. The pooled node of a cue that is over
    // leaves the tree, so what its removal waits for never comes.
    "CASE Cue.Late",
    "PLAYED true",
    "LATE_EXECUTED",
    "LATE_ON_ACTIVE",
    "HAPTICS applied",
    "HAPTICS looping",
    "LATE_WHILE_ACTIVE",
    "LATE_PLAY_CUE",
    "HAPTICS burst",
    "RECURRED true HELD 1",
    "LEFT 0 0",
    // The same class on a node placed by hand, which stays in the tree: the
    // removal is played after the cue is over, and what it spawns is let go.
    "CASE Cue.Placed",
    "LATE_ON_ACTIVE",
    "HAPTICS applied",
    "HAPTICS looping",
    "LATE_WHILE_ACTIVE",
    "RECURRED true HELD 1",
    "LATE_ON_REMOVED",
    "HAPTICS removal",
    "LEFT 0 0",
    // A warmed hook asks the Rust allocator for nothing, with a delegate or without.
    "ALLOC BARE executed 0",
    "ALLOC BARE play_cue 0",
    "ALLOC BARE on_active 0",
    "ALLOC BARE while_active 0",
    "ALLOC BARE on_removed 0",
    "ALLOC DELEGATED executed 0",
    "ALLOC DELEGATED play_cue 0",
    "ALLOC DELEGATED on_active 0",
    "ALLOC DELEGATED while_active 0",
    "ALLOC DELEGATED on_removed 0",
    "CUE_HOST_DONE",
];

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The host's library, built from its sources.
fn host() -> Made<PathBuf> {
    let status = Command::new(env!("CARGO"))
        .args([
            "build",
            "--locked",
            "-p",
            "gas_godot",
            "--example",
            "cue_host",
        ])
        .current_dir(repository())
        .status()?;
    if !status.success() {
        return Err("the cue host did not build".into());
    }
    let target = std::env::var_os("CARGO_TARGET_DIR")
        .map_or_else(|| repository().join("target"), PathBuf::from);
    Ok(target.join("debug/examples/cue_host.dll"))
}

/// Lay the host beside whatever `project` already holds.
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
    let store = repository().join("target/game-catalog-cue-hooks");
    let idle = AtomicBool::new(false);
    let engine = match builder::stored(&store, None, &idle).filter(|held| held.current) {
        Some(held) => held.catalog,
        None => builder::refresh(&store, None, &idle)?,
    };
    let project = repository().join("target/game-project-cue-hooks-catalog");
    launch::clear(&project)?;
    place_host(&project, library)?;
    let ours = ["CueMarks", "CueAsks", "CueLate"].map(String::from);
    let found = builder::refresh_classes(&store, None, (&project, &ours), &engine, &idle)?;
    Ok(engine.joined(&found.catalog))
}

struct Author<'c> {
    fixture: Fixture,
    catalog: &'c Catalog,
    args: SymbolId,
    node: SymbolId,
    notify: SymbolId,
    parent: SymbolId,
}

fn taken(fixture: &mut Fixture, catalog: &Catalog, class: &str) -> Made<SymbolId> {
    let offer = catalog.offer_class(class).ok_or("no class")?;
    fixture.declare(&Refactor::Take(Box::new(offer)))
}

fn method(fixture: &mut Fixture, catalog: &Catalog, (class, name): (&str, &str)) -> Made<SymbolId> {
    let found = catalog.member(class, name, |form| matches!(form, Form::Method { .. }));
    let (owner, member) = found.ok_or("no method")?;
    let offer = catalog.offer(owner, member).ok_or("no offer")?;
    fixture.declare(&Refactor::Take(Box::new(offer)))
}

impl<'c> Author<'c> {
    fn new(catalog: &'c Catalog) -> Made<Self> {
        let mut fixture = Fixture::new(0xC0E)?;
        let args = taken(&mut fixture, catalog, "CueArgs")?;
        let node = taken(&mut fixture, catalog, "Node")?;
        let notify = taken(&mut fixture, catalog, "CueNotify")?;
        let parent = method(&mut fixture, catalog, ("Node", "get_parent"))?;
        Ok(Self {
            fixture,
            catalog,
            args,
            node,
            notify,
            parent,
        })
    }

    /// The pin of `node` that takes, or gives, a value that is not its target.
    fn value(&self, graph: visual::document::GraphId, node: NodeId, gives: bool) -> Made<Pin> {
        let session = self.fixture.authoring.session(graph).ok_or("no body")?;
        let held = session.graph().node(node).ok_or("no node")?;
        let pins = if gives { held.outputs() } else { held.inputs() };
        let mut pins = pins.iter();
        let found =
            pins.find(|spec| matches!(spec.ty, ValueType::Data(_)) && spec.pin != Pin::Target);
        Ok(found.ok_or("no value")?.pin)
    }

    /// A function of `class` under `name`, which another class has too: it is
    /// named `Class.function` once it belongs to its own.
    fn hook(&mut self, class: SymbolId, name: &str, inputs: Vec<PortDraft>) -> Made<Function> {
        let fixture = &mut self.fixture;
        let made = fixture.commit(&Refactor::CreateFunction)?;
        let (id, graph) = made.symbol.zip(made.graph).ok_or("no function")?;
        fixture.commit(&Refactor::SetOwner {
            id,
            owner: Some(class),
        })?;
        let named = fixture.authoring.rename_graph(graph, name);
        named.map_err(|error| error.message())?;
        let outputs = Vec::new();
        fixture.commit(&Refactor::SetSignature {
            id,
            inputs,
            outputs,
        })?;
        let session = fixture.authoring.session(graph).ok_or("no body")?;
        let mut nodes = session.graph().nodes();
        let entry = nodes.find(|node| node.kind() == Kind::Entry(id));
        let entry = entry.ok_or("no entry")?.id();
        Ok(Function {
            id,
            graph,
            entry,
            ret: None,
        })
    }

    fn class(&mut self, name: &str, hooks: Hooks) -> Outcome {
        let class = self.fixture.class(name)?;
        for &(hook, mark, asks) in hooks {
            let params = vec![port("params", Literal::Null(self.args))];
            let body = self.hook(class, &[name, ".", hook].concat(), params)?;
            let graph = body.graph;
            let given = self.fixture.port_of(body.id, true, 0)?;
            // Where the mark is printed from, and where `params` comes from.
            let (from, params) = if asks == Asks::Later {
                self.later(class, &body, hook)?
            } else {
                ((body.entry, Pin::Next), (body.entry, given))
            };
            let text = Literal::Text(Box::from(mark));
            let text = self.fixture.literal_in(graph, text)?;
            let print = self.fixture.place_in(graph, Kind::Print)?;
            self.fixture
                .connect_in(graph, (text, Pin::Value), (print, Pin::Message))?;
            self.fixture.connect_in(graph, from, (print, Pin::Enter))?;
            let asked = match asks {
                Asks::Nothing => continue,
                Asks::Same => hook.to_owned(),
                Asks::Later => ["default_", hook].concat(),
            };
            let this = Kind::Refer(Refer::Itself(class));
            let this = self.fixture.place_in(graph, this)?;
            let parent = self.fixture.place_in(graph, Kind::Call(self.parent))?;
            self.fixture
                .connect_in(graph, (this, Pin::Value), (parent, Pin::Target))?;
            let cast = Kind::Refer(Refer::Cast(self.node, self.notify));
            let cast = self.fixture.place_in(graph, cast)?;
            let found = self.value(graph, parent, true)?;
            self.fixture
                .connect_in(graph, (parent, found), (cast, Pin::Value))?;
            self.fixture
                .connect_in(graph, (print, Pin::Next), (cast, Pin::Enter))?;
            let member = method(&mut self.fixture, self.catalog, ("CueNotify", &asked))?;
            let call = self.fixture.place_in(graph, Kind::Call(member))?;
            self.fixture
                .connect_in(graph, (cast, Pin::Result), (call, Pin::Target))?;
            let taken = self.value(graph, call, false)?;
            self.fixture.connect_in(graph, params, (call, taken))?;
            self.fixture
                .connect_in(graph, (cast, Pin::Next), (call, Pin::Enter))?;
        }
        Ok(())
    }

    /// Make the method of `hook` emit a signal of its class with its `params`,
    /// and wait in the handler of that signal. Give the pin the wait goes on by
    /// and the one that holds `params` after it.
    fn later(
        &mut self,
        class: SymbolId,
        body: &Function,
        hook: &str,
    ) -> Made<((NodeId, Pin), (NodeId, Pin))> {
        let graph = body.graph;
        let params = vec![port("params", Literal::Null(self.args))];
        let late = self
            .fixture
            .signal(class, &["late_", hook].concat(), params)?;
        let emit = self.fixture.place_in(graph, Kind::Emit(late))?;
        let given = self.fixture.port_of(body.id, true, 0)?;
        let taken = self.value(graph, emit, false)?;
        self.fixture
            .connect_in(graph, (body.entry, given), (emit, taken))?;
        self.fixture
            .connect_in(graph, (body.entry, Pin::Next), (emit, Pin::Enter))?;
        let handler = self.fixture.place_in(graph, Kind::Handler(late))?;
        let delay = self.fixture.place_in(graph, Kind::Delay)?;
        let seconds = Literal::Float(Float::new(WAIT).ok_or("not finite")?);
        let seconds = self.fixture.literal_in(graph, seconds)?;
        self.fixture
            .connect_in(graph, (seconds, Pin::Value), (delay, Pin::Seconds))?;
        self.fixture
            .connect_in(graph, (handler, Pin::Next), (delay, Pin::Enter))?;
        let held = self.value(graph, handler, true)?;
        Ok(((delay, Pin::Completed), (handler, held)))
    }
}

/// The two classes built beside the host.
fn project() -> Made<PathBuf> {
    let library = host()?;
    let catalog = catalog(&library)?;
    let mut author = Author::new(&catalog)?;
    author.class("CueMarks", MARKS)?;
    author.class("CueAsks", ASKS)?;
    author.class("CueLate", LATE)?;
    let input = Input::capture(&author.fixture.authoring, |_| None)?;
    let input = input.agreeing(&catalog, true)?;
    let generated = compile(&input)?;
    let store = Store::open(&repository().join("target/game-store-debug"))?;
    let built = store.build(&generated, Profile::Debug, &AtomicBool::new(false))?;
    let project = repository().join("target/game-project-cue-hooks");
    launch::clear(&project)?;
    install(&built.generation, &project)?;
    place_host(&project, &library)?;
    fs::write(project.join("main.tscn"), SCENE)?;
    let cache = project.join(".godot");
    fs::create_dir_all(&cache)?;
    let list = cache.join("extension_list.cfg");
    let mut listed = match fs::read_to_string(&list) {
        Ok(text) => text.trim_end().to_owned(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error.into()),
    };
    listed.push_str("\nres://cue_host.gdextension\n");
    fs::write(list, listed.trim_start())?;
    Ok(project)
}

/// Run the project to its end and return what was printed.
fn run(project: &Path) -> Made<String> {
    let log = project.join("engine.log");
    let sink = fs::File::create(&log)?;
    let mut child = Command::new(launch::godot()?)
        .args([
            "--headless",
            "--max-fps",
            "60",
            "--quit-after",
            "600",
            "--path",
        ])
        .arg(project)
        .stdin(Stdio::null())
        .stdout(sink.try_clone()?)
        .stderr(sink)
        .spawn()?;
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if started.elapsed() > Duration::from_secs(120) {
            child.kill()?;
            child.wait()?;
            return Err("the engine did not finish".into());
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let said = fs::read_to_string(&log)?.replace("\r\n", "\n");
    if !status.success() || said.lines().any(|line| line.starts_with("ERROR:")) {
        return Err(said.into());
    }
    Ok(said)
}

#[test]
fn a_graph_takes_the_place_of_the_hooks_of_a_cue_played_through_gas() -> Outcome {
    let said = run(&project()?)?;
    let printed: Vec<&str> = said
        .lines()
        .filter(|line| {
            !line.is_empty()
                && !line.starts_with(' ')
                && !line.starts_with("Godot Engine")
                && !line.starts_with("Initialize godot-rust")
                && !line.starts_with("[view] no window:")
                && !line.starts_with("WARNING:")
        })
        .collect();
    assert_eq!(printed, SAID, "in:\n{said}");
    Ok(())
}
