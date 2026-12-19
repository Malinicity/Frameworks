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
func _initialize():
	var slot = Slots.new()
	for name in DirAccess.get_files_at("user://saves"):
		DirAccess.remove_absolute("user://saves/" + name)
	print("MISSING ", slot.load("user://saves/one"))
	print("SAVED ", slot.save("user://saves/one", 12, "Ana"), " ", slot.load("user://saves/one"))
	print("COPY ", slot.copy("user://saves/one", "user://saves/two"), " ", bytes("user://saves/one") == bytes("user://saves/two"))
	slot.save("user://saves/one", 30, "Bea")
	print("AGAIN ", slot.load("user://saves/one"), " ", slot.load("user://saves/one.bak"))
	var held = bytes("user://saves/one")
	var torn = held.slice(0, held.size() - 9)
	put("user://saves/torn", torn)
	print("TORN ", slot.load("user://saves/torn"))
	held[held.size() - 5] ^= 1
	put("user://saves/bad", held)
	print("BAD ", slot.load("user://saves/bad"))
	put("user://saves/empty", PackedByteArray())
	print("EMPTY ", slot.load("user://saves/empty"))
	put("user://saves/one.tmp", torn)
	DirAccess.remove_absolute("user://saves/one")
	print("HALF ", slot.load("user://saves/one"))
	DirAccess.make_dir_absolute("user://saves/folder")
	print("REFUSED ", slot.save("user://saves/folder", 1, "Cid"), " ", FileAccess.file_exists("user://saves/folder.tmp"))
	for path in ["res://one", "user://../one", "user://saves/../../one", "user://", "C:/one", "one", "user://a:b"]:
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
            "AGAIN [\"loaded\", 30, \"Bea\"] [\"loaded\", 12, \"Ana\"]",
            "TORN [\"damaged\", 5, \"\"]",
            "BAD [\"damaged\", 5, \"\"]",
            "EMPTY [\"damaged\", 5, \"\"]",
            "HALF [\"loaded\", 12, \"Ana\"]",
            "REFUSED false false",
        ],
    );
    let said = |text: &str| printed.matches(text).count();
    assert_eq!(said("OUT false"), 7, "{printed}");
    assert_eq!(said("ERROR: Frameworks fault OutsidePlace"), 7, "{printed}");
    let printed = slots(true)?.play(NAME, NEXT, &[])?;
    let older = "OLDER [\"loaded\", 12, \"Ana\"] [\"loaded\", 77]";
    expect(&printed, &[older, "SAVED true"]);
    let printed = first.play(NAME, BACK, &[])?;
    expect(&printed, &["NEWER [\"newer\", 5, \"\"]"]);
    Ok(())
}
