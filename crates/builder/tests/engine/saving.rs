//! A game that is saved: what is missing, damaged, half written, outside of
//! its folder or of another version never becomes a loaded game.

use crate::desk::Desk;
use crate::expect;
use crate::support::{Made, Outcome, port};
use visual::authoring::{PortDraft, Refactor};
use visual::graph::{
    Builtin, DAMAGED, Element, Key, Kind, Literal, MISSING, NEWER, Parts, Pin, Service, SymbolId,
};

const NAME: &str = "game-project-saving";

const FIRST: &str = r#"extends SceneTree
func bytes(path): return FileAccess.get_file_as_bytes(path)
func put(path, held):
	var file = FileAccess.open(path, FileAccess.WRITE)
	file.store_buffer(held)
	file.close()
func clear(path):
	for name in DirAccess.get_directories_at(path):
		clear(path.path_join(name))
	for name in DirAccess.get_files_at(path):
		DirAccess.remove_absolute(path.path_join(name))
	DirAccess.remove_absolute(path)
func _initialize():
	var slot = Slots.new()
	clear("user://saves/.frameworks-save")
	clear("user://saves")
	print("MISSING ", slot.load("user://saves/one"))
	print("SAVED ", slot.save("user://saves/one", 12, "Ana"), " ", slot.load("user://saves/one"))
	print("COPY ", slot.copy("user://saves/one", "user://saves/two"), " ", bytes("user://saves/one") == bytes("user://saves/two"))
	put("user://saves/one.bak", "mine".to_utf8_buffer())
	put("user://saves/one.tmp", "temp".to_utf8_buffer())
	slot.save("user://saves/one", 30, "Bea")
	print("AGAIN ", slot.load("user://saves/one"), " ", bytes("user://saves/one.bak").get_string_from_utf8(), " ", bytes("user://saves/one.tmp").get_string_from_utf8())
	var held = bytes("user://saves/one")
	var torn = held.slice(0, held.size() - 9)
	put("user://saves/torn", torn)
	print("TORN ", slot.load("user://saves/torn"))
	held[held.size() - 5] ^= 1
	put("user://saves/bad", held)
	print("BAD ", slot.load("user://saves/bad"))
	put("user://saves/empty", PackedByteArray())
	print("EMPTY ", slot.load("user://saves/empty"))
	put("user://saves/one", torn)
	print("REPLACED ", slot.save("user://saves/one", 40, "Cal"), " ", slot.load("user://saves/one"))
	DirAccess.remove_absolute("user://saves/one")
	print("HALF ", slot.load("user://saves/one"))
	put("user://saves/old.bak", bytes("user://saves/two"))
	print("LEGACY ", slot.load("user://saves/old"), " ", FileAccess.file_exists("user://saves/old"))
	DirAccess.make_dir_absolute("user://saves/folder")
	print("REFUSED ", slot.save("user://saves/folder", 1, "Cid"))
	var real = ProjectSettings.globalize_path("user://saves/")
	OS.execute("cmd.exe", ["/c", "mklink", "/J", (real + "linked").replace("/", "\\"), real.replace("/", "\\")])
	print("LINKED ", DirAccess.dir_exists_absolute("user://saves/linked"), " ", slot.save("user://saves/linked/x", 1, "Cid"))
	DirAccess.remove_absolute("user://saves/linked")
	for path in ["res://one", "user://../one", "user://saves/../../one", "user://", "C:/one", "one", "user://a:b", "user://saves/con", "user://saves/a.", "user://saves/.frameworks-save/one/previous"]:
		print("OUT ", slot.save(path, 1, "Cid"))
	slot.free()
	quit()
"#;

const NEXT: &str = r#"extends SceneTree
func _initialize():
	var slot = Slots.new()
	print("OLDER ", slot.load("user://saves/two"), " ", slot.added("user://saves/two"))
	print("SAVED ", slot.save("user://saves/three", 8, "Dan"))
	slot.free()
	quit()
"#;

