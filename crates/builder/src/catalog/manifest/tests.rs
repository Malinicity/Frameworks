//! What a manifest is taken for, and every reason it is refused with its file.

use super::gather;
use crate::store::StoreError;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use visual::catalog::{
    Availability, Catalog, Entry, Form, Owner, Parameter, Slot, Type, Unavailable,
};
use visual::graph::DataType;
use visual::semantic::{Holding, NativeSort, Passing, Receiver};

type Outcome = Result<(), Box<dyn std::error::Error>>;

const ENGINE: &str = "Godot Engine v4.8-stable (official)";

const HEAD: &str = "[extension]\nidentity=\"acme.items\"\nprovenance=\"https://example.com/items\"\nversion=\"1.2\"\ncompatibility_minimum=\"4.8\"\n";

const NOTES: &str = "; notes\n[class name=\"Inventory\"]\nlabel=\"Inventory\"\ncategory=\"Acme/Items\"\nhelp=\"Holds \\\"items\\\".\"\n\n[member class=\"Inventory\" name=\"count\"]\nlabel=\"Count items\"\nsignature=\"(String) -> i64\"\neffect=\"read-only\"\npin/item=\"A registered item.\"\n";

fn project(name: &str, files: &[(&str, &str)]) -> std::io::Result<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/extension-manifests")
        .join(name);
    match fs::remove_dir_all(&root) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    fs::create_dir_all(root.join("addons/a"))?;
    fs::write(root.join("addons/a/a.gdextension"), "[libraries]\n")?;
    for (file, text) in files {
        fs::write(root.join("addons/a").join(file), text)?;
    }
    Ok(root)
}

/// The classes of a project: one an extension adds and one of the engine.
fn catalog() -> Result<Catalog, &'static str> {
    let entry = |name: &str, availability, form| Entry {
        name: name.into(),
        revision: 7,
        form,
        availability,
        help: "From the engine.".into(),
    };
    let count = Form::Method {
        receiver: Receiver::Instance,
        overridable: false,
        dynamic: false,
        reads: false,
        inputs: vec![Parameter {
            name: "item".into(),
            slot: Slot {
                ty: Type::Plain(DataType::Text),
                passing: Passing::Natural,
            },
            default: None,
        }],
        output: Some(Slot {
            ty: Type::Plain(DataType::Integer),
            passing: Passing::Natural,
        }),
    };
    let hidden = Form::Signal {
        parameters: Vec::new(),
    };
    let owner = |name: &str, sort, members| Owner {
        name: name.into(),
        sort,
        holding: Holding::Identity,
        lineage: Vec::new(),
        required: Vec::new(),
        creatable: false,
        availability: Availability::Available,
        help: Box::default(),
        members,
    };
    let added = NativeSort::Script {
        uid: Box::default(),
        path: Box::default(),
        engine: "Node".into(),
    };
    let members = vec![
        entry("count", Availability::Available, count),
        entry(
            "raw",
            Availability::Unavailable(Unavailable::Untyped),
            hidden,
        ),
    ];
    let owners = vec![
        owner("Inventory", added, members),
        owner("Node", NativeSort::Class, Vec::new()),
    ];
    Catalog::new(ENGINE, owners, Vec::new()).ok_or("no catalog")
}

/// Everything a refresh asks of the manifests, with the catalog it would keep.
fn taken(root: &Path, engine: &str) -> Result<Catalog, String> {
    let told = |error: StoreError| error.to_string();
    let found = gather(root, &AtomicBool::new(false)).map_err(told)?;
    found.admit(engine).map_err(told)?;
    found.annotate(catalog()?).map_err(told)
}

/// Why `text` as the manifest of the project is refused; it must name the file and `said`.
fn refused(name: &str, text: &str, said: &[&str]) -> Outcome {
    let root = project(name, &[("a.fwext", text)])?;
    let Err(why) = taken(&root, ENGINE) else {
        return Err(["nothing was refused: ", name].concat().into());
    };
    for part in said.iter().chain(&["addons/a/a.fwext"]) {
        assert!(why.contains(part), "{name}: {why}");
    }
    Ok(())
}

#[test]
fn notes_go_to_the_help_and_change_nothing_else() -> Outcome {
    let text = [HEAD, NOTES].concat();
    let root = project("taken", &[("a.fwext", &text)])?;
    let found = taken(&root, ENGINE)?;
    let owner = found.owner("Inventory").ok_or("no class")?;
    for part in ["Category: Acme/Items", "Holds \"items\".", "acme.items 1.2"] {
        assert!(owner.help.contains(part), "{}", owner.help);
    }
    let entry = owner.named("count").next().ok_or("no member")?;
    for part in [
        "Count items",
        "calls are still treated as writing",
        "Pin item: A registered item.",
        "https://example.com/items",
        "From the engine.",
    ] {
        assert!(entry.help.contains(part), "{}", entry.help);
    }
    let before = catalog()?;
    let was = before.owner("Inventory").ok_or("no class")?;
    let was = was.named("count").next().ok_or("no member")?;
    assert_eq!(entry.revision, was.revision);
    assert_eq!(entry.form, was.form, "a declared effect changes no call");
    Ok(())
}

