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

const TOOL: &str = "res://frameworks_tools/0123456789abcdef-1/frameworks_tools.gdextension";

/// A tools folder exactly as an earlier version made it, and the cache that names it.
fn with_tools(name: &str, cache: &str) -> Made<std::path::PathBuf> {
    let root = folder(name)?;
    let tools = root.join("frameworks_tools");
    let version = tools.join("0123456789abcdef-1");
    fs::create_dir_all(&version)?;
    fs::write(tools.join("owner"), "Frameworks editor tools v1\n")?;
    fs::write(tools.join(".gdignore"), "")?;
    fs::write(tools.join("tools.txt"), "list\n")?;
    fs::write(version.join("frameworks_tools.gdextension"), "descriptor")?;
    fs::create_dir_all(root.join(".godot"))?;
    fs::write(root.join(".godot/extension_list.cfg"), cache)?;
    fs::write(root.join(SETTINGS), settings(&[PLUGIN]))?;
    Ok(root)
}

fn copy_of(root: &Path, tail: &str) -> std::path::PathBuf {
    let mut name = root.as_os_str().to_owned();
    name.push(tail);
    let backup = std::path::PathBuf::from(name);
    drop(fs::remove_dir_all(&backup));
    backup
}

#[test]
fn a_note_beside_the_owner_of_the_tools_folder_survives() -> Made<()> {
    let root = with_tools("builder-unit-legacy-note", &[TOOL, "\n"].concat())?;
    let note = root.join("frameworks_tools/notes.txt");
    fs::write(&note, "mine")?;
    let backup = copy_of(&root, "-copy");
    let said = remove(&root, &backup)
        .err()
        .ok_or("the folder was removed")?;
    assert!(said.contains("notes.txt"), "{said}");
    assert_eq!(fs::read(&note)?, b"mine");
    assert!(root.join("frameworks_tools/tools.txt").is_file());
    assert_eq!(find(&root)?.others, ["frameworks_tools/notes.txt"]);
    Ok(())
}

#[test]
fn a_library_in_the_tools_folder_keeps_the_whole_folder() -> Made<()> {
    let root = with_tools("builder-unit-legacy-library", &[TOOL, "\n"].concat())?;
    let held = "frameworks_tools/0123456789abcdef-1/libframeworks_tools.so";
    fs::write(root.join(held), "theirs")?;
    let said = remove(&root, &copy_of(&root, "-copy"))
        .err()
        .ok_or("the folder was removed")?;
    assert!(said.contains(held), "{said}");
    assert_eq!(fs::read(root.join(held))?, b"theirs");
    assert_eq!(find(&root)?.others, [held]);
    Ok(())
}

#[test]
fn only_the_exact_entries_leave_the_cache() -> Made<()> {
    let theirs = "res://frameworks_tools/mine.gdextension";
    let old = "res://.godot/frameworks/development/frameworks_development.gdextension";
    let cache = [theirs, "\r\n", TOOL, "\r\n", old, "\r\n"].concat();
    let root = with_tools("builder-unit-legacy-cache", &cache)?;
    remove(&root, &copy_of(&root, "-copy"))?;
    assert_eq!(
        fs::read_to_string(root.join(".godot/extension_list.cfg"))?,
        [theirs, "\r\n"].concat()
    );
    assert!(!root.join("frameworks_tools").exists());
    assert!(find(&root)?.is_empty());
    Ok(())
}

#[test]
fn a_failure_after_the_cache_was_edited_puts_everything_back() -> Made<()> {
    let cache = [TOOL, "\n"].concat();
    let root = with_tools("builder-unit-legacy-rollback", &cache)?;
    let said = remove_with(&root, &copy_of(&root, "-copy"), |path| {
        if path.starts_with("frameworks_tools/owner") {
            return Err(io::Error::other("cancelled"));
        }
        Ok(())
    });
    said.err().ok_or("it finished")?;
    let kept = fs::read_to_string(root.join(".godot/extension_list.cfg"))?;
    assert_eq!(kept, cache);
    assert_eq!(
        fs::read_to_string(root.join(SETTINGS))?,
        settings(&[PLUGIN])
    );
    assert!(root.join("frameworks_tools/.gdignore").is_file());
    assert!(root.join("frameworks_tools/tools.txt").is_file());
    // The second attempt leaves nothing behind.
    remove(&root, &copy_of(&root, "-again"))?;
    assert!(find(&root)?.is_empty());
    assert!(!root.join("frameworks_tools").exists());
    Ok(())
}

#[test]
fn settings_changed_while_putting_back_are_kept_and_the_copy_is_named() -> Made<()> {
    let root = with_tools("builder-unit-legacy-third", &[TOOL, "\n"].concat())?;
    let backup = copy_of(&root, "-copy");
    let said = remove_with(&root, &backup, |path| {
        if path.starts_with("frameworks_tools/") {
            fs::write(root.join(SETTINGS), "the author's")?;
            return Err(io::Error::other("cancelled"));
        }
        Ok(())
    });
    let said = said.err().ok_or("it finished")?;
    assert_eq!(fs::read_to_string(root.join(SETTINGS))?, "the author's");
    assert!(said.contains(SETTINGS), "{said}");
    assert!(said.contains("-copy"), "{said}");
    Ok(())
}
