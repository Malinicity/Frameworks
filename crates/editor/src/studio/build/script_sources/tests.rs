use super::Sources;
use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicBool;

#[test]
fn what_the_classes_of_a_project_are_read_from_is_known_to_change() -> Result<(), String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/script-sources");
    let told = |error: std::io::Error| error.to_string();
    match fs::remove_dir_all(&root) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(told(error)),
    }
    fs::create_dir_all(root.join("addons/a")).map_err(told)?;
    let write = |name: &str, text: &str| fs::write(root.join(name), text).map_err(told);
    write("project.godot", "config_version=5\n")?;
    write("addons/a/a.gdextension.uid", "uid://a")?;
    let libraries = "[libraries]\nwindows.x86_64 = \"res://addons/a/a.dll\"\n\
                     windows.debug.x86_64 = \"b.dll\"\nwindows.arm64 = \"arm.dll\"\n\
                     x86_64 = \"any.dll\"\nlinux.x86_64 = \"lin.so\"\n\
                     [dependencies]\nwindows.x86_64 = {\n\"res://addons/a/beside.dll\" : \"\"\n}\n\
                     linux.x86_64 = { \"other.so\" : \"\" }\n";
    write("addons/a/a.gdextension", libraries)?;
    write("addons/a/a.dll", "one")?;
    let cancel = AtomicBool::new(false);
    let held = Sources::capture(&root, &cancel)?;
    assert_eq!(held.holds(&cancel), Ok(()));
    // An identity, a library, one that only now is there, and the descriptor.
    for (name, text) in [
        ("addons/a/a.gdextension.uid", "uid://b"),
        ("addons/a/a.dll", "two"),
        ("addons/a/b.dll", "came"),
        // One named for no system is used on this one, and so is what one needs.
        ("addons/a/any.dll", "came"),
        ("addons/a/beside.dll", "came"),
        // The descriptor itself, last: the others are named by the one above.
        (
            "addons/a/a.gdextension",
            "[libraries]\nwindows.x86_64 = \"res://addons/a/c.dll\"\n",
        ),
    ] {
        let before = Sources::capture(&root, &cancel)?;
        write(name, text)?;
        assert!(before.holds(&cancel).is_err(), "{name}");
    }
    // What no class is read from, and a library for another machine.
    let before = Sources::capture(&root, &cancel)?;
    write("notes.txt", "")?;
    write("addons/a/arm.dll", "other")?;
    write("addons/a/lin.so", "other")?;
    write("addons/a/other.so", "other")?;
    assert_eq!(before.holds(&cancel), Ok(()));
    Ok(())
}