const BACK: &str = r#"extends SceneTree
func _initialize():
	var slot = Slots.new()
	print("NEWER ", slot.load("user://saves/three"))
	print("KEPT ", slot.save("user://saves/three", 1, "Eve"), " ", slot.load("user://saves/three"))
	slot.free()
	quit()
"#;

fn fields(desk: &mut Desk, name: &str, fields: Vec<PortDraft>) -> Made<SymbolId> {
    let id = desk.fixture.declare(&Refactor::CreateStructure)?;
    let name = name.into();
    desk.fixture.commit(&Refactor::Rename { id, name })?;
    desk.fixture.commit(&Refactor::SetFields { id, fields })?;
    Ok(id)
}

fn text(value: &str) -> Literal {
    Literal::Text(value.into())
}

/// The game, with one of each thing it can hold.
fn game(desk: &mut Desk) -> Made<SymbolId> {
    let (mood, cases) = desk.fixture.enumeration("Mood", &["Calm", "Angry"])?;
    let angry = *cases.get(1).ok_or("no case")?;
    let item = vec![port("label", text("")), port("count", Literal::Integer(1))];
    let item = fields(desk, "Item", item)?;
    let labels = &desk.fixture.authoring.symbols().structure(item);
    let label = labels
        .and_then(|held| held.fields.first())
        .ok_or("no field")?
        .id;
    let sword = Literal::Record {
        of: item,
        fields: [(label, text("Sword"))].into(),
    };
    let spot = Parts::Reals([1.5, -2.0].map(real).into_iter().collect::<Made<_>>()?);
    let held = vec![
        port("gold", Literal::Integer(5)),
        port("name", text("")),
        port("spot", Literal::Builtin(Builtin::Vector2, spot)),
        port(
            "mood",
            Literal::Case {
                of: mood,
                case: angry,
            },
        ),
        port(
            "bag",
            Literal::List {
                of: Element::Struct(item),
                items: [sword].into(),
            },
        ),
        port(
            "tags",
            Literal::Set {
                of: Key::Text,
                items: [text("a"), text("b")].into(),
            },
        ),
        port(
            "hits",
            Literal::Map {
                key: Key::Integer,
                of: Element::Text,
                entries: [(Literal::Integer(3), text("three"))].into(),
            },
        ),
    ];
    fields(desk, "Game", held)
}

fn real(value: f64) -> Made<visual::graph::Float> {
    Ok(visual::graph::Float::new(value).ok_or("no number")?)
}

