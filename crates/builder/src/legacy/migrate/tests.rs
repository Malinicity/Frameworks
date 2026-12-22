use super::*;

type Made<T> = Result<T, Box<dyn std::error::Error>>;

const CONFIG: &str = "[plugin]\n\nname=\"Frameworks\"\ndescription=\"Lets the Frameworks editor open scenes here and ask for a restart after a build.\"\nauthor=\"Frameworks\"\nversion=\"1\"\nscript=\"plugin.gd\"\n";
const OTHER: &str = "res://addons/other/plugin.cfg";

fn folder(name: &str) -> Made<std::path::PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(name);
    match fs::remove_dir_all(&root) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    fs::create_dir_all(root.join(FOLDER))?;
    Ok(root)
}

fn settings(listed: &[&str]) -> String {
    let quoted: Vec<String> = listed
        .iter()
        .map(|held| ["\"", held, "\""].concat())
        .collect();
    [
        "config_version=5\r\n\r\n[editor_plugins]\r\n\r\nenabled=PackedStringArray(",
        &quoted.join(", "),
        ")\r\n",
    ]
    .concat()
}

#[test]
fn the_digest_is_the_standard_one() {
    assert_eq!(
        hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
fn what_frameworks_wrote_is_taken_away_and_the_other_plugins_stay() -> Made<()> {
    let root = folder("builder-unit-legacy-migrate")?;
    let place = root.join(FOLDER);
    fs::write(place.join(".gdignore"), "")?;
    fs::write(place.join("plugin.cfg"), CONFIG.replace('\n', "\r\n"))?;
    fs::write(root.join(SETTINGS), settings(&[OTHER, PLUGIN]))?;
    let found = find(&root)?;
    assert_eq!(found.files, [".gdignore", "plugin.cfg"]);
    assert!(found.enabled && found.others.is_empty());
    let backup = root.with_file_name("builder-unit-legacy-migrate-copy");
    drop(fs::remove_dir_all(&backup));
    let done = remove(&root, &backup)?;
    assert!(!done.is_empty());
    assert!(!place.exists());
    assert_eq!(fs::read_to_string(root.join(SETTINGS))?, settings(&[OTHER]));
    assert!(backup.join("plugin.cfg").is_file() && backup.join(SETTINGS).is_file());
    // Nothing is left to do the second time.
    assert!(find(&root)?.is_empty());
    assert!(
        remove(
            &root,
            &root.with_file_name("builder-unit-legacy-migrate-again")
        )?
        .is_empty()
    );
    Ok(())
}

#[test]
fn a_plugin_the_author_changed_is_left_as_it_is() -> Made<()> {
    let root = folder("builder-unit-legacy-changed")?;
    let place = root.join(FOLDER);
    fs::write(place.join("plugin.cfg"), [CONFIG, "extra=1\n"].concat())?;
    fs::write(root.join(SETTINGS), settings(&[PLUGIN]))?;
    let backup = root.with_file_name("builder-unit-legacy-changed-copy");
    drop(fs::remove_dir_all(&backup));
    let Err(why) = remove(&root, &backup) else {
        return Err("a changed file was removed".into());
    };
    assert!(why.contains("plugin.cfg"));
    assert!(place.join("plugin.cfg").is_file());
    assert_eq!(
        fs::read_to_string(root.join(SETTINGS))?,
        settings(&[PLUGIN])
    );
    Ok(())
}

#[test]
fn an_emptied_list_of_plugins_is_written_as_an_empty_array() -> Made<()> {
    let root = folder("builder-unit-legacy-empty")?;
    fs::write(root.join(FOLDER).join(".gdignore"), "")?;
    fs::write(root.join(SETTINGS), settings(&[PLUGIN]))?;
    let backup = root.with_file_name("builder-unit-legacy-empty-copy");
    drop(fs::remove_dir_all(&backup));
    remove(&root, &backup)?;
    assert_eq!(fs::read_to_string(root.join(SETTINGS))?, settings(&[]));
    Ok(())
}
