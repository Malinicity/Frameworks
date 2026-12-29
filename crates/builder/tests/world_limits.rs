//! The room of the world a project chooses in its settings, in the engine: the
//! entities it asks for exist, and one more is refused in words.

#[path = "engine/launch.rs"]
mod launch;
#[path = "graph_members/project.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod project;
#[path = "../../compiler/tests/cases/support.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod support;

use builder::{Profile, Store, install, world_limits};
use compiler::{Generated, Input, WorldLimit, compile};
use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use support::{Made, Outcome};
use visual::authoring::Authoring;

const NAME: &str = "world-limits";
/// More than the core takes when nothing is chosen.
const ENTITIES: usize = 300;
const REFUSED: &str = "the world holds as many entities as it declared";

fn settings(limit: &str) -> String {
    [
        "config_version=5\n\n[application]\nconfig/name=\"world_limits\"\n",
        "run/main_scene=\"res://main.tscn\"\n\n[frameworks]\n\ngas/limits/entities=",
        limit,
        "\n",
    ]
    .concat()
}

fn scene() -> String {
    let mut scene = String::from("[gd_scene format=3]\n\n[node name=\"Main\" type=\"Node\"]\n");
    for at in 0..ENTITIES {
        let body = ["Body", &at.to_string()].concat();
        scene.push_str(
            &[
                "\n[node name=\"",
                &body,
                "\" type=\"Node\" parent=\".\"]\n\n",
                "[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"",
                &body,
                "\"]\n",
            ]
            .concat(),
        );
    }
    scene
}

fn game() -> Made<Generated> {
    let text = include_str!("../../../examples/action_sample/smith.fwdoc");
    let data = visual::document::decode(text).map_err(|_| "the sample does not decode")?;
    let authoring = Authoring::restore(&data).map_err(|error| error.message())?;
    Ok(compile(&Input::capture(&authoring, |_| None)?)?)
}

/// Build the game for the project in `home` as its settings ask, run it and
/// return the errors the engine reported.
fn refusals(generated: &Generated, home: &Path, limit: &str) -> Made<Vec<String>> {
    launch::clear(home)?;
    fs::create_dir_all(home)?;
    fs::write(home.join("project.godot"), settings(limit))?;
    let repository = project::repository();
    let store = Store::open(&repository.join("target/game-store-debug"))?.with_project(home);
    let built = store.build(generated, Profile::Debug, &AtomicBool::new(false))?;
    install(&built.generation, home)?;
    fs::write(home.join("main.tscn"), scene())?;
    let run = project::Running::start(home, "engine.log", &["--quit-after", "5"])?;
    let said = run.finished()?;
    let errors = said.lines().filter(|line| line.starts_with("ERROR:"));
    Ok(errors.map(String::from).collect())
}

#[test]
fn a_project_has_the_entities_it_asks_for_and_is_told_when_one_is_refused() -> Outcome {
    let generated = game()?;
    let home = project::repository().join(["target/game-project-", NAME].concat());
    assert_eq!(
        world_limits(&settings("512"))?.chosen(WorldLimit::Entities),
        Some(512)
    );
    let errors = refusals(&generated, &home, "512")?;
    assert!(errors.is_empty(), "{errors:?}");
    let errors = refusals(&generated, &home, "299")?;
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(
        errors.iter().all(|line| line.contains(REFUSED)),
        "{errors:?}"
    );
    Ok(())
}

/// A setting that is no capacity stops the build and says which one, so that a
/// game is never built with other room than the one written.
#[test]
fn a_setting_that_is_no_capacity_stops_the_build() -> Outcome {
    let generated = game()?;
    let repository = project::repository();
    let home = repository.join("target/game-project-world-limits-wrong");
    fs::create_dir_all(&home)?;
    let store = Store::open(&repository.join("target/game-store-debug"))?.with_project(&home);
    for (line, why) in [
        (
            "gas/limits/entities=0",
            "gas/limits/entities must be a whole number from 1 to 65536",
        ),
        (
            "gas/limits/effects=\"many\"",
            "gas/limits/effects must be a whole number from 1 to 4096",
        ),
        (
            "gas/limits/entitys=5",
            "gas/limits/entitys is not a capacity of the world",
        ),
    ] {
        let text = ["config_version=5\n\n[frameworks]\n\n", line, "\n"].concat();
        assert!(world_limits(&text).is_err(), "{line}");
        fs::write(home.join("project.godot"), text)?;
        let refused = store.build(&generated, Profile::Debug, &AtomicBool::new(false));
        let error = refused.err().ok_or("the build went through")?;
        assert!(error.to_string().contains(why), "{error}");
    }
    Ok(())
}
