use super::*;
use crate::storage::tests::Scratch;
use std::error::Error;

type Outcome = Result<(), Box<dyn Error>>;

#[test]
fn a_name_that_is_not_one_plain_component_is_refused_and_nothing_is_made() -> Outcome {
    let scratch = Scratch::new()?;
    let parent = Some(scratch.path());
    assert_eq!(target("", parent, &[]), Err(Problem::NoName));
    for name in [
        "CON.txt", "NUL", "COM1", "lpt9.a", "a/b", "a\\b", "C:x", ".", "..", " a", "a ", "a.",
        "a\tb", "a?b", "a\"b",
    ] {
        assert_eq!(target(name, parent, &[]), Err(Problem::Name), "{name:?}");
    }
    assert_eq!(fs::read_dir(scratch.path())?.count(), 0);
    assert_eq!(target("Game", None, &[]), Err(Problem::NoParent));
    let gone = scratch.file("gone");
    assert_eq!(target("Game", Some(&gone), &[]), Err(Problem::Parent));
    assert!(!gone.exists());
    Ok(())
}

#[test]
fn only_an_absent_or_truly_empty_folder_outside_private_state_is_taken() -> Outcome {
    let scratch = Scratch::new()?;
    let parent = Some(scratch.path());
    let absent = target("Game", parent, &[]).map_err(Problem::message)?;
    assert!(!absent.existing);
    assert_eq!(
        absent.manifest_path(),
        scratch.file("Game").join("Game.fwks")
    );
    assert!(!scratch.file("Game").exists(), "checking makes nothing");

    fs::create_dir(scratch.file("Empty"))?;
    let empty = target("Empty", parent, &[]).map_err(Problem::message)?;
    assert!(empty.existing);
    // Hidden entries count as content.
    fs::create_dir_all(scratch.file("Hidden").join(".git"))?;
    assert_eq!(target("Hidden", parent, &[]), Err(Problem::Occupied));
    fs::write(scratch.file("File"), "held")?;
    assert_eq!(target("File", parent, &[]), Err(Problem::NotFolder));

    let private = [scratch.file("state")];
    fs::create_dir(scratch.file("state"))?;
    let inside = Some(private[0].as_path());
    assert_eq!(target("Game", inside, &private), Err(Problem::Private));
    assert_eq!(target("state", parent, &private), Err(Problem::Private));
    assert!(target("Other", parent, &private).is_ok());
    Ok(())
}

const MANIFEST: &str = "frameworks-project 1\nentry graphs/main.fwdoc\n";
const PRESET: &str = "[preset.0]\nname=\"Windows\"\nplatform=\"Windows Desktop\"\nrunnable=true\nexport_filter=\"all_resources\"\ninclude_filter=\"\"\nexclude_filter=\"*.fwks,*.fwdoc,FRAMEWORKS_MIGRATION.md\"\nexport_path=\"\"\n\n[preset.0.options]\nbinary_format/architecture=\"x86_64\"\nbinary_format/embed_pck=false\n";
const FLAT: &str = "[gd_scene format=3]\n\n[node name=\"Main\" type=\"MainController\"]\n\n[node name=\"Camera2D\" type=\"Camera2D\" parent=\".\"]\nenabled = true\n";
const SPATIAL: &str = "[gd_scene format=3]\n\n[node name=\"Main\" type=\"MainController\"]\n\n[node name=\"Camera3D\" type=\"Camera3D\" parent=\".\"]\ntransform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 2, 6)\ncurrent = true\n\n[node name=\"DirectionalLight3D\" type=\"DirectionalLight3D\" parent=\".\"]\n";

#[test]
fn the_five_files_hold_exactly_these_bytes() -> Outcome {
    let scratch = Scratch::new()?;
    for (template, scene) in [
        (ProjectTemplate::Blank2D, FLAT),
        (ProjectTemplate::Blank3D, SPATIAL),
    ] {
        let place = target("My Game.v2", Some(scratch.path()), &[]).map_err(Problem::message)?;
        let made = plan(place, template, "My Game.v2", b"document".to_vec())?;
        let named = "config_version=5\n\n[application]\nconfig/name=\"My Game.v2\"\nrun/main_scene=\"res://scenes/main.tscn\"\nconfig/features=PackedStringArray(\"4.8\")\n";
        let expected = [
            ("graphs/main.fwdoc", "document"),
            ("scenes/main.tscn", scene),
            ("export_presets.cfg", PRESET),
            ("project.godot", named),
            ("My Game.v2.fwks", MANIFEST),
        ];
        let held: Vec<(&str, &str)> = made
            .all()
            .map(|output| {
                let text = std::str::from_utf8(&output.bytes);
                text.map(|text| (output.path.as_str(), text))
            })
            .collect::<Result<_, _>>()?;
        assert_eq!(held, expected);
        assert_eq!(made.expected, Expected::Absent);
        // Each folder comes after the one that holds it.
        let folders = [
            "graphs",
            "scenes",
            "assets",
            "assets/images",
            "assets/audio",
        ];
        assert_eq!(made.folders, folders);
    }
    assert!(settings("a\"b\\c").contains("config/name=\"a\\\"b\\\\c\""));
    Ok(())
}
