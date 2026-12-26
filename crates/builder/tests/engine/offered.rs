//! What the catalog never offers, and what it reads of the extensions of a project.

use super::{catalog, root};
use crate::support::Outcome;
use std::fs;
use std::sync::atomic::AtomicBool;
use visual::catalog::{Availability, Catalog, Form, Unavailable};
use visual::semantic::NativeSort;

/// Classes that load, edit or run code of a scripting language.
const SCRIPTING: [&str; 11] = [
    "Script",
    "GDScript",
    "Expression",
    "GDScriptLanguageProtocol",
    "GDScriptSyntaxHighlighter",
    "GDScriptWorkspace",
    "EditorScript",
    "EditorScriptPicker",
    "ScriptCreateDialog",
    "ScriptEditor",
    "ScriptLanguageExtension",
];

/// Methods that assign or run such code, or take or give one of its types.
const OF_SCRIPTING: [(&str, &str); 6] = [
    ("Object", "set_script"),
    ("Object", "get_script"),
    (
        "AnimationNodeStateMachineTransition",
        "set_advance_expression",
    ),
    ("Engine", "register_script_language"),
    ("EditorInterface", "edit_script"),
    ("EditorInterface", "get_script_editor"),
];

/// Nothing that runs or loads code of a scripting language is offered.
pub fn offers_no_scripting(catalog: &Catalog) -> Outcome {
    let scripting = Availability::Unavailable(Unavailable::Scripting);
    for class in SCRIPTING {
        let owner = catalog.owner(class).ok_or("a class is not listed")?;
        assert_eq!(owner.availability, scripting, "{class}");
        assert!(!owner.creatable, "{class}");
        assert!(catalog.offer_class(class).is_none(), "{class}");
        let mut members = owner.members.iter();
        assert!(
            members.all(|held| catalog.offer(owner, held).is_none()),
            "{class}"
        );
    }
    for (class, name) in OF_SCRIPTING {
        let found = catalog.member(class, name, |form| matches!(form, Form::Method { .. }));
        let (owner, entry) = found.ok_or("a refused method is not listed")?;
        assert!(catalog.offer(owner, entry).is_none(), "{class}.{name}");
    }
    // The expression of a transition is not reached as a property either.
    let property = |form: &Form| matches!(form, Form::Property { .. });
    let found = catalog.member(
        "AnimationNodeStateMachineTransition",
        "advance_expression",
        property,
    );
    let (owner, entry) = found.ok_or("a refused property is not listed")?;
    assert!(catalog.offer(owner, entry).is_none());
    Ok(())
}

/// What a build is held to after the classes were read: the manifests are those of now, checked
/// against what the engine reports of the extensions as they are now.
#[test]
#[ignore = "asks the engine what the extensions of a project add"]
fn a_build_refuses_manifests_that_no_longer_hold() -> Outcome {
    let project = root().join("manifest-build");
    crate::launch::clear(&project)?;
    fs::create_dir_all(&project)?;
    fs::write(project.join("project.godot"), "config_version=5\n")?;
    crate::fixtures::place(&project)?;
    fs::remove_dir_all(project.join(".godot"))?;
    let store = root().join("manifest-build-store");
    crate::launch::clear(&store)?;
    let idle = AtomicBool::new(false);
    let asked = (project.as_path(), [].as_slice());
    let checked = || builder::checked_classes(&store, None, asked, &idle);
    let stored = || builder::stored_classes(&store, asked, None, &idle);
    let manifest = project.join("fixtures/frameworks_fixtures.fwext");
    let head = "[extension]\nidentity=\"frameworks.fixtures\"\nprovenance=\"tests\"\nversion=\"1\"\ncompatibility_minimum=\"4.8\"\n";
    let member = "[member class=\"Mark\" name=\"made_count\"]\nsignature=";
    let declared = [head, member, "\"() -> i64\"\n"].concat();
    let refused = |what: &str| -> Outcome {
        let why = checked().err().ok_or("nothing was refused")?.to_string();
        assert!(why.contains(what), "{why}");
        assert!(why.contains("frameworks_fixtures.fwext"), "{why}");
        Ok(())
    };
    // Never synchronised: the engine is asked, and what holds passes and is kept.
    fs::write(&manifest, &declared)?;
    let first = checked()?.ok_or("no classes")?;
    assert!(first.owner("Mark").is_some());
    assert!(stored().as_ref() == Some(&first));
    // Unchanged passes.
    assert!(checked()?.as_ref() == Some(&first));
    // Changed to what the engine does not report, twice: a refusal is not kept.
    fs::write(&manifest, [head, member, "\"() -> bool\"\n"].concat())?;
    refused("the signature of Mark.made_count")?;
    refused("the engine reports () -> i64")?;
    let unknown = [head, "[member class=\"Mark\" name=\"missing\"]\n"].concat();
    fs::write(&manifest, unknown)?;
    refused("unknown member Mark.missing")?;
    fs::write(&manifest, [declared.as_str(), "[nonsense]\n"].concat())?;
    refused("frameworks_fixtures.fwext:8")?;
    // Removed after the classes were read, until a synchronisation accepts it.
    fs::remove_file(&manifest)?;
    refused("removed")?;
    let engine = catalog()?;
    builder::refresh_classes(&store, None, asked, &engine, &idle)?;
    assert!(checked()?.is_some());
    // Another library under the same name is asked again before its manifest is believed.
    fs::write(&manifest, &declared)?;
    let library = project.join("fixtures/libframeworks_fixtures.so");
    let mut bytes = fs::read(&library)?;
    bytes.push(0);
    fs::write(&library, bytes)?;
    assert!(stored().is_none());
    assert!(checked()?.is_some());
    assert!(stored().is_some());
    fs::write(&library, "not a library")?;
    let why = checked().err().ok_or("nothing was refused")?.to_string();
    assert!(why.contains("did not load"), "{why}");
    Ok(())
}