#[test]
fn the_documented_example_is_taken() -> Outcome {
    let document = include_str!("../../../../../docs/llms.md");
    let (_, rest) = document.split_once("\n```ini").ok_or("no example")?;
    let (_, rest) = rest.split_once('\n').ok_or("no example")?;
    let (example, _) = rest.split_once("\n```").ok_or("the example does not end")?;
    let root = project("documented", &[("a.fwext", example)])?;
    let found = taken(&root, ENGINE)?;
    let owner = found.owner("Inventory").ok_or("no class")?;
    let entry = owner.named("count").next().ok_or("no member")?;
    for part in [
        "Count items",
        "Pin item: A registered item.",
        "acme.items 1.2",
    ] {
        assert!(entry.help.contains(part), "{}", entry.help);
    }
    Ok(())
}

#[test]
fn a_project_without_manifests_is_left_as_it_is() -> Outcome {
    let root = project("none", &[])?;
    assert_eq!(taken(&root, "4.8")?, catalog()?);
    Ok(())
}

#[test]
fn another_manifest_is_another_cache_identity() -> Outcome {
    let idle = AtomicBool::new(false);
    let root = project("digest", &[])?;
    let none = gather(&root, &idle)?.digest();
    fs::write(root.join("addons/a/a.fwext"), HEAD)?;
    let head = gather(&root, &idle)?.digest();
    fs::write(root.join("addons/a/a.fwext"), [HEAD, NOTES].concat())?;
    let noted = gather(&root, &idle)?.digest();
    assert!(none != head && head != noted && none != noted);
    Ok(())
}

#[test]
fn what_is_malformed_or_unknown_is_refused_with_its_line() -> Outcome {
    let cases: [(&str, &str, &str); 11] = [
        (
            "section",
            "[template name=\"x\"]\n",
            "unknown section: template",
        ),
        (
            "field",
            "[class name=\"Inventory\"]\ncode=\"x\"\n",
            "unknown: code",
        ),
        (
            "attribute",
            "[class name=\"Inventory\" run=\"x\"]\n",
            "unknown: run",
        ),
        (
            "twice",
            "[class name=\"Inventory\"]\nlabel=\"a\"\nlabel=\"b\"\n",
            "written twice",
        ),
        ("unquoted", "[class name=\"Inventory\"]\nlabel=a\n", "label"),
        (
            "trailing",
            "[class name=\"Inventory\"]\nlabel=\"a\" \"b\"\n",
            "label",
        ),
        (
            "after",
            "[class name=\"Inventory\"] help=\"x\"\n",
            "after a section header",
        ),
        (
            "open",
            "[class name=\"Inventory\"]\nhelp=\"x\n",
            "cannot be read",
        ),
        (
            "effect",
            "[member class=\"Inventory\" name=\"count\"]\neffect=\"pure\"\n",
            "effect",
        ),
        (
            "comment",
            "[class name=\"Inventory\"]\nlabel=\"a\" ; no\n",
            "label",
        ),
        (
            "head",
            "[extension]\nidentity=\"b\"\n",
            "missing: provenance",
        ),
    ];
    for (name, text, why) in cases {
        refused(name, &[HEAD, text].concat(), &[why])?;
    }
    refused("empty", "", &["missing: [extension]", ":1"])?;
    refused(
        "outside",
        "identity=\"a\"\n",
        &["outside every section", ":1"],
    )?;
    let unknown = [HEAD, "[class name=\"Inventory\"]\ncode=\"x\"\n"].concat();
    refused("line", &unknown, &[":7"])
}

#[test]
fn an_injected_name_or_path_is_refused() -> Outcome {
    for (name, identity) in [
        ("climbs", "../../evil"),
        ("separator", "a/b"),
        ("punctuation", "a:b"),
        ("dots", "a..b"),
    ] {
        let text = HEAD.replace("acme.items", identity);
        refused(name, &text, &["identity"])?;
    }
    for (name, header) in [
        ("class-path", "[class name=\"../Inventory\"]\n"),
        ("class-code", "[class name=\"Inventory::drop(x)\"]\n"),
        (
            "member-code",
            "[member class=\"Inventory\" name=\"count();\"]\n",
        ),
    ] {
        refused(name, &[HEAD, header].concat(), &["name"])?;
    }
    let pin = "[member class=\"Inventory\" name=\"count\"]\npin/../x=\"y\"\n";
    refused("pin-path", &[HEAD, pin].concat(), &["unknown: pin/../x"])
}

