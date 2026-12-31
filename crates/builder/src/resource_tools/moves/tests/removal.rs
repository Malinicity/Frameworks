use super::*;

fn asked(root: &Path, paths: &[&str]) -> Result<Removal, Kept> {
    let paths: Vec<String> = paths.iter().map(|held| (*held).to_owned()).collect();
    asset_removal(root, &paths, &AtomicBool::new(false))
}

/// Delete what `shown` said deleting `paths` takes, the copies kept under `kept`.
fn removed(root: &Path, paths: &[&str], shown: &Removal) -> Result<(), String> {
    let paths: Vec<String> = paths.iter().map(|held| (*held).to_owned()).collect();
    let (keep, stop) = (root.join("kept"), AtomicBool::new(false));
    remove_assets(root, &paths, shown, &keep, &stop)
}

/// What holds each asked file: the files that name it.
fn holders(found: &Removal) -> Vec<(&str, Vec<&str>)> {
    let held = found.used.iter().map(|used| {
        let by = used.by.iter().map(|by| by.path.as_str()).collect();
        (used.path.as_str(), by)
    });
    held.collect()
}

fn unused(root: &Path) -> Made<Vec<String>> {
    let found = unused_assets(root, &AtomicBool::new(false))?;
    Ok(found.assets.into_iter().map(|held| held.path).collect())
}

#[test]
fn every_way_of_naming_a_file_holds_it() -> Made<()> {
    let by_uid = "[gd_scene format=3]\n[ext_resource type=\"Texture2D\" \
                  uid=\"uid://held\" path=\"res://old/place.png\" id=\"1\"]\n";
    let relative = "[gd_resource type=\"Material\" format=3]\n\
                    [ext_resource type=\"Texture2D\" path=\"../art/b.png\" id=\"1\"]\n";
    let root = project(
        "builder-unit-removal-named",
        &[
            ("art/a.png", "a"),
            ("art/a.png.import", "[remap]\nuid=\"uid://held\"\n"),
            ("art/b.png", "b"),
            ("art/c.png", "c"),
            ("art/d.png", "d"),
            ("art/e.png", "e"),
            ("art/f.png", "f"),
            ("art/free.png", "free"),
            ("one.tscn", by_uid),
            ("looks/two.tres", relative),
            (
                "project.godot",
                "[application]\nconfig/icon=\"res://art/c.png\"\n",
            ),
            (
                "export_presets.cfg",
                "export_files=PackedStringArray(\"res://art/d.png\")\n",
            ),
            (
                "rust_modules/load.rs",
                "const E: &[u8] = include_bytes!(\"../art/e.png\");\n",
            ),
            (
                "addons/kit/show.gd",
                "var held = preload(\"res://art/f.png\")\n",
            ),
        ],
    )?;
    let asked = asked(
        &root,
        &[
            "res://art/a.png",
            "res://art/b.png",
            "res://art/c.png",
            "res://art/d.png",
            "res://art/e.png",
            "res://art/f.png",
            "res://art/free.png",
        ],
    )?;
    assert_eq!(
        holders(&asked),
        [
            ("res://art/a.png", vec!["res://one.tscn"]),
            ("res://art/b.png", vec!["res://looks/two.tres"]),
            ("res://art/c.png", vec!["res://project.godot"]),
            ("res://art/d.png", vec!["res://export_presets.cfg"]),
            ("res://art/e.png", vec!["res://rust_modules/load.rs"]),
            ("res://art/f.png", vec!["res://addons/kit/show.gd"]),
        ]
    );
    Ok(())
}

#[test]
fn what_is_listed_as_unused_is_named_by_nothing() -> Made<()> {
    let root = project(
        "builder-unit-removal-unused",
        &[
            ("art/used.png", "u"),
            ("art/used.png.import", "[remap]\n"),
            ("art/loose.png", "l"),
            (
                "art/loose.png.import",
                "source_file=\"res://art/loose.png\"\n",
            ),
            ("art/loose.png.bak.png", "x"),
            (
                "main.tscn",
                "[gd_scene format=3]\n[ext_resource path=\"res://art/used.png\" id=\"1\"]\n\
                 [ext_resource path=\"res://art/loose.png.bak.png\" id=\"2\"]\n",
            ),
            ("project.godot", "run/main_scene=\"res://main.tscn\"\n"),
            ("default_bus_layout.tres", "[gd_resource format=3]\n"),
            ("addons/kit/theirs.png", "t"),
            (".hidden/held.png", "h"),
            ("out/.gdignore", ""),
            ("out/kept.png", "k"),
        ],
    )?;
    assert_eq!(unused(&root)?, ["res://art/loose.png"]);
    Ok(())
}

