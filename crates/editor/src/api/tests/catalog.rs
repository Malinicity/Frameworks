//! The stored catalog listed, described and placed, and two versions of a
//! document compared. No engine is started.

use super::Outcome;
use super::nodes::{Desk, desk};
use builder::Json;
use std::error::Error;
use std::fs;
use visual::catalog::{
    Availability, Catalog, Entry, Form, Owner, Parameter, READER, Slot, Type, Unavailable, write,
};
use visual::graph::DataType;
use visual::semantic::{Holding, NativeSort, Passing, Receiver};

fn method(receiver: Receiver, inputs: &[&str], output: Option<DataType>) -> Form {
    let plain = |ty| Slot {
        ty: Type::Plain(ty),
        passing: Passing::Natural,
    };
    let inputs = inputs.iter().map(|name| Parameter {
        name: (*name).into(),
        slot: plain(DataType::Float),
        default: None,
    });
    Form::Method {
        receiver,
        overridable: false,
        dynamic: false,
        reads: output.is_some(),
        inputs: inputs.collect(),
        output: output.map(plain),
    }
}

fn entry(name: &str, form: Form, availability: Availability) -> Entry {
    Entry {
        name: name.into(),
        revision: 1,
        form,
        availability,
        help: "What it does.".into(),
    }
}

fn owner(name: &str, sort: NativeSort, members: Vec<Entry>) -> Owner {
    Owner {
        name: name.into(),
        sort,
        holding: Holding::Identity,
        lineage: Vec::new(),
        required: Vec::new(),
        creatable: true,
        availability: Availability::Available,
        help: Box::default(),
        members,
    }
}

/// Store a catalog of an input singleton and a body, as a synchronization does.
pub(super) fn stored(desk: &Desk) -> Outcome {
    let here = Availability::Available;
    let lost = Availability::Unavailable(Unavailable::Address);
    let pressed = method(Receiver::Instance, &[], Some(DataType::Boolean));
    let input = Vec::from([entry("is_anything_pressed", pressed, here)]);
    let impulse = method(Receiver::Instance, &["strength"], None);
    let raw = method(Receiver::Instance, &[], None);
    let body = Vec::from([
        entry("apply_impulse", impulse, here),
        entry("move_raw", raw, lost),
    ]);
    let owners = Vec::from([
        owner("Input", NativeSort::Singleton, input),
        owner("RigidBody3D", NativeSort::Class, body),
    ]);
    store(desk, owners)
}

/// Store a catalog of `owners`.
fn store(desk: &Desk, owners: Vec<Owner>) -> Outcome {
    let catalog = Catalog::new("Godot Engine v4.8.stable", owners, Vec::new());
    let folder = desk.scratch.file(".state").join("build").join("catalog");
    fs::create_dir_all(&folder)?;
    let name = ["0a-0.5.6-", READER, ".fwcatalog"].concat();
    fs::write(folder.join(name), write(&catalog.ok_or("not well formed")?))?;
    Ok(())
}

fn words(result: &Json) -> Vec<String> {
    let items = result.get("items").map_or(&[][..], Json::list);
    let words = items.iter().filter_map(|item| item.get("kind"));
    words.filter_map(Json::text).map(str::to_owned).collect()
}

fn pins(result: &Json, side: &str) -> Vec<String> {
    let pins = result.get(side).map_or(&[][..], Json::list);
    let names = pins.iter().filter_map(|pin| pin.get("label"));
    names.filter_map(Json::text).map(str::to_owned).collect()
}

const PRESSED: &str = "catalog:call:Input.is_anything_pressed";
const IMPULSE: &str = "catalog:call:RigidBody3D.apply_impulse";

