use super::scan::{Class, scan};
use super::{Handwritten, MODULES, rust_modules};
use crate::store::StoreError;
use std::fs;
use std::path::{Path, PathBuf};

type Outcome = Result<(), Box<dyn std::error::Error>>;

/// A project folder of this test with the module files `files`.
fn project(name: &str, files: &[(&str, &str)]) -> Result<PathBuf, std::io::Error> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
    let root = root.join(["builder-unit-modules-", name].concat());
    match fs::remove_dir_all(&root) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    fs::create_dir_all(root.join(MODULES))?;
    for (file, text) in files {
        let path = root.join(MODULES).join(file);
        fs::create_dir_all(path.parent().map_or(root.as_path(), |held| held))?;
        fs::write(path, text)?;
    }
    Ok(root)
}

fn said(project: &Path) -> String {
    match Handwritten::gather(project) {
        Err(StoreError::Modules(said)) => said,
        Err(error) => error.to_string(),
        Ok(_) => String::from("accepted"),
    }
}

#[test]
fn classes_are_read_past_comments_literals_and_renames() {
    let source = r##"
// #[derive(GodotClass)] struct Commented;
/* /* nested */ #[derive(GodotClass)] struct AlsoCommented; */
const TEXT: &str = "#[derive(GodotClass)] struct Quoted;";
const RAW: &str = r#"#[derive(GodotClass)] struct "Raw";"#;
fn keeps<'a>(held: &'a str) -> char { let _ = held; '"' }
#[derive(Debug, GodotClass)]
#[class(init, base=Node)]
pub(crate) struct Plain {
    #[var(rename = speed)]
    base: Base<Node>,
}
#[derive(godot::register::GodotClass)]
#[class(no_init, rename = Shown)]
struct r#Hidden;
#[derive(Clone)]
struct NotOne;
#[gdextension]
"##;
    let found = scan(source);
    let classes = [("Plain", 9), ("Shown", 15)].map(|(name, line)| Class {
        name: name.into(),
        line,
    });
    assert_eq!(found.classes, classes);
    assert_eq!(found.registers, Some(18));
}

#[test]
fn the_modules_are_the_files_and_the_folders_with_a_root() -> Outcome {
    let root = project(
        "listed",
        &[
            ("combat.rs", ""),
            ("world/mod.rs", "mod part;"),
            ("world/part.rs", ""),
            ("notes/readme.txt", ""),
            (".hidden.rs", ""),
        ],
    )?;
    let names: Vec<String> = rust_modules(&root)?
        .into_iter()
        .map(|module| module.name)
        .collect();
    assert_eq!(names, ["combat", "world"]);
    let held = Handwritten::gather(&root)?.ok_or("no modules")?;
    let declared = held.declarations()?;
    assert!(
        declared.contains("rust_modules/combat.rs\"]\n    pub mod r#combat;"),
        "{declared}"
    );
    assert!(declared.contains("rust_modules/world/mod.rs"), "{declared}");
    assert!(held.unchanged()?);
    fs::write(root.join(MODULES).join("world/part.rs"), "// edited")?;
    assert!(!held.unchanged()?);
    let edited = Handwritten::gather(&root)?.ok_or("no modules")?;
    assert_ne!(held.joined(1), edited.joined(1));
    Ok(())
}

#[test]
fn what_cannot_be_a_module_is_refused_and_an_empty_folder_adds_nothing() -> Outcome {
    let empty = project("empty", &[])?;
    assert!(Handwritten::gather(&empty)?.is_none());
    for (name, files, why) in [
        ("hyphen", &[("a-b.rs", "")][..], "named with letters"),
        ("reserved", &[("self.rs", "")], "named with letters"),
        ("twice", &[("a.rs", ""), ("a/mod.rs", "")], "two modules"),
        ("root", &[("mod.rs", "")], "no root file"),
        ("orphan", &[("part/held.rs", "")], "has no mod.rs"),
    ] {
        let root = project(name, files)?;
        let said = said(&root);
        assert!(said.contains(why), "{name}: {said}");
    }
    Ok(())
}
