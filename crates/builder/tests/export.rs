//! The exported game: the corpus built in both profiles, installed in a
//! project and packaged by the engine's own exporter, then run on its own.
//!
//! It needs the official export templates of the engine version, under
//! `target/templates` or where `FRAMEWORKS_AOT_TEMPLATES` says. Without them
//! it fails: an export that was not made is not an export that passed.

#[path = "../../compiler/tests/cases/corpus.rs"]
mod corpus;
mod engine;
#[path = "../../compiler/tests/cases/support.rs"]
mod support;

use builder::{Profile, Store, install};
use compiler::{Generated, Origin};
use engine::{generated, repository};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use support::{Made, Outcome};

const PROJECT: &str = "config_version=5\n\n[application]\nconfig/name=\"AOT export\"\nrun/main_scene=\"res://main.tscn\"\n";
const SCENE: &str = "[gd_scene load_steps=2 format=3]\n\n[ext_resource type=\"Script\" path=\"res://main.gd\" id=\"1\"]\n\n[node name=\"Main\" type=\"Node\"]\nscript = ExtResource(\"1\")\n";
const FIXTURE: &str = include_str!("export/export-consumer-main.gd");
const PRESETS: &str = include_str!("export/export_presets.cfg");
const VERSION: &str = "4.8.stable";

fn godot() -> Made<PathBuf> {
    let configured = std::env::var_os("GDRUST_GODOT_BIN").ok_or("GDRUST_GODOT_BIN is not set")?;
    Ok(PathBuf::from(configured))
}

/// The precise operation called by WIDE, independently of the reported site.
fn expected_wide() -> Made<Origin> {
    let doc = corpus::document()?;
    let mut graphs = doc.graphs().filter(|(_, name)| *name == "add");
    let (graph, _) = graphs.next().ok_or("no add graph")?;
    if graphs.next().is_some() {
        return Err("ambiguous add graph".into());
    }
    let body = doc.session(graph).ok_or("missing add body")?;
    let mut additions = body
        .graph()
        .nodes()
        .filter(|node| node.kind() == visual::graph::Kind::AddInteger);
    let node = additions.next().ok_or("missing integer addition")?.id();
    if additions.next().is_some() {
        return Err("ambiguous integer addition".into());
    }
    Ok(Origin::node(doc.id(), graph, node, &[]))
}

fn wide_matches(generated: &Generated, site: u32) -> Made<bool> {
    Ok(generated.map.origin(site) == Some(&expected_wide()?))
}

fn fault_site(lines: &[&str]) -> Made<u32> {
    let mut faults = lines.iter().filter(|line| line.starts_with("FAULT "));
    let fault = *faults.next().ok_or("missing FAULT")?;
    if faults.next().is_some() {
        return Err("more than one FAULT".into());
    }
    let mut ordered = lines.iter().copied();
    for expected in ["WIDE 0", fault, "AGAIN 2", "CLEAN -1"] {
        if lines.iter().filter(|line| **line == expected).count() != 1
            || !ordered.any(|line| line == expected)
        {
            return Err("wrong WIDE/FAULT/AGAIN/CLEAN sequence".into());
        }
    }
    Ok(fault
        .strip_prefix("FAULT Overflow ")
        .ok_or("wrong fault kind")?
        .parse()?)
}

#[test]
fn fault_must_be_unique_and_belong_to_the_wide_call() -> Outcome {
    let generated = generated()?;
    let wanted = expected_wide()?;
    let other = generated
        .positions()
        .into_iter()
        .find(|position| {
            let origin = generated.map.origin(position.site.number());
            matches!(origin, Some(Origin::Node { .. })) && origin != Some(&wanted)
        })
        .ok_or("the corpus needs a different node")?;
    assert!(!wide_matches(&generated, other.site.number())?);
    let fault = "FAULT Overflow 5";
    assert_eq!(fault_site(&["WIDE 0", fault, "AGAIN 2", "CLEAN -1"])?, 5);
    assert!(fault_site(&[fault, "WIDE 0", "AGAIN 2", "CLEAN -1"]).is_err());
    assert!(fault_site(&["WIDE 0", fault, fault, "AGAIN 2", "CLEAN -1"]).is_err());
    Ok(())
}

/// The consumer of the evidence, asking also what became of the failed call.
fn fixture() -> Result<String, &'static str> {
    let marker = "\tprint(\"AGAIN \", Functions.add(1, 1))";
    let (before, after) = FIXTURE.split_once(marker).ok_or("export fixture changed")?;
    Ok([
        before,
        "\tprint(\"FAULT \", Functions.fault_kind(), \" \", Functions.fault_site())\n",
        marker,
        "\n\tprint(\"CLEAN \", Functions.fault_site())",
        after,
    ]
    .concat())
}

