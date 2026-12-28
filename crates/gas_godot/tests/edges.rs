//! Freed nodes and calls made from inside the network, in a running engine:
//! runs `examples/edge_probe` and reads what it prints.

/// The visual check runs no engine and leaves this out.
mod with_engine {
    use std::error::Error;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    type Made = Result<(), Box<dyn Error>>;

    const ENGINE: &str = "GDRUST_GODOT_BIN";
    const PROJECT: &str = "config_version=5\n\n[application]\nconfig/name=\"EdgeProbe\"\nrun/main_scene=\"res://main.tscn\"\n";
    const EXTENSION: &str = "[configuration]\nentry_symbol = \"gdext_rust_init\"\ncompatibility_minimum = 4.8\n\n[libraries]\nlinux.x86_64 = \"res://libedge_probe.so\"\n";
    const SCENE: &str = "[gd_scene format=3]\n\n[node name=\"Probe\" type=\"EdgeProbe\"]\n";
    /// What a refused activation says, and arguments for an undeclared cue: the
    /// errors the probe provokes.
    const REFUSED: &str = "GAS_Core: the activation was not asked.";
    const UNDECLARED: &str = "GAS_Core: the cue tag 'Cue.Undeclared' is not declared.";

    fn built() -> Result<PathBuf, Box<dyn Error>> {
        let status = Command::new(env!("CARGO"))
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .args([
                "build",
                "--offline",
                "-p",
                "gas_godot",
                "--example",
                "edge_probe",
            ])
            .status()?;
        if !status.success() {
            return Err("the probe library did not build".into());
        }
        let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
        Ok(std::path::absolute(target)?.join("debug").join("examples"))
    }

    #[test]
    fn the_edges_hold_in_the_engine() -> Made {
        let engine = std::env::var_os(ENGINE).ok_or("GDRUST_GODOT_BIN names no engine")?;
        let built = built()?;
        let project = built.join("edge_probe_project");
        fs::create_dir_all(project.join(".godot"))?;
        fs::copy(
            built.join("libedge_probe.so"),
            project.join("libedge_probe.so"),
        )?;
        for (file, text) in [
            ("project.godot", PROJECT),
            ("edge_probe.gdextension", EXTENSION),
            // Listed up front: the first import of a library crashes Godot.
            (
                ".godot/extension_list.cfg",
                "res://edge_probe.gdextension\n",
            ),
            ("main.tscn", SCENE),
        ] {
            fs::write(project.join(file), text)?;
        }
        let output = Command::new(engine)
            .args(["--headless", "--quit-after", "1000", "--path"])
            .arg(&project)
            .output()?;
        let said = [&output.stdout, &output.stderr].map(|held| String::from_utf8_lossy(held));
        let said = said.concat();
        assert!(said.contains("ok probe_passed"), "{said}");
        assert!(!said.contains("FAIL "), "{said}");
        let refused = said.matches(REFUSED).count();
        assert_eq!(said.matches(UNDECLARED).count(), 1, "{said}");
        assert_eq!(said.matches("ERROR:").count(), refused + 1, "{said}");
        assert!(output.status.success(), "{said}");
        Ok(())
    }
}
