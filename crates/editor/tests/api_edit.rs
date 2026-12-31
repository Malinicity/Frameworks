//! `editor api` editing a project, run as the program: a dry run writes
//! nothing, a stale revision and a refused batch leave the file as it was, and
//! what is written reads back through the queries and compiles.

use builder::{Json, parse_json};
use std::error::Error;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

type Outcome = Result<(), Box<dyn Error>>;

struct Desk(PathBuf);

impl Drop for Desk {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.0));
    }
}

fn desk(name: &str) -> Result<Desk, Box<dyn Error>> {
    let id = std::process::id().to_string();
    let root = std::env::temp_dir().join(["frameworks-api-edit-", name, "-", &id].concat());
    let desk = Desk(root);
    fs::create_dir_all(desk.0.join("game"))?;
    fs::create_dir_all(desk.0.join("state"))?;
    fs::write(
        desk.0.join("game").join("project.godot"),
        "config_version=5\n",
    )?;
    Ok(desk)
}

/// What one run of the command answered.
struct Said {
    code: Option<i32>,
    text: String,
    held: Json,
}

impl Said {
    fn receipt(&self) -> Result<&Json, Box<dyn Error>> {
        assert_eq!(self.code, Some(0), "{}", self.text);
        let receipt = self.held.get("receipt").ok_or("no receipt")?;
        Ok(receipt.get("result").ok_or("no result")?)
    }

    fn refusal(&self) -> Result<&str, Box<dyn Error>> {
        assert_eq!(self.code, Some(1), "{}", self.text);
        let code = self.held.get("refusal").and_then(|held| held.get("code"));
        Ok(code.and_then(Json::text).ok_or("no code")?)
    }

    /// The revision of the document the answer is about, as a request states it.
    fn revision(&self) -> Result<String, Box<dyn Error>> {
        let document = self.receipt()?.get("document").ok_or("no document")?;
        let revision = document.get("revision").and_then(Json::write);
        Ok(revision.ok_or("no revision")?)
    }
}

impl Desk {
    fn file(&self) -> PathBuf {
        self.0.join("game").join("door.fwdoc")
    }

