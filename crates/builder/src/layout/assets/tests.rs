use super::{Gap, PreviewFile, Withheld, preview_assets};
use std::fs;
use std::io;
use std::path::Path;
use std::sync::atomic::AtomicBool;

fn put(root: &Path, name: &str, text: &str) -> io::Result<()> {
    let path = root.join(name);
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(path, text)
}

fn file(path: &str) -> PreviewFile {
    PreviewFile {
        uid: String::new(),
        path: path.into(),
    }
}

/// Godot imports a file again when any file its record names is gone, so a preview goes by
/// that too.
#[test]
fn a_preview_goes_without_a_file_that_lost_part_of_its_import() -> io::Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/preview-half");
    let (project, preview) = (root.join("project"), root.join("preview"));
    if root.try_exists()? {
        fs::remove_dir_all(&root)?;
    }
    fs::create_dir_all(&preview)?;
    let record = "[remap]\n\npath.s3tc=\"res://.godot/imported/a.s3tc.ctex\"\n\
                  path.etc2=\"res://.godot/imported/a.etc2.ctex\"\n";
    put(&project, "a.png", "picture")?;
    put(&project, "a.png.import", record)?;
    put(&project, ".godot/imported/a.s3tc.ctex", "made")?;
    let stop = AtomicBool::new(false);
    let engine = Path::new("no-engine-is-run");
    let asked = [file("res://a.png")];
    let told = preview_assets(engine, Some(&project), &preview, &asked, &stop)?;
    let gap = Gap::Unimported;
    let path = "res://a.png".into();
    assert_eq!(told, [Withheld { path, gap }]);
    Ok(())
}

#[test]
fn a_preview_takes_what_a_file_needs_and_nothing_with_code() -> io::Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/preview-assets");
    let (project, preview) = (root.join("project"), root.join("preview"));
    if root.try_exists()? {
        fs::remove_dir_all(&root)?;
    }
    fs::create_dir_all(&preview)?;
    let record = "[remap]\n\npath=\"res://.godot/imported/a.ctex\"\n";
    put(&project, "art/a.png", "picture")?;
    put(&project, "art/a.png.import", record)?;
    put(&project, ".godot/imported/a.ctex", "made")?;
    put(&project, "raw.png", "never imported")?;
    let scripted = "[gd_resource type=\"Resource\"]\n\n[ext_resource type=\"Script\" path=\"res://tool.gd\" id=\"1\"]\n";
    put(&project, "scripted.tres", scripted)?;
    put(&project, "tool.gd", "extends Resource\n")?;
    let names = [
        "res://art/a.png",
        "res://raw.png",
        "res://scripted.tres",
        "res://gone.png",
    ];

    // A binary theme with a script is told apart by how it starts, and never reaches the engine.
    put(&project, "scripted.theme", "RSRC with a GDScript in it")?;
    put(&project, "packed.theme", "RSCC cannot be looked into")?;
    let files: Vec<PreviewFile> = names.iter().map(|name| file(name)).collect();
    let stop = AtomicBool::new(false);
    let engine = Path::new("no-engine-is-run");
    let told = preview_assets(engine, Some(&project), &preview, &files, &stop)?;

    let gap = |path: &str, gap| Withheld {
        path: path.into(),
        gap,
    };
    let expected = [
        gap("res://raw.png", Gap::Unimported),
        gap("res://scripted.tres", Gap::Code),
        gap("res://gone.png", Gap::Absent),
    ];
    assert_eq!(told, expected);
    for held in ["art/a.png", "art/a.png.import", ".godot/imported/a.ctex"] {
        assert!(preview.join(held).is_file(), "{held}");
    }
    assert!(!preview.join("scripted.tres").exists());
    assert!(!preview.join("tool.gd").exists());
    let without = preview_assets(engine, None, &preview, &[file("res://art/a.png")], &stop)?;
    assert_eq!(without, [gap("res://art/a.png", Gap::Absent)]);
    let binary = [file("res://scripted.theme"), file("res://packed.theme")];
    let told = preview_assets(engine, Some(&project), &preview, &binary, &stop)?;
    assert_eq!(
        told,
        [
            gap("res://scripted.theme", Gap::Code),
            gap("res://packed.theme", Gap::Code),
        ]
    );
    assert!(!preview.join("scripted.theme").exists());
    Ok(())
}
