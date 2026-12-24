//! `editor api` compiling a project, run as the program: what an untrusted
//! project is refused with and left as, where a broken graph is told, and a
//! trusted publication with the real engine.

use builder::{Json, parse_json};
use std::error::Error;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

type Outcome = Result<(), Box<dyn Error>>;
type Files = Vec<(PathBuf, Vec<u8>)>;

struct Desk(PathBuf);

impl Drop for Desk {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.0));
    }
}

fn desk(name: &str) -> Result<Desk, Box<dyn Error>> {
    let id = std::process::id().to_string();
    let root = std::env::temp_dir().join(["frameworks-api-", name, "-", &id].concat());
    let desk = Desk(root);
    fs::create_dir_all(desk.0.join("game"))?;
    fs::create_dir_all(desk.0.join("state"))?;
    fs::write(
        desk.0.join("game").join("project.godot"),
        "config_version=5\n",
    )?;
    Ok(desk)
}

/// Every file under `folder` with what it holds.
fn held(folder: &Path) -> Result<Files, Box<dyn Error>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() {
            found.append(&mut held(&path)?);
        } else {
            let bytes = fs::read(&path)?;
            found.push((path, bytes));
        }
    }
    found.sort();
    Ok(found)
}

impl Desk {
    /// The exit code of the command and what it answered.
    fn run(
        &self,
        flags: &[&str],
        verb: &str,
        params: &str,
    ) -> Result<(Option<i32>, Json), Box<dyn Error>> {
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
        Ok((output.status.code(), held))
    }

    /// A document with a class whose function sets a variable. With `fed` the
    /// value is written; without it the input is left open.
    fn author(&self, fed: bool) -> Outcome {
        let new = r#"{"path":"door.fwdoc","graph":"Main"}"#;
        let (code, made) = self.run(&["--allow-edit"], "create_document", new)?;
        assert_eq!(code, Some(0), "{:?}", made.write());
        let revision = result(&made)?.get("document");
        let revision = revision.and_then(|held| held.get("revision"));
        let revision = revision.and_then(Json::write).ok_or("no revision")?;
        let value = if fed {
            r#",{"op":"set_input","graph":"@open","node":"@write","pin":"value","value":"i64 7"}"#
        } else {
            ""
        };
        let edits = [
            r#"{"path":"door.fwdoc","upgrade":true,"revision":"#,
            &revision,
            r#","edits":[
            {"op":"configure","library":"Doors"},
            {"op":"add_symbol","sort":"class","name":"Door","as":"door"},
            {"op":"add_symbol","sort":"variable","name":"count","type":"i64","value":"i64 3","owner":"@door","as":"count"},
            {"op":"add_symbol","sort":"function","name":"open","owner":"@door","as":"open"},
            {"op":"add_node","graph":"@open","kind":"set=@count","x":360,"y":120,"as":"write"},
            {"op":"connect","graph":"@open","from":{"node":0,"pin":"next"},"to":{"node":"@write","pin":"enter"}}"#,
            value,
            "]}",
        ]
        .concat();
        let (code, edited) = self.run(&["--allow-edit"], "edit_document", &edits)?;
        assert_eq!(code, Some(0), "{:?}", edited.write());
        Ok(())
    }
}

fn result(held: &Json) -> Result<&Json, Box<dyn Error>> {
    let receipt = held.get("receipt").ok_or("no receipt")?;
    Ok(receipt.get("result").ok_or("no result")?)
}

fn refusal(held: &Json) -> Option<&str> {
    held.get("refusal")?.get("code")?.text()
}

const ALL: [&str; 3] = [
    "--allow-compile",
    "--allow-execute",
    "--allow-artifact-write",
];
const DEBUG: &str = r#"{"profile":"debug"}"#;

#[test]
fn an_untrusted_project_is_not_built_and_a_broken_graph_is_located() -> Outcome {
    let desk = desk("refused")?;
    desk.author(false)?;
    // Any file will do for the engine: it is never started.
    let engine = env!("CARGO_BIN_EXE_editor");
    let before = held(&desk.0)?;

    for verb in ["build", "publish"] {
        let flags = [ALL[0], ALL[1], ALL[2], "--godot", engine];
        let (code, said) = desk.run(&flags, verb, DEBUG)?;
        assert_eq!(code, Some(1));
        assert_eq!(refusal(&said), Some("untrusted_project"), "{verb}");
        // Trust gives no permission.
        let (_, said) = desk.run(&["--trust", "--godot", engine], verb, DEBUG)?;
        assert_eq!(refusal(&said), Some("permission_denied"), "{verb}");
    }

    // Changes are accepted by the digest of their list, never by a flag.
    let flags = [ALL[0], ALL[1], ALL[2], "--godot", engine];
    let blind = r#"{"profile":"debug","accept_changes":true}"#;
    let (_, said) = desk.run(&flags, "publish", blind)?;
    assert_eq!(refusal(&said), Some("malformed_request"));
    let twice = r#"{"class":"A","function":"b","arguments":{"n":"1","n":"2"}}"#;
    let (_, said) = desk.run(&flags, "run_tool", twice)?;
    assert_eq!(refusal(&said), Some("malformed_request"));

    let (code, said) = desk.run(&[ALL[0]], "compile", "{}")?;
    assert_eq!(code, Some(1));
    let answer = result(&said)?;
    assert_eq!(answer.get("compiles"), Some(&Json::Bool(false)));
    let refusals = answer.get("refusals").ok_or("no refusals")?.list();
    let at = refusals.first().ok_or("nothing is said")?;
    assert_eq!(at.get("pin").and_then(Json::text), Some("value"));
    for name in ["document", "graph", "node"] {
        assert!(!matches!(at.get(name), None | Some(Json::Null)), "{name}");
    }
    assert_eq!(held(&desk.0)?, before);
    Ok(())
}

/// With the real engine and Cargo: run by name, it takes minutes.
#[test]
#[ignore = "builds the game library with the engine"]
fn a_trusted_project_is_built_and_then_published_by_its_own_step() -> Outcome {
    let engine = std::env::var("GDRUST_GODOT_BIN")?;
    let desk = desk("built")?;
    desk.author(true)?;
    let installed = desk.0.join("game").join("frameworks_generated");

    let flags = [ALL[0], ALL[1], "--trust", "--godot", &engine];
    let (code, said) = desk.run(&flags, "build", DEBUG)?;
    assert_eq!(code, Some(0), "{:?}", said.write());
    let answer = result(&said)?;
    assert_eq!(answer.get("published"), Some(&Json::Bool(false)));
    let built = answer.get("built").ok_or("nothing was built")?;
    assert!(built.get("identity").and_then(Json::text).is_some());
    assert!(!installed.exists(), "building published");

    let flags = [ALL[0], ALL[1], ALL[2], "--trust", "--godot", &engine];
    let (code, said) = desk.run(&flags, "publish", DEBUG)?;
    assert_eq!(code, Some(0), "{:?}", said.write());
    let answer = result(&said)?;
    assert_eq!(answer.get("published"), Some(&Json::Bool(true)));
    assert!(installed.exists());
    // The flag was of those invocations alone.
    assert!(!desk.0.join("state").join("preferences.txt").exists());
    let flags = [ALL[0], ALL[1], "--godot", &engine];
    let (_, said) = desk.run(&flags, "build", DEBUG)?;
    assert_eq!(refusal(&said), Some("untrusted_project"));
    Ok(())
}