/// The class that saves, whose game has one more field when it is `later`.
fn slots(later: bool) -> Made<Desk> {
    let mut desk = Desk::new(0x5a7e)?;
    let game = game(&mut desk)?;
    if later {
        let symbols = desk.fixture.authoring.symbols();
        let held = symbols.structure(game).ok_or("no game")?;
        let same = held.fields.iter().map(|field| PortDraft {
            id: Some(field.id),
            name: field.name.to_string(),
            default: field.default.clone(),
        });
        let mut fields: Vec<_> = same.collect();
        fields.push(port("level", Literal::Integer(77)));
        let id = game;
        desk.fixture.commit(&Refactor::SetFields { id, fields })?;
    }
    let class = desk.class("Slots", "Node")?;
    let keep = Kind::Service(Service::Save, Some(game));
    let bring = Kind::Service(Service::Restore, Some(game));

    let file = || port("file", text(""));
    let takes = vec![
        file(),
        port("gold", Literal::Integer(0)),
        port("name", text("")),
    ];
    let gives = || vec![port("done", Literal::Boolean(false))];
    let mut body = desk.fixture.method(class, "save", takes, gives())?;
    let graph = body.graph;
    let make = desk.put(graph, Kind::Make(game))?;
    let kept = {
        let held = desk.fixture.authoring.symbols().structure(game);
        held.ok_or("no game")?.fields.clone()
    };
    for (at, field) in kept.iter().enumerate() {
        if at < 2 {
            let given = desk.pin(graph, body.entry, true, at + 1)?;
            desk.give(graph, given, make, at)?;
        } else {
            desk.fixed(graph, field.default.clone(), make, at)?;
        }
    }
    let save = desk.put(graph, keep)?;
    let made = desk.pin(graph, make, true, 0)?;
    desk.give(graph, made, save, 0)?;
    let path = desk.pin(graph, body.entry, true, 0)?;
    desk.give(graph, path, save, 1)?;
    desk.chain(graph, &[body.entry, save])?;
    for (way, said) in [(Pin::Next, true), (Pin::False, false)] {
        let ret = desk.fixture.returns(&mut body)?;
        desk.fixed(graph, Literal::Boolean(said), ret, 0)?;
        desk.wire(graph, (save, way), (ret, Pin::Enter))?;
    }

    let takes = vec![file(), port("to", text(""))];
    let mut body = desk.fixture.method(class, "copy", takes, gives())?;
    let graph = body.graph;
    let [load, save] = [bring, keep].map(|kind| desk.put(graph, kind));
    let (load, save) = (load?, save?);
    let path = desk.pin(graph, body.entry, true, 0)?;
    desk.give(graph, path, load, 0)?;
    let held = desk.pin(graph, load, true, 0)?;
    desk.give(graph, held, save, 0)?;
    let path = desk.pin(graph, body.entry, true, 1)?;
    desk.give(graph, path, save, 1)?;
    let ret = desk.fixture.returns(&mut body)?;
    desk.fixed(graph, Literal::Boolean(true), ret, 0)?;
    desk.chain(graph, &[body.entry, load, save, ret])?;
    for (node, way) in [
        (load, MISSING),
        (load, DAMAGED),
        (load, NEWER),
        (save, Pin::False),
    ] {
        let ret = desk.fixture.returns(&mut body)?;
        desk.fixed(graph, Literal::Boolean(false), ret, 0)?;
        desk.wire(graph, (node, way), (ret, Pin::Enter))?;
    }

    let way = || port("way", text("none"));
    let gold = || port("gold", Literal::Integer(0));
    reads(
        &mut desk,
        class,
        "load",
        (game, bring),
        vec![way(), gold(), port("name", text(""))],
        &[0, 1],
    )?;
    if later {
        reads(
            &mut desk,
            class,
            "added",
            (game, bring),
            vec![way(), gold()],
            &[7],
        )?;
    }
    Ok(desk)
}

/// A method that says how a file was read and some of its fields.
fn reads(
    desk: &mut Desk,
    class: SymbolId,
    name: &str,
    (game, bring): (SymbolId, Kind),
    gives: Vec<PortDraft>,
    wanted: &[usize],
) -> Outcome {
    let takes = vec![port("file", text(""))];
    let mut body = desk.fixture.method(class, name, takes, gives)?;
    let graph = body.graph;
    let load = desk.put(graph, bring)?;
    let path = desk.pin(graph, body.entry, true, 0)?;
    desk.give(graph, path, load, 0)?;
    desk.chain(graph, &[body.entry, load])?;
    let held = desk.pin(graph, load, true, 0)?;
    let parts = desk.put(graph, Kind::Break(game))?;
    desk.give(graph, held, parts, 0)?;
    let ways = [
        (Pin::Next, "loaded"),
        (MISSING, "missing"),
        (DAMAGED, "damaged"),
        (NEWER, "newer"),
    ];
    for (way, said) in ways {
        let ret = desk.fixture.returns(&mut body)?;
        desk.fixed(graph, text(said), ret, 0)?;
        for (at, field) in wanted.iter().enumerate() {
            let part = desk.pin(graph, parts, true, *field)?;
            desk.give(graph, part, ret, at + 1)?;
        }
        desk.wire(graph, (load, way), (ret, Pin::Enter))?;
    }
    Ok(())
}

