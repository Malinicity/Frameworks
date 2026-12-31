//! Cases of saved games read whole or not at all, across the files a game leaves behind.

use crate::ops::{ask, int, new_object, text};
use crate::{Done, Scenario, say};
use godot::classes::{DirAccess, FileAccess, Object, Os, ProjectSettings, file_access::ModeFlags};
use godot::prelude::*;

fn bytes(path: &str) -> PackedByteArray {
    FileAccess::get_file_as_bytes(path)
}

fn put(path: &str, held: &PackedByteArray) {
    if let Some(mut file) = FileAccess::open(path, ModeFlags::WRITE) {
        file.store_buffer(held);
        file.close();
    }
}

fn clear(path: &str) {
    for name in DirAccess::get_directories_at(path).as_slice() {
        clear(&[path, "/", &name.to_string()].concat());
    }
    for name in DirAccess::get_files_at(path).as_slice() {
        DirAccess::remove_absolute(&[path, "/", &name.to_string()].concat());
    }
    DirAccess::remove_absolute(path);
}

fn slot() -> Option<Gd<Object>> {
    new_object("Slots")
}

fn save(slot: &Gd<Object>, path: &str, count: i64, name: &str) -> Variant {
    ask(slot, "save", &[text(path), int(count), text(name)])
}

fn load(slot: &Gd<Object>, path: &str) -> Variant {
    ask(slot, "load", &[text(path)])
}

fn previous(slot: &Gd<Object>, path: &str) -> Variant {
    ask(slot, "previous", &[text(path)])
}

fn delete(slot: &Gd<Object>, path: &str) -> Variant {
    ask(slot, "delete", &[text(path)])
}

