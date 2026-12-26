//! A game of generated graphs beside the sample's library: built, asked for
//! its classes as the editor asks, and run in the engine.

use super::launch;
use super::support::{Fixture, Made, Outcome};
use builder::{Profile, Store, install};
use compiler::{Input, compile};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};
use visual::catalog::Catalog;

const EXTENSION: &str =
    include_str!("../../../../examples/action_sample/project/action_sample.gdextension");

pub fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub fn sample() -> Made<PathBuf> {
    let status = Command::new(env!("CARGO"))
        .args(["build", "--locked", "-p", "action_sample"])
        .current_dir(repository())
        .status()?;
    if !status.success() {
        return Err("the sample library did not build".into());
    }
    let target = std::env::var_os("CARGO_TARGET_DIR")
        .map_or_else(|| repository().join("target"), PathBuf::from);
    Ok(target.join("debug/libaction_sample.so"))
}

pub fn place_sample(project: &Path, library: &Path, name: &str) -> Outcome {
    let settings = [
        "config_version=5\n\n[application]\nconfig/name=\"",
        name,
        "\"\nrun/main_scene=\"res://main.tscn\"\n",
    ];
    fs::create_dir_all(project.join("bin"))?;
    fs::write(project.join("project.godot"), settings.concat())?;
    fs::write(project.join("action_sample.gdextension"), EXTENSION)?;
    fs::copy(library, project.join("bin/libaction_sample_debug.so"))?;
    Ok(())
}

/// What the engine offers with the classes of the sample's library, asked as
/// the editor's Sync Project Catalog asks.
pub fn catalog(library: &Path, name: &str, ours: &[String]) -> Made<Catalog> {
    let store = repository().join(["target/game-catalog-", name].concat());
    let idle = AtomicBool::new(false);
    let engine = match builder::stored(&store, None, &idle).filter(|held| held.current) {
        Some(held) => held.catalog,
        None => builder::refresh(&store, None, &idle)?,
    };
    let folder = ["target/game-project-", name, "-catalog"].concat();
    let project = repository().join(folder);
    launch::clear(&project)?;
    place_sample(&project, library, name)?;
    let found = builder::refresh_classes(&store, None, (&project, ours), &engine, &idle)?;
    Ok(engine.joined(&found.catalog))
}

/// Compile the document and lay it beside the sample with `scenes`.
pub fn assemble(
    fixture: &Fixture,
    catalog: &Catalog,
    library: &Path,
    name: &str,
    scenes: &[(&str, &str)],
) -> Made<PathBuf> {
    let input = Input::capture(&fixture.authoring, |_| None)?;
    let input = input.agreeing(catalog, true)?;
    let generated = compile(&input)?;
    let store = Store::open(&repository().join("target/game-store-debug"))?;
    let built = store.build(&generated, Profile::Debug, &AtomicBool::new(false))?;
    let project = repository().join(["target/game-project-", name].concat());
    launch::clear(&project)?;
    install(&built.generation, &project)?;
    place_sample(&project, library, name)?;
    for (file, scene) in scenes {
        fs::write(project.join(file), scene)?;
    }
    let cache = project.join(".godot");
    fs::create_dir_all(&cache)?;
    let list = cache.join("extension_list.cfg");
    let mut listed = match fs::read_to_string(&list) {
        Ok(text) => text.trim_end().to_owned(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error.into()),
    };
    listed.push_str("\nres://action_sample.gdextension\n");
    fs::write(list, listed.trim_start())?;
    Ok(project)
}

/// A run of the engine that writes what it prints to `log` in the project.
pub struct Running {
    child: std::process::Child,
    log: PathBuf,
}

impl Running {
    pub fn start(project: &Path, log: &str, args: &[&str]) -> Made<Self> {
        let log = project.join(log);
        let sink = fs::File::create(&log)?;
        let child = Command::new(launch::godot()?)
            .arg("--headless")
            .args(args)
            .arg("--path")
            .arg(project)
            .stdin(Stdio::null())
            .stdout(sink.try_clone()?)
            .stderr(sink)
            .spawn()?;
        Ok(Self { child, log })
    }

    pub fn said(&self) -> Made<String> {
        Ok(fs::read_to_string(&self.log)?.replace("\r\n", "\n"))
    }

    /// Wait for the engine to end by itself and return what was printed.
    pub fn finished(mut self) -> Made<String> {
        let started = Instant::now();
        let status = loop {
            if let Some(status) = self.child.try_wait()? {
                break status;
            }
            if started.elapsed() > Duration::from_secs(120) {
                self.stop()?;
                return Err("the engine did not finish".into());
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        let said = self.said()?;
        if !status.success() {
            return Err(said.into());
        }
        Ok(said)
    }

    /// End an engine that would go on for ever.
    pub fn stop(&mut self) -> Outcome {
        self.child.kill()?;
        self.child.wait()?;
        Ok(())
    }
}
