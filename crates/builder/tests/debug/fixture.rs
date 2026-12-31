//! What the debugging tests share: an installed corpus, sessions on it and the
//! generated lines that take breakpoints.

use crate::engine::{generated, repository};
use crate::fixtures;
use crate::launch::{self, godot};
use crate::support::Made;
use builder::{Generation, Profile, Store, install};
use compiler::{Generated, Origin};
use debugger::{Breakpoint, Launch, ReceiverRole, Session, Stop};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

pub(crate) const SAY: &str = "say";
pub(crate) const STRIKE: &str = "strike";
pub(crate) const TWINS: &str = "twins";

/// One installation of the corpus: what was compiled, its project, the folder
/// of its symbols, the sources it was built from and the installed library.
pub(crate) struct Installed {
    pub(crate) generated: Generated,
    pub(crate) project: PathBuf,
    pub(crate) symbols: PathBuf,
    pub(crate) root: PathBuf,
    pub(crate) library: PathBuf,
    /// Keeps the symbols while the test runs: the tests share one store, and
    /// the builds of the others would prune them.
    _generation: Generation,
}

/// Build the corpus with symbols and install it in a project of its own.
pub(crate) fn installed(name: &str, script: &str) -> Made<Installed> {
    installed_of(generated()?, name, script)
}

/// The same of a program of the test's own.
pub(crate) fn installed_of(generated: Generated, name: &str, script: &str) -> Made<Installed> {
    let store = Store::open(&repository().join("target/game-store-debug"))?;
    let built = store.build(&generated, Profile::Debug, &AtomicBool::new(false))?;
    let project = repository().join(["target/game-project-", name].concat());
    launch::clear(&project)?;
    let library = install(&built.generation, &project)?;
    fixtures::prepare(&project, (script, ""))?;
    let symbols = built
        .generation
        .library()
        .parent()
        .ok_or("no generation folder")?;
    let root = store.crate_dir(Profile::Debug);
    Ok(Installed {
        symbols: symbols.to_path_buf(),
        generated,
        project,
        root,
        library,
        _generation: built.generation,
    })
}

pub(crate) fn launch_of(
    installed: &Installed,
    pause: Option<std::sync::Arc<AtomicBool>>,
) -> Made<Launch> {
    let project = &installed.project;
    Ok(Launch {
        program: godot()?,
        arguments: ["--headless", "--path"]
            .iter()
            .map(Into::into)
            .chain([project.as_os_str().to_owned()])
            .collect(),
        log: project.join("engine.log"),
        library: Some(installed.library.clone()),
        symbols: vec![installed.symbols.clone()],
        pause: match pause {
            Some(flag) => flag,
            None => std::sync::Arc::new(AtomicBool::new(false)),
        },
    })
}

pub(crate) fn session(
    installed: &Installed,
    pause: Option<std::sync::Arc<AtomicBool>>,
) -> Made<Session> {
    Ok(Session::launch(&launch_of(installed, pause)?)?)
}

fn role(held: compiler::ReceiverRole) -> ReceiverRole {
    match held {
        compiler::ReceiverRole::Free => ReceiverRole::Free,
        compiler::ReceiverRole::Receiver => ReceiverRole::Receiver,
        compiler::ReceiverRole::Unavailable => ReceiverRole::Unavailable,
    }
}

/// The generated lines that hold `needle`, as breakpoint positions, for the
/// sites that nodes produced.
pub(crate) fn lines_with(installed: &Installed, needle: &str) -> Vec<Breakpoint> {
    lines_where(installed, |held| held.contains(needle))
}

/// The lines where a node gives what its function answers, as the last of the
/// body or with a `return`.
pub(crate) fn returns(installed: &Installed) -> Vec<Breakpoint> {
    lines_where(installed, |held| {
        // A line may begin with what tells the debugger of the node before it.
        held.trim_start().starts_with("Ok(")
            || held.contains("return Ok(")
            || held.contains("; Ok(")
    })
}

fn lines_where(installed: &Installed, wanted: impl Fn(&str) -> bool) -> Vec<Breakpoint> {
    let generated = &installed.generated;
    let mut found = Vec::new();
    for position in generated.positions() {
        let origin = generated.map.sites.get(position.site);
        if !position.stop || !matches!(origin, Some(Origin::Node { .. })) {
            continue;
        }
        let held = generated
            .files
            .iter()
            .find(|item| item.path == position.file);
        let number = usize::try_from(position.line).ok();
        let text = held
            .zip(number)
            .and_then(|(file, line)| file.text.lines().nth(line.saturating_sub(1)));
        if text.is_some_and(&wanted) {
            let full = installed.root.join(position.file.replace('/', "\\"));
            found.push(Breakpoint {
                file: full.to_string_lossy().into_owned(),
                line: position.line,
                role: role(position.role),
                use_depth: None,
            });
        }
    }
    found.sort_by(|a, b| (&a.file, a.line).cmp(&(&b.file, b.line)));
    found.dedup();
    found
}