#[test]
fn the_stored_catalog_is_listed_described_and_added_from() -> Outcome {
    let desk = desk()?;
    let asked = r#"{"path":"a.fwdoc","graph":1}"#;
    let refused = desk.done("list_catalog", asked).err();
    let refused = refused.map(|error| error.to_string());
    assert!(refused.is_some_and(|said| said.contains("No catalog")));

    stored(&desk)?;
    let owners = desk.done("list_catalog", asked)?;
    assert_eq!(owners.get("total").and_then(Json::whole), Some(2));
    assert_eq!(owners.get("project_classes"), Some(&Json::Bool(false)));
    let typed = r#"{"path":"a.fwdoc","graph":1,"text":"impulse"}"#;
    assert_eq!(words(&desk.done("list_catalog", typed)?), [IMPULSE]);
    let body = r#"{"path":"a.fwdoc","graph":1,"owner":"RigidBody3D"}"#;
    let body = desk.done("list_catalog", body)?;
    let raw = "catalog:unavailable:RigidBody3D.move_raw";
    assert!(words(&body).iter().any(|word| word == raw));

    let described = [r#"{"path":"a.fwdoc","graph":1,"kind":""#, IMPULSE, r#""}"#].concat();
    let described = desk.done("describe_catalog", &described)?;
    let inputs = pins(&described, "inputs");
    let written = described.write().ok_or("not written")?;
    assert!(inputs.iter().any(|pin| pin == "strength"), "{written}");
    let effects = described.get("effects").ok_or("no effects")?;
    assert_eq!(effects.get("member").and_then(Json::text), Some("method"));
    assert_eq!(effects.get("reads_only"), Some(&Json::Bool(false)));

    let added = [
        r#"{"op":"add_node","graph":1,"kind":""#,
        IMPULSE,
        r#"","x":40},{"op":"add_node","graph":1,"kind":""#,
        PRESSED,
        r#""}"#,
    ]
    .concat();
    desk.edited(&added)?;
    let nodes = desk.done("list_nodes", asked)?;
    let written = nodes.write().ok_or("not written")?;
    assert!(written.contains("apply_impulse"), "{written}");
    assert!(written.contains("is_anything_pressed"), "{written}");

    let (code, message) = desk.refused("1", raw)?.ok_or("added")?;
    assert_eq!(code, "edit_refused");
    assert!(message.contains("raw memory"), "{message}");
    let unknown = desk.refused("1", "catalog:call:Input.nothing")?;
    assert_eq!(unknown.map(|held| held.0), Some("not_found".to_owned()));
    Ok(())
}

#[test]
fn a_document_is_compared_with_an_older_version_of_itself_only() -> Outcome {
    let desk = desk()?;
    let now = desk.scratch.file("a.fwdoc");
    fs::copy(&now, desk.scratch.file("before.fwdoc"))?;
    let same = r#"{"path":"a.fwdoc","against":"before.fwdoc"}"#;
    assert_eq!(
        desk.done("diff", same)?.get("total").and_then(Json::whole),
        Some(0)
    );

    desk.edited(r#"{"op":"add_node","graph":1,"kind":"branch"}"#)?;
    let changed = desk.done("diff", same)?;
    let changes = changed.get("changes").map_or(&[][..], Json::list);
    let added = changes
        .iter()
        .find(|change| change.get("subject").and_then(Json::text) == Some("node"));
    let added = added.ok_or("no node")?;
    assert_eq!(added.get("edited").and_then(Json::text), Some("added"));
    assert!(!added.get("facts").map_or(&[][..], Json::list).is_empty());

    desk.done("create_document", r#"{"path":"b.fwdoc"}"#)?;
    let other: Result<Json, Box<dyn Error>> =
        desk.done("diff", r#"{"path":"a.fwdoc","against":"b.fwdoc"}"#);
    let other = other.err().map(|error| error.to_string());
    assert!(other.is_some_and(|said| said.contains("different document")));
    Ok(())
}

/// A synchronization after the engine changed: an input that is now acted on
/// where it was only asked.
fn changed(desk: &Desk) -> Outcome {
    let mut pressed = method(Receiver::Instance, &[], Some(DataType::Boolean));
    if let Form::Method { reads, .. } = &mut pressed {
        *reads = false;
    }
    let input = Vec::from([entry(
        "is_anything_pressed",
        pressed,
        Availability::Available,
    )]);
    let owners = Vec::from([owner("Input", NativeSort::Singleton, input)]);
    let catalog = Catalog::new("Godot Engine v4.8.stable", owners, Vec::new());
    let folder = desk.scratch.file(".state").join("build").join("catalog");
    let name = ["0a-0.5.6-", READER, ".fwcatalog"].concat();
    fs::write(folder.join(name), write(&catalog.ok_or("not well formed")?))?;
    Ok(())
}

#[test]
fn what_the_engine_changed_is_taken_again_and_its_node_stays() -> Outcome {
    let desk = desk()?;
    stored(&desk)?;
    let added = [r#"{"op":"add_node","graph":1,"kind":""#, PRESSED, r#""}"#].concat();
    desk.edited(&added)?;
    let asked = r#"{"path":"a.fwdoc","graph":1,"node":1}"#;
    let before = desk
        .done("describe_node", asked)?
        .write()
        .ok_or("not written")?;
    assert!(!before.contains("\"Exec\""), "{before}");

    changed(&desk)?;
    desk.edited(r#"{"op":"update_members"}"#)?;
    let after = desk
        .done("describe_node", asked)?
        .write()
        .ok_or("not written")?;
    assert!(after.contains("\"Exec\""), "{after}");
    Ok(())
}

#[test]
fn a_scene_of_one_node_is_written_once_for_a_class_that_is_a_node() -> Outcome {
    let desk = desk()?;
    stored(&desk)?;
    let asked = r#"{"scene":"res://levels/yard.tscn","class":"RigidBody3D","name":"Yard"}"#;
    let refused = desk.done("create_scene", asked).err();
    // The stored catalog says nothing of what RigidBody3D extends.
    assert!(refused.is_some());
    let asked = r#"{"scene":"res://levels/yard.tscn","class":"Door","name":"Yard"}"#;
    let made = desk.done("create_scene", asked)?;
    assert_eq!(made.get("written"), Some(&Json::Bool(true)));
    let text = fs::read_to_string(desk.scratch.file("levels/yard.tscn"))?;
    assert!(
        text.contains("[node name=\"Yard\" type=\"Door\"]"),
        "{text}"
    );
    let again = desk.done("create_scene", asked).err();
    let again = again
        .map(|error| error.to_string())
        .ok_or("it was replaced")?;
    assert!(again.contains("already there"), "{again}");
    let named = r#"{"scene":"res://levels/other.tscn","class":"Door","name":"a/b"}"#;
    assert!(desk.done("create_scene", named).is_err());
    // Windows would find the folder by another case and split on `\`; an
    // exported game does neither.
    for scene in [
        "res://Levels/other.tscn",
        "res://LEVELS/new/other.tscn",
        r"res://levels\\other.tscn",
    ] {
        let asked = [r#"{"scene":""#, scene, r#"","class":"Door","name":"Yard"}"#].concat();
        assert!(desk.done("create_scene", &asked).is_err(), "{scene}");
    }
    assert!(!desk.scratch.file("levels/other.tscn").exists());
    assert!(!desk.scratch.file("levels/new").exists());
    let under = r#"{"scene":"res://levels/new/other.tscn","class":"Door","name":"Yard"}"#;
    desk.done("create_scene", under)?;
    assert!(desk.scratch.file("levels/new/other.tscn").is_file());
    Ok(())
}

#[test]
fn a_pin_the_engine_gives_no_type_takes_the_one_the_document_states() -> Outcome {
    let desk = desk()?;
    let slot = |ty, passing| Slot { ty, passing };
    let given = |name: &str, slot| Parameter {
        name: name.into(),
        slot,
        default: None,
    };
    let mut form = method(Receiver::Instance, &[], None);
    if let Form::Method { inputs, .. } = &mut form {
        let name = slot(Type::Plain(DataType::Text), Passing::Natural);
        inputs.push(given("name", name));
        inputs.push(given("value", slot(Type::Any, Passing::Variant)));
    }
    let members = Vec::from([entry("set_meta", form, Availability::Available)]);
    store(
        &desk,
        Vec::from([owner("Object", NativeSort::Class, members)]),
    )?;
    let meta = r#"{"op":"add_node","graph":1,"kind":"catalog:call:Object.set_meta","as":"meta"}"#;
    let added = desk.edited(meta)?;
    let node = added
        .get("created")
        .and_then(|held| held.list().first()?.get("node")?.whole());
    let node = node.ok_or("no node")?.to_string();
    let inspect = [r#"{"path":"a.fwdoc","graph":1,"node":"#, &node, "}"].concat();
    let held = desk.done("describe_node", &inspect)?;
    let definition = held.get("definition").ok_or("no definition")?;
    let inputs = definition.get("inputs").ok_or("no inputs")?.list();
    let pin = |label: &str| {
        let mut found = inputs.iter();
        let found = found.find(|held| held.get("label").and_then(Json::text) == Some(label));
        found
            .and_then(|held| held.get("pin")?.text())
            .ok_or("no pin")
    };
    let call = definition
        .get("symbols")
        .and_then(|held| held.list().first()?.whole());
    let call = call.ok_or("no member")?.to_string();
    let give = [
        r#"{"op":"set_input","graph":1,"node":"#,
        &node,
        r#","pin":""#,
        pin("value")?,
        r#"","value":"bool true"}"#,
    ]
    .concat();
    let message = desk.refused_with(&give)?;
    let hint = ["set_signature on symbol ", &call].concat();
    assert!(message.contains(&hint), "{message}");
    let id = |label: &str| pin(label).map(|pin| pin.trim_start_matches('p').to_string());
    let retype = [
        r#"{"op":"set_signature","symbol":"#,
        &call,
        r#","inputs":[{"symbol":"#,
        &id("name")?,
        r#","name":"name","type":"string"},{"symbol":"#,
        &id("value")?,
        r#","name":"value","type":"bool"}]}"#,
    ]
    .concat();
    desk.edited(&retype)?;
    desk.edited(&give)?;
    Ok(())
}
