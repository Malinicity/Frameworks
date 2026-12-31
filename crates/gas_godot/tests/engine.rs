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
    const EXTENSION: &str = "[configuration]\nentry_symbol = \"gdext_rust_init\"\ncompatibility_minimum = 4.8\n\n[libraries]\nwindows.x86_64 = \"res://gas_probe.dll\"\n";
    const SCENE: &str = "[gd_scene format=3]\n\n[node name=\"Probe\" type=\"GasProbe\"]\n\n[node name=\"Noticed\" type=\"Node\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Noticed\"]\nattribute_sets = Array[String]([\"vital\"])\n\n[node name=\"Hero\" type=\"Node\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Hero\"]\nattribute_sets = Array[String]([\"vital\"])\n\n[node name=\"Third\" type=\"Node\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Third\"]\nattribute_sets = Array[String]([\"vital\"])\n\n[node name=\"Foe\" type=\"Node\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Foe\"]\nattribute_sets = Array[String]([\"vital\"])\n\n[node name=\"Keeper\" type=\"Node\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Keeper\"]\nattribute_sets = Array[String]([\"vital\"])\n\n[node name=\"Copy\" type=\"Node\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Copy\"]\nattribute_sets = Array[String]([\"vital\"])\n\n[node name=\"Told\" type=\"Node\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Told\"]\nattribute_sets = Array[String]([\"vital\"])\n\n[node name=\"Gone\" type=\"Node\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Gone\"]\nattribute_sets = Array[String]([\"vital\"])\n\n[node name=\"Called\" type=\"Node\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Called\"]\nattribute_sets = Array[String]([\"vital\"])\n\n[node name=\"Cast\" type=\"Node\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Cast\"]\nattribute_sets = Array[String]([\"vital\"])\n\n[node name=\"Kept\" type=\"Node\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Kept\"]\nattribute_sets = Array[String]([\"vital\"])\n\n[node name=\"Marked\" type=\"Node\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Marked\"]\nattribute_sets = Array[String]([\"vital\"])\n\n[node name=\"Cued\" type=\"Node\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Cued\"]\nattribute_sets = Array[String]([\"vital\"])\n\n[node name=\"Sent\" type=\"Node\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Sent\"]\nattribute_sets = Array[String]([\"vital\"])\n\n[node name=\"Taken\" type=\"Node\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Taken\"]\nattribute_sets = Array[String]([\"vital\"])\n\n[node name=\"Heeding\" type=\"ProbeHeeder\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Heeding\"]\nattribute_sets = Array[String]([\"vital\"])\n\n[node name=\"Shooter\" type=\"Node\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Shooter\"]\nattribute_sets = Array[String]([\"vital\"])\n\n[node name=\"Struck\" type=\"Node\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Struck\"]\nattribute_sets = Array[String]([\"vital\"])\n";
    const CLOCKS: &str = "[gd_scene format=3]\n\n[node name=\"Clocks\" type=\"ProbeClocks\"]\n\n[node name=\"Stepped\" type=\"Node\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Stepped\"]\nattribute_sets = Array[String]([\"vital\"])\nprocess_callback = 1\n\n[node name=\"Drawn\" type=\"Node\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Drawn\"]\nattribute_sets = Array[String]([\"vital\"])\n";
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
        // Where this very build put it, which a target folder of its own changes.
        let target = std::env::var_os("CARGO_TARGET_DIR").map_or_else(
            || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target"),
            PathBuf::from,
        );
        Ok(std::path::absolute(target)?.join("debug").join("examples"))
    }

    /// A project of its own with `scenes`, ready to run the probe.
    fn laid_out(name: &str, scenes: &[(&str, &str)]) -> Result<PathBuf, Box<dyn Error>> {
        let built = built()?;
        let project = built.join(name);
        fs::create_dir_all(project.join(".godot"))?;
        fs::copy(built.join("gas_probe.dll"), project.join("gas_probe.dll"))?;
        let library = [
            ("project.godot", PROJECT),
            ("gas_probe.gdextension", EXTENSION),
            // Listed up front: the first import of a library crashes Godot.
            (".godot/extension_list.cfg", "res://gas_probe.gdextension\n"),
        ];
        for (file, text) in library.iter().chain(scenes) {
            fs::write(project.join(file), text)?;
        }
        Ok(project)
    }

    #[test]
    fn a_component_passes_its_time_on_the_frames_it_names() -> Made {
        let engine = std::env::var_os(ENGINE).ok_or("GDRUST_GODOT_BIN names no engine")?;
        let project = laid_out("gas_probe_clocks", &[("main.tscn", CLOCKS)])?;
        // Two steps of physics to each drawn frame.
        let output = Command::new(engine)
            .args([
                "--headless",
                "--fixed-fps",
                "30",
                "--quit-after",
                "100",
                "--path",
            ])
            .arg(&project)
            .output()?;
        let said = [&output.stdout, &output.stderr].map(|held| String::from_utf8_lossy(held));
        let said = said.concat();
        for check in [
            "ok the_clocks_differ",
            "ok a_physics_component_advances_once_per_physics_frame",
            "ok a_component_advances_once_per_drawn_frame",
        ] {
            assert!(said.contains(check), "{said}");
        }
        assert!(!said.contains("ERROR:"), "{said}");
        assert!(output.status.success(), "{said}");
        Ok(())
    }

    #[test]
    fn the_probe_passes_in_the_engine() -> Made {
        let engine = std::env::var_os(ENGINE).ok_or("GDRUST_GODOT_BIN names no engine")?;
        let scenes = [("main.tscn", SCENE), ("dash.tscn", DASH)];
        let project = laid_out("gas_probe_project", &scenes)?;
        let output = Command::new(engine)
            .args(["--headless", "--quit-after", "1000", "--path"])
            .arg(&project)
            .output()?;
        let said = [&output.stdout, &output.stderr].map(|held| String::from_utf8_lossy(held));
        let said = said.concat();
        assert!(said.contains("ok probe_passed"), "{said}");
        assert!(said.contains("ok named_reads_allocate_nothing"), "{said}");
        assert!(said.contains("ok noticed_refused"), "{said}");
        let called = "ok applications_with_values_allocate_nothing";
        assert!(said.contains(called), "{said}");
        assert!(
            said.contains("ok a_released_notice_is_written_again"),
            "{said}"
        );
        assert!(
            said.contains("ok rolls_are_seeded_read_and_put_back"),
            "{said}"
        );
        assert!(!said.contains("FAIL "), "{said}");
        // A component freed with its body during a call of its own cannot be
        // notified while the call holds it, and the engine binding says so.
        let held = "bind_mut() failed, already bound; T = gas_godot::component::";
        let refused = said.matches(held).count();
        assert!(refused > 0, "{said}");
        // Each wrong pair or map entry of a caller is refused once, saying which.
        let wrong = [
            ("no tag is named Data.Nobody", 4),
            ("no effect is named Nobody", 1),
            ("the tag Data.Duration is given two values.", 1),
            ("the value under Data.Duration is not a finite number.", 3),
            ("the value under Data.Amount is not a finite number.", 1),
            ("the key 5 of the map is not the name of a tag.", 1),
            ("a value was given without the tag it goes under.", 1),
            ("the entity holds no attribute Health", 2),
            ("no audio bus is named Nobody", 1),
            ("the max distance of a cue set is not a distance", 1),
            ("the volume of a cue set is not a gain", 1),
            ("the pitch scale of a cue set is not a pitch", 1),
            ("the location or normal of a cue is not a finite Vector3", 1),
        ];
        let mut expected = refused;
        for (message, times) in wrong {
            let line = ["ERROR: GAS_Core: ", message].concat();
            assert_eq!(said.matches(&line).count(), times, "{line}\n{said}");
            expected += times;
        }
        assert_eq!(said.matches("ERROR:").count(), expected, "{said}");
        assert!(output.status.success(), "{said}");
        Ok(())
    }
}