#[test]
fn only_files_of_the_game_are_given_up() -> Made<()> {
    let root = project(
        "builder-unit-removal-theirs",
        &[
            ("addons/kit/theirs.png", "t"),
            ("frameworks/own.png", "o"),
            (".godot/imported/made.png", "m"),
            ("art/a.png.import", ""),
            ("art/a.png", "a"),
            ("graphs/main.fwdoc", ""),
            ("out/.gdignore", ""),
            ("out/kept.png", "k"),
        ],
    )?;
    for path in [
        "res://addons/kit/theirs.png",
        "res://frameworks/own.png",
        "res://.godot/imported/made.png",
        "res://art/a.png.import",
        "res://graphs/main.fwdoc",
        "res://out/kept.png",
        "res://art/../addons/kit/theirs.png",
        "art/a.png",
    ] {
        assert!(
            matches!(asked(&root, &[path]), Err(Kept::Protected(_))),
            "{path}"
        );
    }
    let missing = asked(&root, &["res://art/none.png"]);
    assert!(matches!(missing, Err(Kept::Missing(_))));
    Ok(())
}

#[test]
fn a_file_goes_with_its_sidecars_and_a_copy_stays() -> Made<()> {
    let root = project(
        "builder-unit-removal-done",
        &[
            (
                "art/a.tres",
                "[gd_resource format=3]\n[ext_resource path=\"res://art/a.png\"]\n",
            ),
            ("art/a.png", "pixels"),
            ("art/a.png.import", "[remap]\n"),
            ("art/a.png.uid", "uid://abc\n"),
            ("art/stays.txt", ""),
        ],
    )?;
    // What goes together does not hold itself.
    let both = ["res://art/a.png", "res://art/a.tres"];
    let found = asked(&root, &both)?;
    assert_eq!(holders(&found), []);
    let paths: Vec<&str> = found.files.iter().map(|held| held.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "res://art/a.png",
            "res://art/a.png.import",
            "res://art/a.png.uid",
            "res://art/a.tres",
        ]
    );
    let keep = root.join("kept");
    removed(&root, &both, &found)?;
    for gone in [
        "art/a.png",
        "art/a.png.import",
        "art/a.png.uid",
        "art/a.tres",
    ] {
        assert!(!root.join(gone).exists(), "{gone}");
        assert!(keep.join(gone).is_file(), "{gone}");
    }
    assert!(root.join("art/stays.txt").is_file());
    Ok(())
}

#[test]
fn a_file_something_names_is_never_removed() -> Made<()> {
    let root = project(
        "builder-unit-removal-refused",
        &[
            (
                "a.tres",
                "[gd_resource format=3]\n[ext_resource path=\"res://a.png\"]\n",
            ),
            ("a.png", "pixels"),
        ],
    )?;
    let found = asked(&root, &["res://a.png"])?;
    let done = removed(&root, &["res://a.png"], &found);
    assert_eq!(done, Err("res://a.png is used by res://a.tres".into()));
    assert!(root.join("a.png").is_file() && !root.join("kept").exists());
    Ok(())
}

#[test]
fn a_file_that_changed_since_it_was_seen_stays() -> Made<()> {
    let root = project(
        "builder-unit-removal-changed",
        &[("a.png", "one"), ("b.png", "two")],
    )?;
    let both = ["res://a.png", "res://b.png"];
    let found = asked(&root, &both)?;
    fs::write(root.join("b.png"), "other")?;
    assert!(removed(&root, &both, &found).is_err());
    assert!(root.join("a.png").is_file() && root.join("b.png").is_file());
    Ok(())
}