#[test]
fn a_saved_game_is_read_whole_or_not_at_all() -> Outcome {
    let first = slots(false)?;
    let printed = first.play(NAME, FIRST, &[])?;
    expect(
        &printed,
        &[
            "MISSING [\"missing\", 5, \"\"]",
            "SAVED true [\"loaded\", 12, \"Ana\"]",
            "COPY true true",
            "AGAIN [\"loaded\", 30, \"Bea\"] mine temp",
            "TORN [\"damaged\", 5, \"\"]",
            "BAD [\"damaged\", 5, \"\"]",
            "EMPTY [\"damaged\", 5, \"\"]",
            "REPLACED true [\"loaded\", 40, \"Cal\"]",
            "HALF [\"loaded\", 12, \"Ana\"]",
            "LEGACY [\"loaded\", 12, \"Ana\"] false",
            "REFUSED false",
            "LINKED true false",
        ],
    );
    let said = |text: &str| printed.matches(text).count();
    assert_eq!(said("OUT false"), 10, "{printed}");
    assert_eq!(
        said("ERROR: Frameworks fault OutsidePlace"),
        11,
        "{printed}"
    );
    let printed = slots(true)?.play(NAME, NEXT, &[])?;
    let older = "OLDER [\"loaded\", 12, \"Ana\"] [\"loaded\", 77]";
    expect(&printed, &[older, "SAVED true"]);
    let printed = first.play(NAME, BACK, &[])?;
    expect(
        &printed,
        &[
            "NEWER [\"newer\", 5, \"\"]",
            "KEPT false [\"newer\", 5, \"\"]",
        ],
    );
    Ok(())
}

/// The code of a generated crate that keeps the files of the player.
#[path = "../../../compiler/src/emit/templates/save_files.rs.tmpl"]
mod save_files;

const MOST: u64 = 64 << 20;

#[test]
fn a_file_of_the_player_is_replaced_whole_or_left() -> std::io::Result<()> {
    use save_files::{PREVIOUS, PRIVATE, bounded, located, publish, slot, steps};
    use std::fs;
    use std::io::ErrorKind;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/save-files");
    match fs::remove_dir_all(&root) {
        Ok(()) => {}
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    fs::create_dir_all(&root)?;
    assert_eq!(steps("a/./../b//c"), Some(vec!["b", "c"]));
    for refused in ["..", "", "a\\b", "Con.txt", "lpt¹", "a.", "a ", "a|b"] {
        assert_eq!(steps(refused), None, "{refused}");
    }
    assert_eq!(steps(&[PRIVATE, "x"].join("/")), None);

    let large = root.join("large");
    fs::File::create(&large)?.set_len(MOST)?;
    assert!(bounded(&large, MOST)?.is_some_and(|held| held.len() as u64 == MOST));
    fs::File::create(&large)?.set_len(MOST + 1)?;
    let over = bounded(&large, MOST).map_err(|error| error.kind());
    assert_eq!(over, Err(ErrorKind::InvalidData));

    // Looking makes nothing.
    assert!(located(&root, &["none", "one"], false)?.is_none());
    assert!(!root.join("none").exists());
    let gone = || std::io::Error::from(ErrorKind::NotFound);
    let (parent, target) = located(&root, &["deep", "one"], true)?.ok_or_else(gone)?;
    assert!(slot(&parent, &target, false)?.is_none());
    assert!(!parent.join(PRIVATE).exists());

    let held = slot(&parent, &target, true)?.ok_or_else(gone)?;
    publish(&target, &held, b"one", MOST, false)?;
    // One writer at a time, and none reads while one writes.
    assert!(slot(&parent, &target, true).is_err());
    assert!(slot(&parent, &target, false).is_err());
    // What a writer that ended part way left goes.
    // With no previous one yet, a save that fails makes none.
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        let open = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&target)?;
        assert!(publish(&target, &held, b"none", MOST, true).is_err());
        drop(open);
        assert!(!held.dir.join(PREVIOUS).exists());
    }
    fs::write(held.dir.join("pending"), "half")?;
    publish(&target, &held, b"two", MOST, true)?;
    assert_eq!(fs::read(&target)?, b"two");
    assert_eq!(fs::read(held.dir.join(PREVIOUS))?, b"one");
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        let open = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&target)?;
        assert!(publish(&target, &held, b"three", MOST, false).is_err());
        // A save that fails leaves the previous one as it was, too.
        assert!(publish(&target, &held, b"three", MOST, true).is_err());
        assert_eq!(fs::read(held.dir.join(PREVIOUS))?, b"one");
        assert_eq!(fs::read(&target)?, b"two");
        drop(open);
        assert_eq!(fs::read(&target)?, b"two");
        // Another way to write the name is the same file.
        let dir = fs::canonicalize(&held.dir)?;
        drop(held);
        let other = slot(&parent, &parent.join("ONE"), false)?.ok_or_else(gone)?;
        assert_eq!(fs::canonicalize(&other.dir)?, dir);
    }
    // A folder that took the name kept for saves is left as it is.
    let (foreign, target) = located(&root, &["other", "one"], true)?.ok_or_else(gone)?;
    fs::create_dir(foreign.join(PRIVATE))?;
    fs::write(foreign.join(PRIVATE).join("mine"), "x")?;
    assert!(slot(&foreign, &target, true).is_err());
    assert_eq!(fs::read_dir(foreign.join(PRIVATE))?.count(), 1);
    Ok(())
}