    fn run(&self, flags: &[&str], verb: &str, params: &str) -> Result<Said, Box<dyn Error>> {
        let request = [
            r#"{"version":1,"id":"1","verb":""#,
            verb,
            r#"","params":"#,
            params,
            "}",
        ]
        .concat();
        let mut child = Command::new(env!("CARGO_BIN_EXE_editor"))
            .args(["api", "--project"])
            .arg(self.0.join("game"))
            .args(flags)
            .env("FRAMEWORKS_STATE", self.0.join("state"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let mut input = child.stdin.take().ok_or("no input")?;
        input.write_all(request.as_bytes())?;
        drop(input);
        let output = child.wait_with_output()?;
        let text = String::from_utf8(output.stdout)?;
        let held = parse_json(text.trim_end()).ok_or_else(|| text.clone())?;
        Ok(Said {
            code: output.status.code(),
            text,
            held,
        })
    }

    fn edit(&self, params: &str) -> Result<Said, Box<dyn Error>> {
        self.run(&["--allow-edit"], "edit_document", params)
    }

    fn read(&self, verb: &str, more: &str) -> Result<Said, Box<dyn Error>> {
        let params = [r#"{"path":"door.fwdoc""#, more, "}"].concat();
        self.run(&[], verb, &params)
    }
}

/// The parameters of an edit of the document at `revision`.
fn batch(revision: &str, more: &str, edits: &str) -> String {
    [
        r#"{"path":"door.fwdoc","revision":"#,
        revision,
        more,
        r#","edits":["#,
        edits,
        "]}",
    ]
    .concat()
}

/// A class with a member, and a function that writes the member into itself.
const BUILD: &str = r#"
{"op":"configure","library":"Doors"},
{"op":"create_graph","name":"Spare"},
{"op":"add_symbol","sort":"class","name":"Door","as":"door"},
{"op":"add_symbol","sort":"variable","name":"count","type":"i64","value":"i64 3","owner":"@door","as":"count"},
{"op":"add_symbol","sort":"function","name":"open","owner":"@door","as":"open"},
{"op":"add_symbol","sort":"signal","name":"opened","owner":"@door"},
{"op":"add_node","graph":"@open","kind":"get=@count","x":-40,"y":200,"as":"read"},
{"op":"add_node","graph":"@open","kind":"set=@count","x":360,"y":120,"as":"write"},
{"op":"connect","graph":"@open","from":{"node":0,"pin":"next"},"to":{"node":"@write","pin":"enter"}},
{"op":"connect","graph":"@open","from":{"node":"@read","pin":"value"},"to":{"node":"@write","pin":"value"}},
{"op":"move_node","graph":"@open","node":"@read","x":-60,"y":220},
{"op":"set_node","graph":"@open","node":"@write","title":"Keep","breakpoint":true}
"#;

fn items(said: &Said) -> Result<&[Json], Box<dyn Error>> {
    Ok(said.receipt()?.get("items").ok_or("no items")?.list())
}

fn named<'a>(items: &'a [Json], name: &str) -> Option<&'a Json> {
    let mut items = items.iter();
    items.find(|held| held.get("name").and_then(Json::text) == Some(name))
}

#[test]
fn the_command_edits_a_project_as_one_batch_at_an_expected_revision() -> Outcome {
    let desk = desk("batch")?;
    let new = r#"{"path":"door.fwdoc","graph":"Main"}"#;

    // Nothing edits without the flag.
    let said = desk.run(&[], "create_document", new)?;
    assert_eq!(said.refusal()?, "permission_denied");
    let dry = r#"{"path":"door.fwdoc","graph":"Main","dry_run":true}"#;
    let said = desk.run(&["--allow-edit"], "create_document", dry)?;
    assert_eq!(said.receipt()?.get("written"), Some(&Json::Bool(false)));
    assert!(!desk.file().exists());
    let made = desk.run(&["--allow-edit"], "create_document", new)?;
    let first = made.revision()?;
    let before = fs::read(desk.file())?;
    let again = desk.run(&["--allow-edit"], "create_document", new)?;
    assert_eq!(again.refusal()?, "already_exists");

    let dry = desk.edit(&batch(&first, r#","dry_run":true"#, BUILD))?;
    let held = dry.receipt()?;
    assert_eq!(held.get("written"), Some(&Json::Bool(false)));
    assert!(!held.get("changes").ok_or("no changes")?.list().is_empty());
    assert!(!held.get("created").ok_or("no ids")?.list().is_empty());
    assert!(held.get("diagnostics").is_some(), "{}", dry.text);
    assert_eq!(fs::read(desk.file())?, before);

    // Every step but the last would be done: none of them is written.
    let torn = [BUILD, r#",{"op":"remove_node","graph":"@open","node":999}"#].concat();
    let said = desk.edit(&batch(&first, "", &torn))?;
    assert_eq!(said.refusal()?, "not_found");
    assert!(said.text.contains("edit 12"), "{}", said.text);
    assert_eq!(fs::read(desk.file())?, before);

    // A document that names its library is already in the format that needs.
    assert_eq!(held.get("needs_upgrade"), Some(&Json::Bool(false)));
    let built = desk.edit(&batch(&first, "", BUILD))?;
    let second = built.revision()?;
    assert_ne!(first, second);
    let written = fs::read(desk.file())?;
    assert_ne!(written, before);

    // A newer format is only written over the file when that is accepted.
    let newer = r#"{"op":"add_symbol","sort":"variable","name":"old","type":"i64","as":"old"},
        {"op":"set_symbol","symbol":"@old","deprecated":"gone"}"#;
    let said = desk.edit(&batch(&second, "", newer))?;
    assert_eq!(said.refusal()?, "confirmation_required");
    let tried = desk.edit(&batch(&second, r#","dry_run":true"#, newer))?;
    assert_eq!(
        tried.receipt()?.get("needs_upgrade"),
        Some(&Json::Bool(true))
    );
    assert_eq!(fs::read(desk.file())?, written);

    let stale = desk.edit(&batch(&first, "", r#"{"op":"create_graph","name":"Late"}"#))?;
    assert_eq!(stale.refusal()?, "stale_revision");
    let unstated = r#"{"path":"door.fwdoc","edits":[{"op":"create_graph","name":"Late"}]}"#;
    assert_eq!(desk.edit(unstated)?.refusal()?, "malformed_request");
    assert_eq!(fs::read(desk.file())?, written);

    // What was written reads back through the queries.
    let graphs = desk.read("list_graphs", "")?;
    let graphs = items(&graphs)?;
    assert!(named(graphs, "Main").is_some() && named(graphs, "Spare").is_some());
    let body = named(graphs, "Door.open").ok_or("no body")?;
    assert_eq!(body.get("nodes").and_then(Json::whole), Some(3));
    assert_eq!(body.get("edges").and_then(Json::whole), Some(2));
    let symbols = desk.read("list_symbols", "")?;
    let symbols = items(&symbols)?;
    for name in ["Door", "count", "Door.open", "opened"] {
        assert!(named(symbols, name).is_some(), "{name}");
    }

    let checked = desk.read("validate", "")?;
    let held = checked.receipt()?;
    assert_eq!(
        held.get("compiles"),
        Some(&Json::Bool(true)),
        "{}",
        checked.text
    );
    assert_eq!(checked.revision()?, second);

    // A removal that takes nodes with it is only done when that is accepted.
    let count = named(symbols, "count").and_then(|held| held.get("symbol"));
    let count = count.and_then(Json::write).ok_or("no symbol")?;
    let remove = [r#"{"op":"remove_symbol","symbol":"#, &count, "}"].concat();
    let said = desk.edit(&batch(&second, "", &remove))?;
    assert_eq!(said.refusal()?, "confirmation_required");
    assert_eq!(fs::read(desk.file())?, written);

    let rename = [r#"{"op":"rename","symbol":"#, &count, r#","name":"total"}"#].concat();
    let renamed = desk.edit(&batch(&second, "", &rename))?;
    let third = renamed.revision()?;
    let nodes = desk.read("list_nodes", r#","graph":2"#)?;
    let uses = items(&nodes)?.iter().filter(|held| {
        let mentioned = held.get("symbols").map(Json::list);
        mentioned.and_then(<[Json]>::first).and_then(Json::write) == Some(count.clone())
    });
    assert_eq!(uses.count(), 2, "{}", nodes.text);

    let gone = desk.edit(&batch(&third, r#","confirm":true"#, &remove))?;
    let undo = gone.receipt()?.get("undo").ok_or("no undo")?;
    assert_eq!(undo.get("verb").and_then(Json::text), Some("edit_document"));
    let undo = undo
        .get("params")
        .and_then(Json::write)
        .ok_or("no params")?;
    let symbols = desk.read("list_symbols", "")?;
    assert!(named(items(&symbols)?, "total").is_none());
    let back = desk.edit(&undo)?;
    back.receipt()?;
    let symbols = desk.read("list_symbols", "")?;
    assert!(named(items(&symbols)?, "total").is_some());
    let nodes = desk.read("list_nodes", r#","graph":2"#)?;
    assert_eq!(items(&nodes)?.len(), 3);
    the_rest(&desk, &back.revision()?)
}

/// Taking connections and a node away, and renaming what has a body.
fn the_rest(desk: &Desk, revision: &str) -> Outcome {
    let symbols = desk.read("list_symbols", "")?;
    let id = |name: &str| -> Result<String, Box<dyn Error>> {
        let held = named(items(&symbols)?, name).and_then(|held| held.get("symbol"));
        Ok(held.and_then(Json::write).ok_or("no symbol")?)
    };
    let (door, open) = (id("Door")?, id("Door.open")?);
    let edits = [
        r#"{"op":"disconnect","graph":2,"from":{"node":1,"pin":"value"},"to":{"node":2,"pin":"value"}},
        {"op":"set_input","graph":2,"node":2,"pin":"value","value":"i64 7"},
        {"op":"disconnect","graph":2,"to":{"node":2,"pin":"enter"}},
        {"op":"remove_node","graph":2,"node":1},
        {"op":"rename","symbol":"#,
        &door,
        r#","name":"Gate"},{"op":"rename","symbol":"#,
        &open,
        r#","name":"shut"},{"op":"add_symbol","sort":"variable","name":"ajar","type":"bool","owner":"#,
        &open,
        "}",
    ]
    .concat();
    // A value written in an input takes a newer format.
    let said = desk.edit(&batch(revision, r#","upgrade":true"#, &edits))?;
    said.receipt()?;
    let graphs = desk.read("list_graphs", "")?;
    let body = named(items(&graphs)?, "Gate.shut").ok_or("not renamed")?;
    assert_eq!(body.get("nodes").and_then(Json::whole), Some(2));
    assert_eq!(body.get("edges").and_then(Json::whole), Some(0));
    let node = desk.read("describe_node", r#","graph":2,"node":2"#)?;
    assert!(node.text.contains(r#""value":"i64 7""#), "{}", node.text);
    let symbols = desk.read("list_symbols", "")?;
    for name in ["Gate", "Gate.shut", "ajar"] {
        assert!(named(items(&symbols)?, name).is_some(), "{name}");
    }
    Ok(())
}

impl Desk {
    fn create(&self, file: &str) -> Outcome {
        let params = [r#"{"path":""#, file, r#"","graph":"Main"}"#].concat();
        self.run(&["--allow-edit"], "create_document", &params)?
            .receipt()?;
        Ok(())
    }

    fn ask(&self, file: &str, verb: &str, more: &str) -> Result<Said, Box<dyn Error>> {
        let params = [r#"{"path":""#, file, r#"""#, more, "}"].concat();
        self.run(&[], verb, &params)
    }

    /// One batch on `file` as it is now, with whatever it takes away accepted.
    fn change(&self, file: &str, edits: &str) -> Result<Said, Box<dyn Error>> {
        self.send(file, r#","upgrade":true,"confirm":true"#, edits)
    }

    fn send(&self, file: &str, more: &str, edits: &str) -> Result<Said, Box<dyn Error>> {
        let revision = self.ask(file, "list_graphs", "")?.revision()?;
        let head = [r#"{"path":""#, file, r#"","revision":"#, &revision].concat();
        self.edit(&[&head, more, r#","edits":["#, edits, "]}"].concat())
    }

    fn id(&self, file: &str, name: &str) -> Result<String, Box<dyn Error>> {
        let symbols = self.ask(file, "list_symbols", "")?;
        let held = named(items(&symbols)?, name).and_then(|held| held.get("symbol"));
        Ok(held.and_then(Json::write).ok_or_else(|| name.to_owned())?)
    }

    /// The whole answer about one declaration, as it is written.
    fn about(&self, file: &str, name: &str) -> Result<Json, Box<dyn Error>> {
        let more = [r#","symbol":"#, &self.id(file, name)?].concat();
        let said = self.ask(file, "describe_symbol", &more)?;
        Ok(said
            .receipt()?
            .get("definition")
            .ok_or("no definition")?
            .clone())
    }

    fn graph(&self, file: &str, name: &str) -> Result<Option<Json>, Box<dyn Error>> {
        let graphs = self.ask(file, "list_graphs", "")?;
        Ok(named(items(&graphs)?, name).cloned())
    }
}

/// The names of what `held` has under `member`.
fn each<'a>(held: &'a Json, member: &str) -> Vec<&'a str> {
    let list = held.get(member).map_or(&[][..], Json::list);
    let named = list.iter().filter_map(|held| held.get("name"));
    named.filter_map(Json::text).collect()
}

fn records(held: &Json) -> String {
    let held = held.get("records").and_then(Json::write);
    held.into_iter().collect()
}

const DECLARE: &str = r#"
{"op":"add_symbol","sort":"structure","name":"Item","as":"item"},
{"op":"add_symbol","sort":"structure","name":"Bare","as":"bare"},
{"op":"add_symbol","sort":"enumeration","name":"Mode","as":"mode"},
{"op":"add_symbol","sort":"class","name":"Hinge","as":"hinge"},
{"op":"add_symbol","sort":"class","name":"Base","as":"base"},
{"op":"add_symbol","sort":"interface","name":"Openable","as":"openable"},
{"op":"add_symbol","sort":"signal","name":"swung","owner":"@hinge","as":"swung"},
{"op":"add_symbol","sort":"function","name":"turn","owner":"@hinge","as":"turn"},
{"op":"add_symbol","sort":"macro","name":"Twice","as":"twice"},
{"op":"add_symbol","sort":"variable","name":"amount","type":"i64","as":"amount"},
{"op":"add_symbol","sort":"variable","name":"state","type":"i64","owner":"@hinge","as":"state"},
{"op":"add_symbol","sort":"table","name":"Rows","owner":"@bare","as":"rows"},
{"op":"set_signature","symbol":"@item","inputs":[{"name":"label","type":"string","value":"string \"a\""},{"name":"count","type":"i64"}]},
{"op":"set_signature","symbol":"@mode","inputs":[{"name":"shut"},{"name":"open"}]},
{"op":"set_signature","symbol":"@swung","inputs":[{"name":"by","type":"f64"}]},
{"op":"set_signature","symbol":"@turn","inputs":[{"name":"angle","type":"f64"}],"outputs":[{"name":"done","type":"bool"}]},
{"op":"set_signature","symbol":"@twice","inputs":[{"name":"enter","execution":true},{"name":"held","type":"i64"}],"outputs":[{"name":"then","execution":true}]},
{"op":"set_symbol","symbol":"@state","type":"struct=@item"},
{"op":"set_symbol","symbol":"@amount","value":"i64 5"},
{"op":"set_symbol","symbol":"@swung","visibility":"private"},
{"op":"set_symbol","symbol":"@turn","owner":"@base"},
{"op":"set_symbol","symbol":"@hinge","base":"@base"},
{"op":"implement","symbol":"@hinge","interface":"@openable"},
{"op":"duplicate","symbol":"@item"}
"#;

#[test]
fn declarations_change_by_the_commands_of_the_editor() -> Outcome {
    let desk = desk("declare")?;
    let file = "front_door.fwdoc";
    desk.create(file)?;
    // The document has a class for its functions, named like its file.
    let written = fs::read_to_string(desk.0.join("game").join(file))?;
    assert!(written.contains(r#"library "FrontDoor""#), "{written}");
    let taken = r#"{"op":"add_symbol","sort":"class","name":"FrontDoor"}"#;
    assert_eq!(desk.change(file, taken)?.refusal()?, "edit_refused");

    desk.change(file, DECLARE)?.receipt()?;
    assert_eq!(
        each(&desk.about(file, "Item")?, "members"),
        ["label", "count"]
    );
    assert_eq!(
        each(&desk.about(file, "Mode")?, "members"),
        ["shut", "open"]
    );
    assert_eq!(each(&desk.about(file, "swung")?, "inputs"), ["by"]);
    let turn = desk.about(file, "Base.turn")?;
    assert_eq!(each(&turn, "inputs"), ["angle"]);
    assert_eq!(each(&turn, "outputs"), ["done"]);
    let state = desk.about(file, "state")?;
    let item = ["struct=", &desk.id(file, "Item")?].concat();
    assert_eq!(state.get("type").and_then(Json::text), Some(&*item));
    let amount = records(&desk.about(file, "amount")?);
    // A variable of the document is a constant, as the editor makes it.
    assert!(
        amount.contains("readonly") && amount.contains("i64 5"),
        "{amount}"
    );
    let swung = records(&desk.about(file, "swung")?);
    assert!(swung.contains("private"), "{swung}");
    let hinge = records(&desk.about(file, "Hinge")?);
    let base = ["base=", &desk.id(file, "Base")?].concat();
    assert!(
        hinge.contains(&base) && hinge.contains("implements"),
        "{hinge}"
    );
    assert!(desk.graph(file, "Twice")?.is_some());
    let symbols = desk.ask(file, "list_symbols", "")?;
    let structures = items(&symbols)?.iter();
    let structures =
        structures.filter(|held| held.get("sort").and_then(Json::text) == Some("structure"));
    assert_eq!(structures.count(), 3, "{}", symbols.text);

    // What the inspector does not offer is refused.
    for edit in [
        [
            r#"{"op":"set_symbol","visibility":"private","symbol":"#,
            &desk.id(file, "Item")?,
            "}",
        ],
        [
            r#"{"op":"set_signature","outputs":[],"symbol":"#,
            &desk.id(file, "swung")?,
            "}",
        ],
    ] {
        let said = desk.change(file, &edit.concat())?;
        assert_eq!(said.refusal()?, "edit_refused");
    }

    // A port that is kept is named by its identity, and keeps what is not said.
    let port = turn.get("inputs").map(Json::list).and_then(<[Json]>::first);
    let port = port
        .and_then(|held| held.get("symbol"))
        .and_then(Json::write);
    let renamed = [
        r#"{"op":"set_signature","symbol":"#,
        &desk.id(file, "Base.turn")?,
        r#","inputs":[{"symbol":"#,
        &port.ok_or("no port")?,
        r#","name":"by"}]}"#,
    ]
    .concat();
    desk.change(file, &renamed)?.receipt()?;
    let turn = desk.about(file, "Base.turn")?;
    assert_eq!(each(&turn, "inputs"), ["by"]);
    assert_eq!(each(&turn, "outputs"), ["done"]);
    assert!(
        turn.write()
            .is_some_and(|held| held.contains(r#""type":"f64""#))
    );

    // What a document holds as data is given as the records that state it.
    let held = records(&desk.about(file, "Rows")?);
    let rows = desk.about(file, "Rows")?;
    let mut lines: Vec<Json> = rows.get("records").ok_or("no records")?.list().to_vec();
    let line = [r#"row "first" struct="#, &desk.id(file, "Bare")?, " { }"].concat();
    lines.insert(1, Json::Text(line));
    let edit = [
        r#"{"op":"set_content","symbol":"#,
        &desk.id(file, "Rows")?,
        r#","records":"#,
        &Json::List(lines).write().ok_or("not written")?,
        "}",
    ]
    .concat();
    desk.change(file, &edit)?.receipt()?;
    let after = records(&desk.about(file, "Rows")?);
    assert_ne!(after, held);
    assert!(after.contains("first"), "{after}");
    Ok(())
}

#[test]
fn a_field_is_refused_with_the_edit_that_adds_one() -> Outcome {
    let desk = desk("field")?;
    let file = "a.fwdoc";
    desk.create(file)?;
    for edit in [
        r#"{"op":"add_symbol","sort":"field","name":"count"}"#,
        r#"{"op":"add_symbol","sort":"field","name":"count","type":"i64"}"#,
    ] {
        let said = desk.change(file, edit)?;
        assert_eq!(said.refusal()?, "malformed_request");
        let named = said.text.contains("set_signature") && said.text.contains("inputs");
        assert!(named, "{}", said.text);
    }
    Ok(())
}

#[test]
fn a_refused_input_value_shows_the_form_of_one() -> Outcome {
    let desk = desk("form")?;
    let file = "a.fwdoc";
    desk.create(file)?;
    let add = r#"{"op":"add_node","graph":0,"kind":"add-i64","as":"sum"},"#;
    let set = r#"{"op":"set_input","graph":0,"node":"@sum","pin":"left","value":"#;
    for value in ["10", r#""10""#] {
        let edits = [add, set, value, "}"].concat();
        let said = desk.change(file, &edits)?;
        assert_eq!(said.refusal()?, "malformed_request");
        assert!(said.text.contains("f64 10"), "{}", said.text);
    }
    let good = [add, set, r#""i64 10""#, "}"].concat();
    desk.change(file, &good)?.receipt()?;
    Ok(())
}

#[test]
fn a_structure_takes_the_records_it_answers_and_loses_a_field() -> Outcome {
    let desk = desk("fields")?;
    let file = "a.fwdoc";
    desk.create(file)?;
    let declare = concat!(
        r#"{"op":"add_symbol","sort":"structure","name":"Item","as":"item"},"#,
        r#"{"op":"set_signature","symbol":"@item","inputs":[{"name":"label","type":"string"},"#,
        r#"{"name":"count","type":"i64","value":"i64 3"}]}"#,
    );
    desk.change(file, declare)?.receipt()?;

    let item = desk.about(file, "Item")?;
    let lines = item.get("records").ok_or("no records")?.list().iter();
    let lines = lines.filter_map(Json::text);
    let lines = lines.map(|held| Json::Text(held.replace(r#""count""#, r#""total""#)));
    let sent = Json::List(lines.collect()).write().ok_or("not written")?;
    let symbol = desk.id(file, "Item")?;
    let edit = [
        r#"{"op":"set_content","symbol":"#,
        &symbol,
        r#","records":"#,
        &sent,
        "}",
    ];
    desk.change(file, &edit.concat())?.receipt()?;
    let item = desk.about(file, "Item")?;
    assert_eq!(each(&item, "members"), ["label", "total"]);
    let held = records(&item);
    assert!(held.contains("i64 3"), "{held}");

    let members = item.get("members").map_or(&[][..], Json::list);
    let field = named(members, "label").and_then(|held| held.get("symbol"));
    let field = field.and_then(Json::write).ok_or("no field")?;
    let edit = [r#"{"op":"remove_symbol","symbol":"#, &field, "}"].concat();
    desk.change(file, &edit)?.receipt()?;
    assert_eq!(each(&desk.about(file, "Item")?, "members"), ["total"]);
    Ok(())
}

const WORDS: &str = r#"
{"op":"add_symbol","sort":"structure","name":"Translation","as":"words"},
{"op":"set_signature","symbol":"@words","inputs":[{"name":"Key","type":"string"},{"name":"en","type":"string"}]},
{"op":"add_symbol","sort":"table","name":"Lines","owner":"@words","as":"lines"},
{"op":"add_row","symbol":"@lines","row":"MENU_NEW","values":{"Key":"string \"MENU_NEW\""}},
{"op":"add_row","symbol":"@lines","row":"greeting","values":{"Key":"string \"Hello\""}},
{"op":"add_symbol","sort":"widget","name":"Hud","as":"hud"},
{"op":"add_widget","symbol":"@hud","class":"Label","name":"Title","records":["text \"MENU_NEW\"","tooltip \"MENU_NEW\""]},
{"op":"add_widget","symbol":"@hud","class":"Label","name":"Other","records":["text \"greeting\""]},
{"op":"add_node","graph":0,"kind":"literal-string","as":"said"},
{"op":"set_node","graph":0,"node":"@said","value":"string \"MENU_NEW\""},
{"op":"add_node","graph":0,"kind":"print","y":200,"as":"log"},
{"op":"set_input","graph":0,"node":"@log","pin":"message","value":"string \"MENU_NEW\""}
"#;

#[test]
fn a_renamed_translation_row_is_followed_by_widgets_and_literals() -> Outcome {
    let desk = desk("words")?;
    let file = "a.fwdoc";
    desk.create(file)?;
    desk.change(file, WORDS)?.receipt()?;
    let path = desk.0.join("game").join(file);
    let before = fs::read_to_string(&path)?;
    let lines = desk.id(file, "Lines")?;
    for (row, name) in [("MENU_NEW", "MENU_START"), ("greeting", "salute")] {
        let edit = [r#"{"op":"set_row","symbol":"#, &lines, r#","row":""#, row];
        let edit = [&edit.concat(), r#"","name":""#, name, r#""}"#].concat();
        desk.change(file, &edit)?.receipt()?;
    }
    let after = fs::read_to_string(&path)?;
    assert!(!after.contains("MENU_NEW"), "{after}");
    let count = |held: &str, word: &str| held.matches(word).count();
    assert_eq!(
        count(&after, "MENU_START"),
        count(&before, "MENU_NEW"),
        "{after}"
    );
    // A row that is not asked by its name keeps its key, and what says that name stays.
    assert!(after.contains(r#"text "greeting""#), "{after}");
    assert!(after.contains(r#""Hello""#), "{after}");
    Ok(())
}

const DRAW: &str = r#"
{"op":"create_graph","name":"Scratch","as":"scratch"},
{"op":"rename_graph","graph":"@scratch","name":"Drafts"},
{"op":"add_node","graph":"@scratch","kind":"literal-i64","as":"one"},
{"op":"add_frame","graph":"@scratch","title":"Notes","nodes":["@one"],"as":"frame"},
{"op":"set_frame","graph":"@scratch","frame":"@frame","title":"Kept","x":-80,"y":-80,"width":600,"height":400},
{"op":"add_node","graph":0,"kind":"literal-i64","as":"left"},
{"op":"add_node","graph":0,"kind":"branch","y":200,"as":"gate"},
{"op":"add_node","graph":0,"kind":"add-i64","y":400,"as":"more"},
{"op":"add_node","graph":0,"kind":"branch","x":-400,"y":200,"as":"start"},
{"op":"connect","graph":0,"from":{"node":"@start","pin":"true"},"to":{"node":"@gate","pin":"enter"}},
{"op":"extract","graph":0,"nodes":["@gate"],"into":"function","name":"total","as":"total"},
{"op":"extract","graph":0,"nodes":["@more"],"into":"macro","name":"Grow"},
{"op":"duplicate","graph":0}
"#;

#[test]
fn graphs_frames_and_extraction_change_as_in_the_editor() -> Outcome {
    let desk = desk("draw")?;
    let file = "door.fwdoc";
    desk.create(file)?;
    let only = desk.change(file, r#"{"op":"delete_graph","graph":0}"#)?;
    assert_eq!(only.refusal()?, "edit_refused");

    desk.change(file, DRAW)?.receipt()?;
    let drafts = desk.graph(file, "Drafts")?.ok_or("not renamed")?;
    let frames = drafts.get("frames").ok_or("no frames")?.list();
    let frame = frames.first().ok_or("no frame")?;
    assert_eq!(frame.get("title").and_then(Json::text), Some("Kept"));
    assert_eq!(frame.get("width").and_then(Json::whole), Some(600));
    assert_eq!(
        frame.get("nodes").map(Json::list).map(<[Json]>::len),
        Some(1)
    );
    for name in ["total", "Grow", "Main copy"] {
        assert!(desk.graph(file, name)?.is_some(), "{name}");
    }
    desk.id(file, "total")?;

    let graph = drafts
        .get("graph")
        .and_then(Json::write)
        .ok_or("no graph")?;
    let number = frame.get("frame").and_then(Json::write).ok_or("no frame")?;
    let unframe = [
        r#"{"op":"set_frame","graph":"#,
        &graph,
        r#","frame":"#,
        &number,
        r#","detach":[0]},{"op":"remove_frame","graph":"#,
        &graph,
        r#","frame":"#,
        &number,
        "}",
    ]
    .concat();
    desk.change(file, &unframe)?.receipt()?;
    let drafts = desk.graph(file, "Drafts")?.ok_or("gone")?;
    assert!(drafts.get("frames").ok_or("no frames")?.list().is_empty());

    // A graph with content is deleted only when that is accepted, and the
    // body of a function leaves with its function.
    let delete = [r#"{"op":"delete_graph","graph":"#, &graph, "}"].concat();
    let asked = desk.send(file, "", &delete)?;
    assert_eq!(asked.refusal()?, "confirmation_required");
    desk.change(file, &delete)?.receipt()?;
    assert!(desk.graph(file, "Drafts")?.is_none());
    let body = desk.graph(file, "total")?.ok_or("no body")?;
    let body = body.get("graph").and_then(Json::write).ok_or("no graph")?;
    let delete = [r#"{"op":"delete_graph","graph":"#, &body, "}"].concat();
    desk.change(file, &delete)?.receipt()?;
    assert!(desk.id(file, "total").is_err());
    Ok(())
}

const LEND: &str = r#"
{"op":"add_symbol","sort":"structure","name":"Item","as":"item"},
{"op":"set_signature","symbol":"@item","inputs":[{"name":"label","type":"string"}]},
{"op":"add_symbol","sort":"class","name":"Actor","as":"actor"},
{"op":"add_symbol","sort":"function","name":"act","owner":"@actor"}
"#;

#[test]
fn what_another_document_declares_is_imported_and_taken_again() -> Outcome {
    let desk = desk("import")?;
    let (file, shared) = ("door.fwdoc", "shared.fwdoc");
    desk.create(file)?;
    desk.create(shared)?;
    desk.change(shared, LEND)?.receipt()?;
    let (item, actor) = (desk.id(shared, "Item")?, desk.id(shared, "Actor")?);
    let field = desk.about(shared, "Item")?;
    let field = field
        .get("members")
        .map(Json::list)
        .and_then(<[Json]>::first);
    let field = field
        .and_then(|held| held.get("symbol"))
        .and_then(Json::write);
    let field = field.ok_or("no field")?;

    let import = |id: &str| [r#"{"op":"import","path":"shared.fwdoc","symbol":"#, id, "}"].concat();
    let part = desk.change(file, &import(&field))?;
    assert_eq!(part.refusal()?, "edit_refused");
    // A class is declared first, and its members are taken as a step of their
    // own, as in the editor.
    let class = [
        r#"{"op":"import","path":"shared.fwdoc","as":"actor","symbol":"#,
        &actor,
        r#"},{"op":"update_import","symbol":"@actor"}"#,
    ]
    .concat();
    let both = [import(&item), class].join(",");
    desk.change(file, &both)?.receipt()?;
    assert_eq!(each(&desk.about(file, "Item")?, "members"), ["label"]);
    assert_eq!(each(&desk.about(file, "Actor")?, "members"), ["act"]);

    let more = [
        r#"{"op":"set_signature","symbol":"#,
        &item,
        r#","inputs":[{"symbol":"#,
        &field,
        r#","name":"label"},{"name":"count","type":"i64"}]},
        {"op":"add_symbol","sort":"function","name":"rest","owner":"#,
        &actor,
        "}",
    ]
    .concat();
    desk.change(shared, &more)?.receipt()?;
    let again = |id: String| [r#"{"op":"update_import","symbol":"#, &id, "}"].concat();
    let both = [
        again(desk.id(file, "Item")?),
        again(desk.id(file, "Actor")?),
    ]
    .join(",");
    desk.change(file, &both)?.receipt()?;
    assert_eq!(
        each(&desk.about(file, "Item")?, "members"),
        ["label", "count"]
    );
    assert_eq!(
        each(&desk.about(file, "Actor")?, "members"),
        ["act", "rest"]
    );
    Ok(())
}

const FIRST_WORK: &str = r#"
{"op":"add_symbol","sort":"class","name":"Door","as":"door"},
{"op":"add_symbol","sort":"function","name":"open","owner":"@door","as":"open"},
{"op":"set_symbol","symbol":"@door","ability":true}"#;

#[test]
fn a_document_that_holds_nothing_takes_its_first_edit_without_asking() -> Outcome {
    let desk = desk("first-edit")?;
    desk.create("fresh.fwdoc")?;
    let tried = desk.send("fresh.fwdoc", r#","dry_run":true"#, FIRST_WORK)?;
    let needs = tried.receipt()?.get("needs_upgrade").cloned();
    assert_eq!(needs, Some(Json::Bool(false)));
    desk.send("fresh.fwdoc", "", FIRST_WORK)?.receipt()?;
    let kept: Vec<_> = fs::read_dir(&desk.0)?
        .filter_map(Result::ok)
        .filter(|held| held.file_name().to_string_lossy().ends_with(".bak"))
        .collect();
    assert!(kept.is_empty(), "{kept:?}");
    // Once it holds something, a newer format is asked about again.
    desk.create("held.fwdoc")?;
    let class = r#"{"op":"add_symbol","sort":"class","name":"Gate"}"#;
    desk.send("held.fwdoc", "", class)?.receipt()?;
    let newer = r#"{"op":"add_symbol","sort":"variable","name":"old","type":"i64","as":"old"},
        {"op":"set_symbol","symbol":"@old","deprecated":"gone"}"#;
    let said = desk.send("held.fwdoc", "", newer)?;
    assert_eq!(said.refusal()?, "confirmation_required");
    Ok(())
}