pub(super) fn first() -> Box<dyn Scenario> {
    let Some(slot) = slot() else {
        say(&[text("MISSING Slots")]);
        return Box::new(Done);
    };
    clear("user://saves/.frameworks-save");
    clear("user://saves");
    say(&[text("MISSING "), load(&slot, "user://saves/one")]);
    let saved = save(&slot, "user://saves/one", 12, "Ana");
    say(&[
        text("SAVED "),
        saved,
        text(" "),
        load(&slot, "user://saves/one"),
    ]);
    let copied = ask(
        &slot,
        "copy",
        &[text("user://saves/one"), text("user://saves/two")],
    );
    let same = bytes("user://saves/one") == bytes("user://saves/two");
    say(&[text("COPY "), copied, text(" "), same.to_variant()]);
    put(
        "user://saves/one.bak",
        &PackedByteArray::from("mine".as_bytes()),
    );
    put(
        "user://saves/one.tmp",
        &PackedByteArray::from("temp".as_bytes()),
    );
    save(&slot, "user://saves/one", 30, "Bea");
    say(&[
        text("AGAIN "),
        load(&slot, "user://saves/one"),
        text(" "),
        text(
            &bytes("user://saves/one.bak")
                .get_string_from_utf8()
                .to_string(),
        ),
        text(" "),
        text(
            &bytes("user://saves/one.tmp")
                .get_string_from_utf8()
                .to_string(),
        ),
    ]);
    // A damaged save gives its replaced copy only when asked for it.
    let current = bytes("user://saves/one");
    put(
        "user://saves/one",
        &PackedByteArray::from("broken".as_bytes()),
    );
    say(&[
        text("FALLBACK "),
        load(&slot, "user://saves/one"),
        text(" "),
        previous(&slot, "user://saves/one"),
        text(" "),
        previous(&slot, "user://saves/never"),
    ]);
    put("user://saves/one", &current);
    let mut held = bytes("user://saves/one");
    let kept = held.len().saturating_sub(9);
    let torn = held.subarray(0..kept);
    put("user://saves/torn", &torn);
    say(&[text("TORN "), load(&slot, "user://saves/torn")]);
    let at = held.len().saturating_sub(5);
    if let Some(byte) = held.as_mut_slice().get_mut(at) {
        *byte ^= 1;
    }
    put("user://saves/bad", &held);
    say(&[text("BAD "), load(&slot, "user://saves/bad")]);
    put("user://saves/empty", &PackedByteArray::new());
    say(&[text("EMPTY "), load(&slot, "user://saves/empty")]);
    put("user://saves/one", &torn);
    let replaced = save(&slot, "user://saves/one", 40, "Cal");
    say(&[
        text("REPLACED "),
        replaced,
        text(" "),
        load(&slot, "user://saves/one"),
        text(" "),
        // Saving over a damaged file keeps the whole copy it had replaced.
        previous(&slot, "user://saves/one"),
    ]);
    DirAccess::remove_absolute("user://saves/one");
    say(&[text("HALF "), load(&slot, "user://saves/one")]);
    put("user://saves/old.bak", &bytes("user://saves/two"));
    say(&[
        text("LEGACY "),
        load(&slot, "user://saves/old"),
        text(" "),
        FileAccess::file_exists("user://saves/old").to_variant(),
    ]);
    DirAccess::make_dir_absolute("user://saves/folder");
    say(&[
        text("REFUSED "),
        save(&slot, "user://saves/folder", 1, "Cid"),
    ]);
    // A junction to the folder of the saves, which a save must not follow out of it.
    let real = ProjectSettings::singleton()
        .globalize_path("user://saves/")
        .to_string();
    let junction = [real.as_str(), "linked"].concat().replace('/', "\\");
    let target = real.replace('/', "\\");
    let arguments: PackedStringArray = ["/c", "mklink", "/J", &junction, &target]
        .iter()
        .map(|held| GString::from(*held))
        .collect();
    Os::singleton().execute("cmd.exe", &arguments);
    let linked = DirAccess::dir_exists_absolute("user://saves/linked");
    say(&[
        text("LINKED "),
        linked.to_variant(),
        text(" "),
        save(&slot, "user://saves/linked/x", 1, "Cid"),
    ]);
    say(&[text("UNLINKED "), delete(&slot, "user://saves/linked/x")]);
    DirAccess::remove_absolute("user://saves/linked");
    for path in [
        "res://one",
        "user://../one",
        "user://saves/../../one",
        "user://",
        "C:/one",
        "one",
        "user://a:b",
        "user://saves/con",
        "user://saves/a.",
        "user://saves/.frameworks-save/one/previous",
    ] {
        say(&[text("OUT "), save(&slot, path, 1, "Cid")]);
    }
    // The current file of `one` is gone and its previous one is not: deleting
    // takes that too, so nothing comes back.
    say(&[
        text("DELETED "),
        delete(&slot, "user://saves/one"),
        text(" "),
        load(&slot, "user://saves/one"),
        text(" "),
        delete(&slot, "user://saves/one"),
    ]);
    say(&[text("FOLDER "), delete(&slot, "user://saves/folder")]);
    slot.free();
    Box::new(Done)
}

pub(super) fn next() -> Box<dyn Scenario> {
    let Some(slot) = slot() else {
        say(&[text("MISSING Slots")]);
        return Box::new(Done);
    };
    let older = load(&slot, "user://saves/two");
    say(&[
        text("OLDER "),
        older,
        text(" "),
        ask(&slot, "added", &[text("user://saves/two")]),
    ]);
    say(&[text("SAVED "), save(&slot, "user://saves/three", 8, "Dan")]);
    slot.free();
    Box::new(Done)
}

pub(super) fn back() -> Box<dyn Scenario> {
    let Some(slot) = slot() else {
        say(&[text("MISSING Slots")]);
        return Box::new(Done);
    };
    say(&[text("NEWER "), load(&slot, "user://saves/three")]);
    let kept = save(&slot, "user://saves/three", 1, "Eve");
    say(&[
        text("KEPT "),
        kept,
        text(" "),
        load(&slot, "user://saves/three"),
    ]);
    slot.free();
    Box::new(Done)
}
