//! The runner in a running engine, linked into a game's library that has no
//! content of the other cores.

/// The visual check runs no engine and leaves this out.
mod with_engine {
    use std::error::Error;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    type Made = Result<(), Box<dyn Error>>;

    const ENGINE: &str = "GDRUST_GODOT_BIN";
    const PROJECT: &str = "config_version=5\n\n[application]\nconfig/name=\"StatesCheck\"\nrun/main_scene=\"res://main.tscn\"\n";
    const EXTENSION: &str = "[configuration]\nentry_symbol = \"gdext_rust_init\"\ncompatibility_minimum = 4.8\n\n[libraries]\nwindows.x86_64 = \"res://states_check.dll\"\n";
    const SCENE: &str = "[gd_scene format=3]\n\n[node name=\"Check\" type=\"StatesCheck\"]\n\n[node name=\"Hero\" type=\"Node\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Hero\"]\n\n[node name=\"Runner\" type=\"StateTreeRunner\" parent=\"Hero\"]\ntree_name = \"Guard\"\nauto_start = false\nauto_tick = false\n";
    const TRADE: &str = "[gd_scene format=3]\n\n[node name=\"Check\" type=\"StatesCheck\"]\n\n[node name=\"Hero\" type=\"Node\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Hero\"]\n\n[node name=\"Bag\" type=\"ItemBag\" parent=\"Hero\"]\n\n[node name=\"Journal\" type=\"QuestJournal\" parent=\"Hero\"]\n\n[node name=\"Dialogue\" type=\"DialogueRunner\" parent=\"Hero\"]\nbag = NodePath(\"../Bag\")\njournal = NodePath(\"../Journal\")\n\n[node name=\"Runner\" type=\"StateTreeRunner\" parent=\"Hero\"]\ntree_name = \"Stall\"\nauto_start = false\nauto_tick = false\nbag = NodePath(\"../Bag\")\njournal = NodePath(\"../Journal\")\ndialogue = NodePath(\"../Dialogue\")\n";

    /// The library as its sources are now.
    fn built() -> Result<PathBuf, Box<dyn Error>> {
        let status = Command::new(env!("CARGO"))
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .args([
                "build",
                "--offline",
                "-p",
                "states_godot",
                "--example",
                "states_check",
            ])
            .status()?;
        if !status.success() {
            return Err("the check library did not build".into());
        }
        let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
        Ok(std::path::absolute(target)?.join("debug").join("examples"))
    }

    /// Run the library on `scene` in a project of its own, and read that every
    /// check held.
    fn run(name: &str, scene: &str, trade: bool) -> Made {
        let engine = std::env::var_os(ENGINE).ok_or("GDRUST_GODOT_BIN names no engine")?;
        let built = built()?;
        let project = built.join(name);
        fs::create_dir_all(project.join(".godot"))?;
        fs::copy(
            built.join("states_check.dll"),
            project.join("states_check.dll"),
        )?;
        for (file, text) in [
            ("project.godot", PROJECT),
            ("states_check.gdextension", EXTENSION),
            // Listed up front: the first import of a library crashes Godot.
            (
                ".godot/extension_list.cfg",
                "res://states_check.gdextension\n",
            ),
            ("main.tscn", scene),
        ] {
            fs::write(project.join(file), text)?;
        }
        let mut command = Command::new(engine);
        command.args(["--headless", "--quit-after", "100", "--path"]);
        command.arg(&project).env_remove("STATES_CHECK_TRADE");
        if trade {
            command.env("STATES_CHECK_TRADE", "1");
        }
        let output = command.output()?;
        let said = [&output.stdout, &output.stderr].map(|held| String::from_utf8_lossy(held));
        let said = said.concat();
        assert!(said.contains("ok states_passed"), "{said}");
        assert!(!said.contains("FAIL "), "{said}");
        assert!(!said.contains("ERROR:"), "{said}");
        assert!(output.status.success(), "{said}");
        Ok(())
    }

    #[test]
    fn a_runner_works_in_the_engine_without_the_other_cores() -> Made {
        run("states_check_project", SCENE, false)
    }

    #[test]
    fn a_tree_talks_pays_and_starts_a_quest_in_the_engine() -> Made {
        run("states_trade_project", TRADE, true)
    }
}