#[test]
fn what_the_engine_does_not_report_is_refused() -> Outcome {
    let cases: [(&str, &str, &str); 8] = [
        (
            "class",
            "[class name=\"Missing\"]\n",
            "unknown class Missing",
        ),
        (
            "engine-class",
            "[class name=\"Node\"]\n",
            "unknown class Node",
        ),
        (
            "member",
            "[member class=\"Inventory\" name=\"add\"]\n",
            "unknown member Inventory.add",
        ),
        (
            "drift",
            "[member class=\"Inventory\" name=\"count\"]\nsignature=\"(i64) -> i64\"\n",
            "reports (String) -> i64",
        ),
        (
            "no-result",
            "[member class=\"Inventory\" name=\"count\"]\nsignature=\"(String) -> void\"\n",
            "signature of Inventory.count",
        ),
        (
            "pin",
            "[member class=\"Inventory\" name=\"count\"]\npin/amount=\"x\"\n",
            "unknown pin amount",
        ),
        (
            "unusable",
            "[member class=\"Inventory\" name=\"raw\"]\nsignature=\"()\"\n",
            "cannot use this member",
        ),
        (
            "repeated",
            "[class name=\"Inventory\"]\n[class name=\"Inventory\"]\n",
            "annotated twice",
        ),
    ];
    for (name, text, why) in cases {
        refused(name, &[HEAD, text].concat(), &[why])?;
    }
    Ok(())
}

#[test]
fn a_manifest_without_its_extension_or_dependency_is_refused() -> Outcome {
    let root = project("orphan", &[("b.fwext", HEAD)])?;
    let why = taken(&root, ENGINE).err().ok_or("nothing was refused")?;
    assert!(
        why.contains("addons/a/b.fwext") && why.contains("is missing"),
        "{why}"
    );
    let needs = [HEAD, "dependencies=PackedStringArray(\"acme.core\")\n"].concat();
    refused("alone", &needs, &["missing dependency acme.core", ":6"])
}

#[test]
fn a_dependency_must_be_new_enough() -> Outcome {
    let core = HEAD.replace("acme.items", "acme.core");
    let needs = |low: &str| {
        let line = ["dependencies=PackedStringArray(\"acme.core>=", low, "\")\n"].concat();
        [HEAD, &line].concat()
    };
    for (name, low, serves) in [("served", "1.2", true), ("old", "1.3", false)] {
        let text = needs(low);
        let root = project(name, &[("a.fwext", &text), ("core.fwext", &core)])?;
        fs::write(root.join("addons/a/core.gdextension"), "[libraries]\n")?;
        let found = taken(&root, ENGINE);
        assert_eq!(found.is_ok(), serves, "{found:?}");
        if let Err(why) = found {
            assert!(why.contains("incompatible version of acme.core"), "{why}");
        }
    }
    let twice = [("a.fwext", HEAD), ("b.fwext", HEAD)];
    let root = project("same", &twice)?;
    fs::write(root.join("addons/a/b.gdextension"), "[libraries]\n")?;
    let why = taken(&root, ENGINE).err().ok_or("nothing was refused")?;
    assert!(
        why.contains("two manifests") && why.contains("b.fwext"),
        "{why}"
    );
    Ok(())
}

#[test]
fn an_engine_outside_the_declared_range_is_refused() -> Outcome {
    let later = HEAD.replace("minimum=\"4.8\"", "minimum=\"4.9\"");
    refused(
        "early",
        &later,
        &["incompatible version of the engine", "4.9"],
    )?;
    let earlier = HEAD.replace("minimum=\"4.8\"", "minimum=\"4.0\"");
    let capped = [&earlier, "compatibility_maximum=\"4.7\"\n"].concat();
    refused(
        "late",
        &capped,
        &["incompatible version of the engine", "4.7"],
    )?;
    // A maximum of two numbers admits every patch of it.
    let text = [HEAD, "compatibility_maximum=\"4.8\"\n"].concat();
    let root = project("patch", &[("a.fwext", &text)])?;
    assert!(
        gather(&root, &AtomicBool::new(false))?
            .admit("Godot Engine v4.8.3-stable")
            .is_ok()
    );
    let why = taken(&root, "Another engine")
        .err()
        .ok_or("nothing was refused")?;
    assert!(why.contains("not known"), "{why}");
    Ok(())
}

#[test]
fn a_manifest_too_large_or_cancelled_is_not_read() -> Outcome {
    let large = [HEAD, &"; x\n".repeat(1 << 17)].concat();
    refused("large", &large, &["larger than allowed"])?;
    let root = project("cancelled", &[("a.fwext", HEAD)])?;
    assert!(gather(&root, &AtomicBool::new(true)).is_err());
    Ok(())
}
