//! The adapter in a running engine, linked into a game's library the way a
//! game links it.

/// The visual check runs no engine and leaves this out.
mod with_engine {
    use std::error::Error;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    type Made = Result<(), Box<dyn Error>>;

    const ENGINE: &str = "GDRUST_GODOT_BIN";
    const PROJECT: &str = "config_version=5\n\n[application]\nconfig/name=\"GasProbe\"\nrun/main_scene=\"res://main.tscn\"\n";
    const EXTENSION: &str = "[configuration]\nentry_symbol = \"gdext_rust_init\"\ncompatibility_minimum = 4.8\n\n[libraries]\nlinux.x86_64 = \"res://libgas_probe.so\"\n";
    const SCENE: &str = "[gd_scene format=3]\n\n[node name=\"Probe\" type=\"GasProbe\"]\n\n[node name=\"Noticed\" type=\"Node\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Noticed\"]\nattribute_sets = Array[String]([\"vital\"])\n\n[node name=\"Hero\" type=\"Node\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Hero\"]\nattribute_sets = Array[String]([\"vital\"])\n\n[node name=\"Third\" type=\"Node\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Third\"]\nattribute_sets = Array[String]([\"vital\"])\n\n[node name=\"Foe\" type=\"Node\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Foe\"]\nattribute_sets = Array[String]([\"vital\"])\n\n[node name=\"Keeper\" type=\"Node\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Keeper\"]\nattribute_sets = Array[String]([\"vital\"])\n\n[node name=\"Copy\" type=\"Node\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Copy\"]\nattribute_sets = Array[String]([\"vital\"])\n\n[node name=\"Told\" type=\"Node\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Told\"]\nattribute_sets = Array[String]([\"vital\"])\n\n[node name=\"Gone\" type=\"Node\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Gone\"]\nattribute_sets = Array[String]([\"vital\"])\n\n[node name=\"Called\" type=\"Node\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Called\"]\nattribute_sets = Array[String]([\"vital\"])\n\n[node name=\"Cast\" type=\"Node\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Cast\"]\nattribute_sets = Array[String]([\"vital\"])\n\n[node name=\"Kept\" type=\"Node\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Kept\"]\nattribute_sets = Array[String]([\"vital\"])\n\n[node name=\"Marked\" type=\"Node\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Marked\"]\nattribute_sets = Array[String]([\"vital\"])\n\n[node name=\"Cued\" type=\"Node\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Cued\"]\nattribute_sets = Array[String]([\"vital\"])\n\n[node name=\"Heeding\" type=\"ProbeHeeder\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Heeding\"]\nattribute_sets = Array[String]([\"vital\"])\n";
    const DASH: &str = "[gd_scene format=3]\n\n[node name=\"Dash\" type=\"ProbeDash\"]\n";

    /// The probe as its sources are now: a test run alone would otherwise load
    /// whatever library an earlier build left.
    fn built() -> Result<PathBuf, Box<dyn Error>> {
        let status = Command::new(env!("CARGO"))
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .args([
                "build",
                "--offline",
                "-p",
                "gas_godot",
                "--example",
                "gas_probe",
            ])
            .status()?;
        if !status.success() {
            return Err("the probe library did not build".into());
        }
        let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
        Ok(std::path::absolute(target)?.join("debug").join("examples"))
    }

    #[test]
    fn the_probe_passes_in_the_engine() -> Made {
        let engine = std::env::var_os(ENGINE).ok_or("GDRUST_GODOT_BIN names no engine")?;
        let built = built()?;
        let project = built.join("gas_probe_project");
        fs::create_dir_all(project.join(".godot"))?;
        fs::copy(
            built.join("libgas_probe.so"),
            project.join("libgas_probe.so"),
        )?;
        for (file, text) in [
            ("project.godot", PROJECT),
            ("gas_probe.gdextension", EXTENSION),
            // Listed up front: the first import of a library crashes Godot.
            (".godot/extension_list.cfg", "res://gas_probe.gdextension\n"),
            ("main.tscn", SCENE),
            ("dash.tscn", DASH),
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
        assert!(said.contains("ok named_reads_allocate_nothing"), "{said}");
        assert!(said.contains("ok noticed_refused"), "{said}");
        assert!(
            said.contains("ok a_released_notice_is_written_again"),
            "{said}"
        );
        assert!(!said.contains("FAIL "), "{said}");
        // A component freed with its body during a call of its own cannot be
        // notified while the call holds it, and the engine binding says so.
        let held = "bind_mut() failed, already bound; T = gas_godot::component::";
        let refused = said.matches(held).count();
        assert!(refused > 0, "{said}");
        assert_eq!(said.matches("ERROR:").count(), refused, "{said}");
        assert!(output.status.success(), "{said}");
        Ok(())
    }
}