pub(crate) fn placed(installed: &Installed, position: compiler::Position<'_>) -> Breakpoint {
    let full = installed.root.join(position.file.replace('/', "\\"));
    Breakpoint {
        file: full.to_string_lossy().into_owned(),
        line: position.line,
        role: role(position.role),
        use_depth: None,
    }
}

/// Each wait with what continues it, as the editor tells the debugger.
pub(crate) fn continuations(installed: &Installed) -> Vec<debugger::Continuation> {
    let linked = installed.generated.continuations().into_iter();
    linked
        .map(|held| debugger::Continuation {
            wait: placed(installed, held.wait),
            resume: placed(installed, held.resume),
            site: held.wait.site.number(),
        })
        .collect()
}

/// The nodes whose code is at the line of `frame`.
pub(crate) fn nodes_at(installed: &Installed, frame: &debugger::Frame) -> Made<Nodes> {
    let generated = &installed.generated;
    let file = frame.file.as_deref().ok_or("no file")?.replace('\\', "/");
    let line = frame.line.ok_or("no line")?;
    let held = generated
        .positions()
        .into_iter()
        .filter(|position| position.stop && position.line == line && file.ends_with(position.file));
    let found = held.filter_map(|position| match generated.map.sites.get(position.site) {
        Some(Origin::Node { graph, node, .. }) => Some((*graph, *node)),
        _ => None,
    });
    let found: Nodes = found.collect();
    if found.is_empty() {
        return Err("no node at the line".into());
    }
    Ok(found)
}

type Nodes = BTreeSet<(visual::document::GraphId, visual::graph::NodeId)>;

/// What each generated line is code of, as the editor tells the debugger.
pub(crate) fn operations(installed: &Installed) -> debugger::Operations {
    let generated = &installed.generated;
    let mut numbers = BTreeMap::new();
    let mut next = 0u32;
    let mut number = move |node| {
        *numbers.entry(node).or_insert_with(|| {
            next += 1;
            next
        })
    };
    let mut found = debugger::Operations::new();
    for position in generated.positions() {
        let Some(Origin::Node {
            graph,
            node,
            through,
            ..
        }) = generated.map.sites.get(position.site)
        else {
            continue;
        };
        if !position.stop {
            continue;
        }
        let lines = found.entry(position.file.to_owned()).or_default();
        let held = lines.entry(position.line).or_insert_with(|| {
            let uses = through.iter().map(|used| number((used.graph, used.node)));
            debugger::Operation {
                through: uses.collect(),
                nodes: Vec::new(),
            }
        });
        let node = number((*graph, *node));
        if !held.nodes.contains(&node) {
            held.nodes.push(node);
        }
    }
    found
}

/// The positions of `points` that are inside the function whose head holds
/// `head`.
pub(crate) fn within(
    installed: &Installed,
    points: Vec<Breakpoint>,
    head: &str,
) -> Made<Vec<Breakpoint>> {
    let files = &installed.generated.files;
    let file = files.iter().find(|file| file.path == "src/functions.rs");
    let lines: Vec<&str> = file.ok_or("no functions")?.text.lines().collect();
    let begins = lines.iter().position(|line| line.contains(head));
    let begins = begins.ok_or("no such function")?;
    let after = lines.iter().skip(begins + 1);
    let length = after
        .take_while(|line| !line.starts_with("pub fn "))
        .count();
    let held = begins + 1..=begins + 1 + length;
    let inside = |point: &Breakpoint| {
        point.file.ends_with("functions.rs")
            && usize::try_from(point.line).is_ok_and(|line| held.contains(&line))
    };
    Ok(points.into_iter().filter(inside).collect())
}

pub(crate) fn log(project: &Path) -> Made<String> {
    Ok(fs::read_to_string(project.join("engine.log"))?)
}

pub(crate) fn stepped(stop: Stop) -> Made<debugger::Frame> {
    match stop {
        Stop::Stepped { frame } => Ok(frame),
        other => Err(["expected a step, got ", &other_text(&other)]
            .concat()
            .into()),
    }
}

fn other_text(stop: &Stop) -> String {
    match stop {
        Stop::Exited(code) => ["the game exited with ", &code.to_string()].concat(),
        _ => String::from("another stop"),
    }
}