fn fresh(name: &str) -> std::io::Result<std::path::PathBuf> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/save-states");
    let root = root.join(name);
    match std::fs::remove_dir_all(&root) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    std::fs::create_dir_all(&root)?;
    Ok(root)
}

#[test]
fn a_save_cut_off_while_it_rotated_gives_back_the_previous_one() -> std::io::Result<()> {
    use save_files::{PREVIOUS, located, publish, restored, slot};
    use std::fs;
    let gone = || std::io::Error::from(std::io::ErrorKind::NotFound);
    let root = fresh("rotation")?;
    let (parent, target) = located(&root, &["one"], true)?.ok_or_else(gone)?;
    let held = slot(&parent, &target, true)?.ok_or_else(gone)?;
    publish(&target, &held, b"A", MOST, false)?;
    publish(&target, &held, b"B", MOST, true)?;
    // What a process killed between rotating and replacing leaves.
    fs::write(held.dir.join("previous-old"), "A")?;
    fs::write(held.dir.join(PREVIOUS), "B")?;
    fs::write(held.dir.join("pending"), "C")?;
    fs::remove_file(&target)?;
    let read = restored(&target, Some(&held), MOST)?;
    assert_eq!(read.map(|found| found.0).as_deref(), Some(&b"A"[..]));
    fs::write(&target, "B")?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        let open = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&target)?;
        assert!(publish(&target, &held, b"D", MOST, true).is_err());
        drop(open);
        assert_eq!(fs::read(held.dir.join(PREVIOUS))?, b"A");
    }
    publish(&target, &held, b"D", MOST, true)?;
    assert_eq!(fs::read(&target)?, b"D");
    assert_eq!(fs::read(held.dir.join(PREVIOUS))?, b"B");
    Ok(())
}

#[test]
fn a_backup_of_an_earlier_build_is_read_until_a_save_takes_its_place() -> std::io::Result<()> {
    use save_files::{located, publish, restored, slot};
    use std::fs;
    let gone = || std::io::Error::from(std::io::ErrorKind::NotFound);
    let root = fresh("legacy")?;
    fs::write(root.join("one.bak"), "old")?;
    let (parent, target) = located(&root, &["one"], true)?.ok_or_else(gone)?;
    let held = slot(&parent, &target, true)?.ok_or_else(gone)?;
    // A slot that nothing was saved through hides nothing.
    fs::write(held.dir.join("pending"), "half")?;
    let read = restored(&target, Some(&held), MOST)?;
    assert_eq!(read, Some((b"old".to_vec(), true)));
    publish(&target, &held, b"new", MOST, false)?;
    assert_eq!(
        restored(&target, Some(&held), MOST)?,
        Some((b"new".to_vec(), false))
    );
    // Once saved, a save that is deleted does not come back older.
    fs::remove_file(&target)?;
    assert_eq!(restored(&target, Some(&held), MOST)?, None);
    Ok(())
}