fn presented(path: &Path) -> String {
    let text = path.to_string_lossy().into_owned();
    let text = text
        .strip_prefix(r"\\?\")
        .map_or(text.as_str(), |held| held);
    text.replace('\\', "/")
}

/// The preset of the evidence with the templates of this machine.
fn presets(templates: &Path) -> Made<String> {
    let mut text = String::new();
    let mut replaced = [0, 0];
    for line in PRESETS.lines() {
        let chosen = ["debug", "release"]
            .into_iter()
            .enumerate()
            .find(|(_, kind)| line.starts_with(&["custom_template/", kind, "="].concat()));
        match chosen {
            Some((at, kind)) => {
                let file = templates.join(["windows_", kind, "_x86_64.exe"].concat());
                if !file.is_file() {
                    return Err(["no export template ", &presented(&file)].concat().into());
                }
                text.extend(["custom_template/", kind, "=\"", &presented(&file), "\"\n"]);
                if let Some(count) = replaced.get_mut(at) {
                    *count += 1;
                }
            }
            None => text.extend([line, "\n"]),
        }
    }
    if replaced != [1, 1] {
        return Err("the preset does not name each template once".into());
    }
    Ok(text)
}

fn templates() -> Made<PathBuf> {
    let held = std::env::var_os("FRAMEWORKS_AOT_TEMPLATES")
        .map_or_else(|| repository().join("target/templates"), PathBuf::from);
    let version = fs::read_to_string(held.join("version.txt")).map_err(|_| {
        "no export templates: put the official ones under target/templates or set FRAMEWORKS_AOT_TEMPLATES"
    })?;
    if version.trim() != VERSION {
        return Err("the export templates are of another engine version".into());
    }
    Ok(held)
}

/// Run a program to its end within `limit`, everything it prints into `log`.
fn run(command: &mut Command, log: &Path, limit: Duration) -> Made<Duration> {
    let sink = fs::File::create(log)?;
    let started = Instant::now();
    let mut child = command
        .stdin(Stdio::null())
        .stdout(sink.try_clone()?)
        .stderr(sink)
        .spawn()?;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if started.elapsed() > limit {
            child.kill()?;
            child.wait()?;
            return Err(["no end in time, see ", &presented(log)].concat().into());
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    if !status.success() {
        let text = fs::read_to_string(log)?;
        return Err([&status.to_string(), "\n", &text].concat().into());
    }
    Ok(started.elapsed())
}

/// Every library in the exported folder.
fn libraries(folder: &Path, found: &mut Vec<PathBuf>) -> Outcome {
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() {
            libraries(&path, found)?;
        } else if path.extension().is_some_and(|held| held == "dll") {
            found.push(path);
        }
    }
    Ok(())
}

/// What the exported game must have said, and nothing went wrong besides the
/// one overflow the script asks for.
fn judge(generated: &Generated, profile: Profile, log: &str) -> Outcome {
    let lines: Vec<&str> = log.lines().map(str::trim_end).collect();
    let exported = match profile {
        Profile::Debug => "EXPORTED true true",
        Profile::Release => "EXPORTED true false",
    };
    for expected in [
        exported,
        "ADD 5",
        "SUM 10",
        "SQUARE 9",
        "WIDE 0",
        "AGAIN 2",
        "CLEAN -1",
        "HEARD 4.0",
        "HURT 6.0",
        "BEFORE -1.0",
        "AFTER 2.5",
    ] {
        assert!(lines.contains(&expected), "missing {expected}: {log}");
    }
    let place = |wanted: &str| lines.iter().position(|line| *line == wanted);
    assert!(place("HEARD 4.0") < place("HURT 6.0"), "{log}");
    let site = fault_site(&lines)?;
    assert!(
        wide_matches(generated, site)?,
        "wrong node for WIDE at {site}"
    );
    let errors: Vec<&&str> = lines
        .iter()
        .filter(|line| line.starts_with("ERROR:") || line.starts_with("SCRIPT ERROR"))
        .collect();
    assert_eq!(errors.len(), 1, "{log}");
    assert!(errors.iter().all(|line| line.contains("Overflow")), "{log}");
    Ok(())
}

#[test]
fn exported_corpus_runs_in_both_profiles() -> Outcome {
    let templates = templates()?;
    let presets = presets(&templates)?;
    let generated = generated()?;
    let runs = repository().join("target/aot-export");
    fs::create_dir_all(&runs)?;
    let since = SystemTime::now().duration_since(UNIX_EPOCH)?;
    let root = runs.join([since.as_nanos().to_string(), std::process::id().to_string()].join("-"));
    fs::create_dir(&root)?;
    let mut record = String::new();
    // Both profiles of the same sources, so that a project can hold both.
    let build = |profile: Profile, name: &str| {
        let store = Store::open(&repository().join(["target/game-store-", name].concat()))?;
        let built = store.build(&generated, profile, &AtomicBool::new(false))?;
        store.activate(&built.generation)?;
        Made::Ok(built)
    };
    let debug = build(Profile::Debug, "debug")?;
    let release = build(Profile::Release, "release")?;
    for (profile, name, export, built, other) in [
        (Profile::Debug, "debug", "--export-debug", &debug, &release),
        (
            Profile::Release,
            "release",
            "--export-release",
            &release,
            &debug,
        ),
    ] {
        let project = root.join(name).join("project");
        let out = root.join(name).join("out");
        fs::create_dir_all(&project)?;
        fs::create_dir_all(&out)?;
        install(&built.generation, &project)?;
        // The other profile is installed last: the export still takes its own.
        install(&other.generation, &project)?;
        fs::write(project.join("project.godot"), PROJECT)?;
        fs::write(project.join("main.tscn"), SCENE)?;
        fs::write(project.join("main.gd"), fixture()?)?;
        fs::write(project.join("export_presets.cfg"), &presets)?;

        let engine = |arguments: &[&str]| {
            let mut command = Command::new(godot()?);
            command.arg("--headless").arg("--path").arg(&project);
            command.args(arguments).current_dir(&project);
            Made::Ok(command)
        };
        let limit = Duration::from_secs(180);
        let imported = run(&mut engine(&["--import"])?, &out.join("import.log"), limit)?;
        let game = out.join("game.exe");
        let mut exporting = engine(&[export, "Windows Desktop"])?;
        let exporting = exporting.arg(&game);
        let packaged = run(exporting, &out.join("export.log"), limit)?;
        assert!(game.is_file(), "no game was exported");

        let mut found = Vec::new();
        libraries(&out, &mut found)?;
        let made = fs::read(built.generation.library())?;
        let [packed] = found.as_slice() else {
            return Err("the package does not hold exactly one library".into());
        };
        assert_eq!(fs::read(packed)?, made, "another library was packaged");

        // The game has nothing of the project or the store to lean on.
        let away = root.join(name).join("project-away");
        fs::rename(&project, &away)?;
        let log = out.join("run.log");
        let mut playing = Command::new(&game);
        playing.arg("--headless").arg("--log-file").arg(&log);
        playing.current_dir(&out);
        let ran = run(
            &mut playing,
            &out.join("console.log"),
            Duration::from_secs(30),
        )?;
        fs::rename(&away, &project)?;
        let said = fs::read_to_string(&log)?.replace("\r\n", "\n");
        judge(&generated, profile, &said)?;
        let mut sum = compiler::Fnv::new();
        sum.feed(&made);
        record.push_str(
            &[
                name,
                " identity ",
                built.generation.identity(),
                " library bytes ",
                &made.len().to_string(),
                " FNV64 ",
                &sum.finish().to_string(),
                "\n",
            ]
            .concat(),
        );
        let millis = |held: Duration| held.as_millis().to_string();
        record.extend([
            name,
            ": import ",
            &millis(imported),
            " ms, export ",
            &millis(packaged),
            " ms, run ",
            &millis(ran),
            " ms, exit 0\n",
        ]);
        fs::write(root.join("record.txt"), &record)?;
    }

    // A profile that was never built is not filled with the other one.
    let project = root.join("unbuilt").join("project");
    let out = root.join("unbuilt").join("out");
    fs::create_dir_all(&project)?;
    fs::create_dir_all(&out)?;
    install(&debug.generation, &project)?;
    fs::write(project.join("project.godot"), PROJECT)?;
    fs::write(project.join("main.tscn"), SCENE)?;
    fs::write(project.join("main.gd"), fixture()?)?;
    fs::write(project.join("export_presets.cfg"), &presets)?;
    let limit = Duration::from_secs(180);
    let engine = |arguments: &[&str]| {
        let mut command = Command::new(godot()?);
        command.arg("--headless").arg("--path").arg(&project);
        command.args(arguments).current_dir(&project);
        Made::Ok(command)
    };
    run(&mut engine(&["--import"])?, &out.join("import.log"), limit)?;
    let mut exporting = engine(&["--export-release", "Windows Desktop"])?;
    let exporting = exporting.arg(out.join("game.exe"));
    // Whether the engine calls this a failure is its own business; what may
    // not happen is a release game holding the debug library.
    let refused = run(exporting, &out.join("export.log"), limit).is_err();
    let mut found = Vec::new();
    libraries(&out, &mut found)?;
    assert!(found.is_empty(), "a library was packaged: {found:?}");
    let said = fs::read_to_string(out.join("export.log"))?;
    assert!(
        refused || said.contains("library found for GDExtension"),
        "nothing said the library is missing: {said}"
    );
    Ok(())
}