/// The catalog operation on a real project: the classes its libraries add are
/// read, those of the adapter and of the document are not, and the project is
/// never opened.
#[test]
#[ignore = "asks the engine what the extensions of a project add"]
fn the_classes_of_the_extensions_of_a_project_are_read_without_opening_it() -> Outcome {
    let engine = catalog()?;
    let project = root().join("extensions");
    crate::launch::clear(&project)?;
    fs::create_dir_all(&project)?;
    fs::write(project.join("project.godot"), "config_version=5\n")?;
    crate::fixtures::place(&project)?;
    // Only the descriptor tells what to load: the engine never opened this one.
    fs::remove_dir_all(project.join(".godot"))?;
    let store = root().join("extensions-store");
    let idle = AtomicBool::new(false);
    let ours = [String::from("MatchMain")];
    let found = builder::refresh_classes(&store, None, (&project, &ours), &engine, &idle)?;
    let mark = found.catalog.owner("Mark").ok_or("a class is missing")?;
    assert!(
        matches!(&mark.sort, NativeSort::Script { path, engine, .. } if path.is_empty() && &**engine == "Node"),
        "{:?}",
        mark.sort
    );
    for absent in ["MatchMain", "FrameworksRun", "FrameworksBridge", "Node"] {
        assert!(found.catalog.owner(absent).is_none(), "{absent}");
    }
    assert!(!project.join(".godot").exists(), "the project was opened");
    let asked = (project.as_path(), ours.as_slice());
    let stored = || builder::stored_classes(&store, asked, None, &idle);
    assert!(stored().ok_or("nothing was kept")? == found.catalog);
    // A manifest beside the descriptor is another answer, and its words are in the help.
    let manifest = project.join("fixtures/frameworks_fixtures.fwext");
    let head = "[extension]\nidentity=\"frameworks.fixtures\"\nprovenance=\"tests\"\nversion=\"1\"\ncompatibility_minimum=\"4.8\"\n";
    fs::write(
        &manifest,
        [head, "[class name=\"Mark\"]\nlabel=\"Physics mark\"\n"].concat(),
    )?;
    assert!(stored().is_none());
    let noted = builder::refresh_classes(&store, None, asked, &engine, &idle)?;
    let help = &noted
        .catalog
        .owner("Mark")
        .ok_or("a class is missing")?
        .help;
    assert!(
        help.contains("Physics mark") && help.contains("frameworks.fixtures"),
        "{help}"
    );
    assert!(stored().ok_or("nothing was kept")? == noted.catalog);
    // What the engine does not report is refused, and names the manifest.
    fs::write(
        &manifest,
        [head, "[member class=\"Mark\" name=\"missing\"]\n"].concat(),
    )?;
    let refused = builder::refresh_classes(&store, None, asked, &engine, &idle);
    let why = refused.err().ok_or("nothing was refused")?.to_string();
    assert!(
        why.contains("unknown member Mark.missing") && why.contains(".fwext:6"),
        "{why}"
    );
    fs::remove_file(&manifest)?;
    // Another library under the same name is asked again.
    let library = project.join("fixtures/libframeworks_fixtures.so");
    let mut bytes = fs::read(&library)?;
    bytes.push(0);
    fs::write(&library, bytes)?;
    assert!(stored().is_none());
    // A library the engine cannot load is a failure, though the engine itself ends well.
    fs::write(&library, "not a library")?;
    let refused = builder::refresh_classes(&store, None, asked, &engine, &idle);
    let why = refused.err().ok_or("nothing was refused")?.to_string();
    assert!(why.contains("did not load"), "{why}");
    Ok(())
}
