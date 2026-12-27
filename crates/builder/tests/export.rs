//! The exported game: the corpus built in both profiles, installed in a
//! project and packaged by the engine's own exporter, then run on its own.
//!
//! It needs the official export templates of the engine version, under
//! `target/templates` or where `FRAMEWORKS_AOT_TEMPLATES` says. Without them
//! it fails: an export that was not made is not an export that passed.

#[path = "../../compiler/tests/cases/corpus.rs"]
mod corpus;
mod engine;
#[path = "engine/fixtures.rs"]
mod fixtures;
#[path = "export/pack.rs"]
mod pack;
#[path = "../../compiler/tests/cases/support.rs"]
mod support;

use builder::{Order, Profile, Store, export_checked, install};
use compiler::{Generated, Origin};
use engine::{generated, repository};
use pack::{godot, presets, run, templates};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use support::{Made, Outcome};

const PROJECT: &str = "config_version=5\n\n[application]\nconfig/name=\"AOT export\"\nrun/main_scene=\"res://main.tscn\"\n";
const SCENE: &str = "[gd_scene format=3]\n\n[node name=\"Main\" type=\"ExportConsumer\"]\n";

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

/// Every library in the exported folder.
fn libraries(folder: &Path, found: &mut Vec<PathBuf>) -> Outcome {
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() {
            libraries(&path, found)?;
        } else if path.extension().is_some_and(|held| held == "so") {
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
    // Only this run is kept: each one holds two whole exported games.
    match fs::remove_dir_all(&runs) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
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
        fixtures::place(&project)?;
        fs::write(project.join("export_presets.cfg"), &presets)?;
        // Where the tools of the editor go: neither listed nor exported.
        let tools = project.join("frameworks_tools/1");
        fs::create_dir_all(&tools)?;
        fs::write(project.join("frameworks_tools/.gdignore"), "")?;
        fs::copy(
            other.generation.library(),
            tools.join("libframeworks_tools_1.so"),
        )?;

        let engine = |arguments: &[&str]| {
            let mut command = Command::new(godot()?);
            command.arg("--headless").arg("--path").arg(&project);
            command.args(arguments).current_dir(&project);
            Made::Ok(command)
        };
        let limit = Duration::from_secs(180);
        let imported = run(&mut engine(&["--import"])?, &out.join("import.log"), limit)?;
        let game = out.join("game.x86_64");
        let mut exporting = engine(&[export, "Linux"])?;
        let exporting = exporting.arg(&game);
        let packaged = run(exporting, &out.join("export.log"), limit)?;
        assert!(game.is_file(), "no game was exported");
        let mode = fs::metadata(&game)?.permissions().mode();
        assert_eq!(mode & 0o111, 0o111, "the game cannot be started");

        let mut found = Vec::new();
        libraries(&out, &mut found)?;
        let made = fs::read(built.generation.library())?;
        let consumers = fs::read(fixtures::library()?)?;
        let held: Vec<Vec<u8>> = found.iter().map(fs::read).collect::<Result<_, _>>()?;
        assert_eq!(
            held.len(),
            2,
            "the package does not hold the game and its consumer"
        );
        assert!(held.contains(&made), "the game library was not packaged");
        assert!(held.contains(&consumers), "the consumer was not packaged");
        let pack = fs::read(game.with_extension("pck"))?;
        let named = b"frameworks_tools";
        assert!(!pack.windows(named.len()).any(|part| part == named));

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
        let said = fs::read_to_string(&log)?;
        judge(&generated, profile, &said)?;

        // The builder's own export admits the real library for a player's machine.
        let order = Order {
            project: project.clone(),
            profile,
            preset: String::from("Linux"),
            output: root.join(name).join("checked").join("game.x86_64"),
            replace: false,
        };
        let cancel = AtomicBool::new(false);
        fs::create_dir_all(root.join(name).join("checked"))?;
        let generation = Some(&built.generation);
        let receipt = export_checked(&order, generation, &godot()?, &cancel, &|_| Ok(()))?;
        assert_eq!(receipt.generation, Some(built.generation.number()));
        let mode = fs::metadata(&order.output)?.permissions().mode();
        assert_eq!(mode & 0o111, 0o111, "the delivered game cannot be started");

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
    fs::write(project.join("export_presets.cfg"), &presets)?;
    let limit = Duration::from_secs(180);
    let engine = |arguments: &[&str]| {
        let mut command = Command::new(godot()?);
        command.arg("--headless").arg("--path").arg(&project);
        command.args(arguments).current_dir(&project);
        Made::Ok(command)
    };
    run(&mut engine(&["--import"])?, &out.join("import.log"), limit)?;
    let mut exporting = engine(&["--export-release", "Linux"])?;
    let exporting = exporting.arg(out.join("game.x86_64"));
    // Whether the engine calls this a failure is its own business; what may
    // not happen is a release game holding the debug library.
    let refused = run(exporting, &out.join("export.log"), limit).is_err();
    let mut found = Vec::new();
    libraries(&out, &mut found)?;
    assert!(found.is_empty(), "a library was packaged: {found:?}");
    let said = fs::read_to_string(out.join("export.log"))?;
    // In the language of the editor: the descriptor and the features it lists.
    let lacking = said
        .lines()
        .any(|line| line.contains(".gdextension\"") && line.contains("linuxbsd"));
    assert!(
        refused || lacking,
        "nothing said the library is missing: {said}"
    );
    Ok(())
}
