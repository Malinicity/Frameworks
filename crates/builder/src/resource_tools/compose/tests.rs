use super::*;
use crate::resource_tools::scratch::tests::folders;

type Made<T> = Result<T, Box<dyn std::error::Error>>;

fn instance(path: &str) -> SceneEdit {
    SceneEdit::Instance {
        parent: ".".into(),
        name: "Part".into(),
        scene: path.into(),
    }
}

fn resource(path: &str) -> SceneEdit {
    SceneEdit::Set {
        node: ".".into(),
        property: "held".into(),
        value: PropertyValue::Resource(path.into()),
    }
}

#[cfg(windows)]
#[test]
fn a_scene_is_composed_only_in_the_case_the_disk_spells_it() -> Made<()> {
    let (project, _) = folders(
        "builder-unit-compose-scene-case",
        &[("Levels/Top.tscn", "[gd_scene format=3]\n")],
    )?;
    let admitted = |scene: &str| {
        let request = Composition {
            root: &project,
            engine: None,
            project: &project,
            scene,
            edits: &[],
        };
        admit(&request, &Scenes::default())
    };
    assert_eq!(admitted("res://Levels/Top.tscn"), Ok(()));
    // One that is not there is judged by its folders.
    assert_eq!(admitted("res://Levels/New.tscn"), Ok(()));
    for path in [
        "res://Levels/top.tscn",
        "res://levels/Top.tscn",
        "res://levels/New.tscn",
    ] {
        let scene = path.to_owned();
        assert_eq!(admitted(path), Err(Refusal::NotAScene { scene }));
    }
    Ok(())
}

/// The engine has no class of a library that was never built, so the refusal
/// says how one gets there.
#[test]
fn a_class_the_engine_has_not_yet_says_to_build() {
    let refused = Refusal::UnknownClass {
        class: "AbilitySystemComponent".into(),
    };
    let told = refused.to_string();
    assert_eq!(
        told,
        "No node can be made of AbilitySystemComponent; a class of the game, of Frameworks \
         or of an extension is there once the project is built"
    );
}

/// What a record says the engine made has to be there, whatever the ending of its source: the
/// same rule a preview goes by.
#[test]
fn a_file_whose_import_is_gone_is_refused_whatever_its_ending() -> Made<()> {
    let (project, _) = folders(
        "builder-unit-compose-unmade",
        &[
            ("m.blend", "BLENDER"),
            (
                "m.blend.import",
                "[remap]\npath=\"res://.godot/imported/m.scn\"\n",
            ),
        ],
    )?;
    let edits = [instance("res://m.blend")];
    let request = Composition {
        root: &project,
        engine: None,
        project: &project,
        scene: "res://top.tscn",
        edits: &edits,
    };
    let path = "res://m.blend".into();
    assert_eq!(
        admit(&request, &Scenes::default()),
        Err(Refusal::NotImported { path })
    );
    Ok(())
}

/// Windows finds a file by any case; an exported game does not.
#[test]
fn a_file_is_admitted_only_in_the_case_the_disk_spells_it() -> Made<()> {
    let (project, _) = folders(
        "builder-unit-compose-case",
        &[
            ("Parts/Part.tscn", "[gd_scene format=3]\n"),
            ("Parts/Held.tres", "[gd_resource format=3]\n"),
        ],
    )?;
    let admitted = |edit: SceneEdit| {
        let request = Composition {
            root: &project,
            engine: None,
            project: &project,
            scene: "res://top.tscn",
            edits: &[edit],
        };
        admit(&request, &Scenes::default())
    };
    assert_eq!(admitted(instance("res://Parts/Part.tscn")), Ok(()));
    assert_eq!(admitted(resource("res://Parts/Held.tres")), Ok(()));
    for path in ["res://Parts/part.tscn", "res://parts/Part.tscn"] {
        let scene = path.to_owned();
        assert_eq!(admitted(instance(path)), Err(Refusal::NotAScene { scene }));
    }
    for path in ["res://Parts/held.tres", "res://parts/Held.tres"] {
        let refused = Err(Refusal::NotAResource { path: path.into() });
        assert_eq!(admitted(resource(path)), refused);
    }
    Ok(())
}