/// A model that keeps its pictures apart from it holds them until it is imported
/// again with them inside.
#[test]
fn a_picture_a_model_still_extracts_is_held_by_it() -> Made<()> {
    let extracts = "[remap]\n[params]\ngltf/embedded_image_handling=1\n";
    let root = project(
        "builder-unit-removal-model",
        &[
            ("m/tree.glb", "glTF"),
            ("m/tree.glb.import", extracts),
            ("m/tree_bark.png", "b"),
            (
                "m/rock.gltf",
                "{\"images\":[{\"uri\":\"moss%20green.png\"}]}",
            ),
            ("m/moss green.png", "g"),
        ],
    )?;
    let held = asked(&root, &["res://m/tree_bark.png", "res://m/moss green.png"])?;
    assert_eq!(
        holders(&held),
        [
            ("res://m/tree_bark.png", vec!["res://m/tree.glb"]),
            ("res://m/moss green.png", vec!["res://m/rock.gltf"]),
        ]
    );
    let inside = extracts.replace("=1", "=3");
    fs::write(root.join("m/tree.glb.import"), inside)?;
    let free = asked(&root, &["res://m/tree_bark.png"])?;
    assert_eq!(holders(&free), []);
    Ok(())
}

/// The pages of a bitmap font are named by the font, written as text or as bytes.
#[test]
fn a_bitmap_font_holds_its_pages() -> Made<()> {
    let root = project(
        "builder-unit-removal-font",
        &[
            ("ui/pixel.fnt", "page id=0 file=\"pixel_0.png\"\n"),
            ("ui/pixel_0.png", "p"),
            ("ui/raw.fnt", "BMF\u{3}\u{3}\u{8}\0\0\0raw_0.png\0"),
            ("ui/raw_0.png", "r"),
        ],
    )?;
    assert_eq!(unused(&root)?, ["res://ui/pixel.fnt", "res://ui/raw.fnt"]);
    let held = asked(&root, &["res://ui/pixel_0.png", "res://ui/raw_0.png"])?;
    assert_eq!(
        holders(&held),
        [
            ("res://ui/pixel_0.png", vec!["res://ui/pixel.fnt"]),
            ("res://ui/raw_0.png", vec!["res://ui/raw.fnt"]),
        ]
    );
    Ok(())
}

/// Nothing says what such a model extracts, so the pictures named after it stay.
#[test]
fn a_model_with_a_broken_record_keeps_its_pictures_listed_as_used() -> Made<()> {
    let root = project(
        "builder-unit-removal-broken-record",
        &[
            ("m/tree.glb", "glTF"),
            ("m/tree.glb.import", "<<<<<<< HEAD\n[remap]\n"),
            ("m/tree_bark.png", "b"),
            ("m/stone.png", "s"),
        ],
    )?;
    assert_eq!(unused(&root)?, ["res://m/stone.png"]);
    let held = asked(&root, &["res://m/tree_bark.png"])?;
    assert_eq!(
        holders(&held),
        [("res://m/tree_bark.png", vec!["res://m/tree.glb"])]
    );
    Ok(())
}

#[test]
fn a_binary_resource_holds_what_it_names_and_what_it_hides() -> Made<()> {
    let root = project(
        "builder-unit-removal-binary",
        &[
            ("a.png", "a"),
            ("a.png.import", "[remap]\nuid=\"uid://b\"\n"),
            ("b.png", "b"),
            ("free.png", "f"),
            ("named.res", "RSRC\0\0res://b.png\0"),
        ],
    )?;
    // The number of `uid://b`, as a binary resource writes it.
    let mut by_number = b"RSRC".to_vec();
    by_number.extend(1_i64.to_le_bytes());
    fs::write(root.join("numbered.scn"), by_number)?;
    let held = asked(&root, &["res://a.png", "res://b.png", "res://free.png"])?;
    assert_eq!(
        holders(&held),
        [
            ("res://a.png", vec!["res://numbered.scn"]),
            ("res://b.png", vec!["res://named.res"]),
        ]
    );
    fs::write(root.join("packed.scn"), "RSCC\0\0\0")?;
    let hidden = asked(&root, &["res://free.png"])?;
    assert_eq!(
        holders(&hidden),
        [("res://free.png", vec!["res://packed.scn"])]
    );
    assert!(
        hidden
            .used
            .iter()
            .all(|used| used.by.iter().all(|by| !by.read))
    );
    Ok(())
}
