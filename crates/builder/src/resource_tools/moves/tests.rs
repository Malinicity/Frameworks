use super::*;
use std::io;

type Made<T> = Result<T, Box<dyn std::error::Error>>;

fn project(name: &str, files: &[(&str, &str)]) -> Made<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(name);
    match fs::remove_dir_all(&root) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    for (file, text) in files {
        let path = root.join(file);
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(path, text)?;
    }
    Ok(root)
}

fn pair(from: &str, to: &str) -> Vec<(String, String)> {
    vec![(from.to_owned(), to.to_owned())]
}

#[test]
fn a_file_moves_with_the_sidecars_that_exist_beside_it() -> Made<()> {
    let root = project(
        "builder-unit-moves-sidecars",
        &[
            ("a/one.png", "pixels"),
            ("a/one.png.import", "uid=\"uid://abc\"\n"),
            ("a/one.png.uid", "uid://abc\n"),
            ("b/keep.txt", ""),
        ],
    )?;
    let rows = expand(
        &root,
        &pair("res://a/one.png", "res://b/one.png"),
        &AtomicBool::new(false),
    )?;
    let names: Vec<(&str, &str)> = rows
        .iter()
        .map(|row| (row.from.as_str(), row.to.as_str()))
        .collect();
    assert_eq!(
        names,
        [
            ("a/one.png", "b/one.png"),
            ("a/one.png.import", "b/one.png.import"),
            ("a/one.png.uid", "b/one.png.uid"),
        ]
    );
    for row in &rows {
        assert_eq!(ready(&root, row), Ok(()));
    }
    Ok(())
}

#[test]
fn what_is_in_the_way_stops_the_plan_whole() -> Made<()> {
    let root = project(
        "builder-unit-moves-refused",
        &[
            ("a/one.png", "pixels"),
            ("b/one.png", "someone else's"),
            ("b/two.png.import", "orphan"),
            ("a/two.png", "pixels"),
        ],
    )?;
    let cancel = AtomicBool::new(false);
    let taken = expand(&root, &pair("res://a/one.png", "res://b/one.png"), &cancel);
    assert!(taken.is_err_and(|why| why.contains("already")));
    let orphan = expand(&root, &pair("res://a/two.png", "res://b/two.png"), &cancel);
    assert!(orphan.is_err_and(|why| why.contains("already")));
    let sidecar = expand(
        &root,
        &pair("res://a/one.png.import", "res://b/x.import"),
        &cancel,
    );
    assert!(sidecar.is_err_and(|why| why.contains("primary")));
    let climbing = expand(&root, &pair("res://a/one.png", "res://../x.png"), &cancel);
    assert!(climbing.is_err());
    let hidden = expand(
        &root,
        &pair("res://a/one.png", "res://.godot/x.png"),
        &cancel,
    );
    assert!(hidden.is_err());
    let case = expand(&root, &pair("res://a/one.png", "res://a/ONE.png"), &cancel);
    assert!(case.is_err());
    Ok(())
}

#[test]
fn a_file_another_names_stays_where_it_is() -> Made<()> {
    let root = project(
        "builder-unit-moves-named",
        &[
            ("a/one.png", "pixels"),
            (
                "c/scene.tscn",
                "[gd_scene format=3]\n[ext_resource type=\"Texture2D\" path=\"res://a/one.png\" id=\"1\"]\n",
            ),
            ("b/keep.txt", ""),
        ],
    )?;
    let cancel = AtomicBool::new(false);
    let named = expand(&root, &pair("res://a/one.png", "res://b/one.png"), &cancel);
    assert!(named.is_err_and(|why| why.contains("res://c/scene.tscn refers to")));
    Ok(())
}

#[test]
fn a_relative_reference_must_mean_the_same_after_the_move() -> Made<()> {
    let root = project(
        "builder-unit-moves-relative",
        &[
            (
                "a/scene.tscn",
                "[gd_scene format=3]\n[ext_resource type=\"Texture2D\" path=\"one.png\" id=\"1\"]\n",
            ),
            ("a/one.png", "pixels"),
            ("b/keep.txt", ""),
        ],
    )?;
    let cancel = AtomicBool::new(false);
    let moved = expand(
        &root,
        &pair("res://a/scene.tscn", "res://b/scene.tscn"),
        &cancel,
    );
    assert!(moved.is_err_and(|why| why.contains("relative reference")));
    Ok(())
}

#[test]
fn a_row_is_refused_when_the_file_changed_after_it_was_seen() -> Made<()> {
    let root = project(
        "builder-unit-moves-changed",
        &[("a/one.png", "pixels"), ("b/keep.txt", "")],
    )?;
    let rows = expand(
        &root,
        &pair("res://a/one.png", "res://b/one.png"),
        &AtomicBool::new(false),
    )?;
    let row = rows.first().ok_or("no row")?;
    fs::write(root.join("a/one.png"), "other pixels")?;
    assert!(ready(&root, row).is_err_and(|why| why.contains("changed since")));
    fs::write(root.join("a/one.png"), "pixels")?;
    fs::write(root.join("b/one.png"), "arrived late")?;
    assert!(ready(&root, row).is_err_and(|why| why.contains("occupied")));
    Ok(())
}
