//! What the debugging tests share: an installed corpus, sessions on it and the
//! generated lines that take breakpoints.

use crate::engine::{generated, repository};
use crate::launch::{self, godot, prepare};
use crate::support::Made;
use builder::{Profile, Store, install};
use compiler::{Generated, Origin};
use debugger::{Breakpoint, Launch, ReceiverRole, Session, Stop};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

pub(crate) const SAY: &str = "extends SceneTree\nfunc _initialize():\n\tprint(\"BEFORE_SAY\")\n\tFunctions.say(\"hello from the graph\")\n\tprint(\"AFTER_SAY\")\n\tquit()\n";
pub(crate) const STRIKE: &str = "extends SceneTree\nfunc _initialize():\n\tvar actor = Actor.new()\n\tprint(\"LEFT \", Functions.strike(actor, 2.0))\n\tquit()\n";
pub(crate) const TWINS: &str = "extends SceneTree\nvar first\nvar second\nvar frames = 0\nfunc _initialize():\n\tfirst = Actor.new()\n\tsecond = Actor.new()\n\troot.add_child(first)\n\troot.add_child(second)\n\tprint(\"TWINS \", first.get_instance_id(), \" \", second.get_instance_id())\nfunc _process(delta):\n\tframes += 1\n\tif frames == 3:\n\t\tfirst.hurt(1.0)\n\tif frames == 4:\n\t\tsecond.hurt(1.0)\n\tif frames > 6:\n\t\treturn true\n\treturn false\n";

/// One installation of the corpus: what was compiled, its project, the folder
/// of its symbols, the sources it was built from and the installed library.
pub(crate) struct Installed {
    pub(crate) generated: Generated,
    pub(crate) project: PathBuf,
    pub(crate) symbols: PathBuf,
    pub(crate) root: PathBuf,
    pub(crate) library: PathBuf,
}

/// Build the corpus with symbols and install it in a project of its own.
pub(crate) fn installed(name: &str, script: &str) -> Made<Installed> {
    let generated = generated()?;
    let store = Store::open(&repository().join("target/game-store-debug"))?;
    let built = store.build(&generated, Profile::Debug, &AtomicBool::new(false))?;
    let project = repository().join(["target/game-project-", name].concat());
    launch::clear(&project)?;
    let library = install(&built.generation, &project)?;
    prepare(&project, script)?;
    let symbols = built
        .generation
        .library()
        .parent()
        .ok_or("no generation folder")?;
    let root = store.crate_dir(&generated, Profile::Debug);
    Ok(Installed {
        symbols: symbols.to_path_buf(),
        generated,
        project,
        root,
        library,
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
            .chain(["--script", "res://check.gd"].iter().map(Into::into))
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
        if text.is_some_and(|held| held.contains(needle)) {
            let full = installed.root.join(position.file.replace('/', "\\"));
            found.push(Breakpoint {
                file: full.to_string_lossy().into_owned(),
                line: position.line,
                role: role(position.role),
            });
        }
    }
    found.sort_by(|a, b| (&a.file, a.line).cmp(&(&b.file, b.line)));
    found.dedup();
    found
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
