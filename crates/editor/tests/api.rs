//! `editor api` run as the program: what it answers, how it ends and that a
//! query leaves the project and the state folder as they were.

use std::error::Error;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use visual::document::{DocumentData, DocumentId, GraphId, NamedGraph, encode};
use visual::graph::GraphData;

type Outcome = Result<(), Box<dyn Error>>;
type Files = Vec<(PathBuf, Vec<u8>)>;

struct Desk(PathBuf);

impl Drop for Desk {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.0));
    }
}

/// A project of one document with an empty graph, beside a document that is
/// not part of it.
fn desk() -> Result<Desk, Box<dyn Error>> {
    let id = std::process::id().to_string();
    let root = std::env::temp_dir().join(["frameworks-api-", &id].concat());
    let desk = Desk(root);
    fs::create_dir_all(desk.0.join("game"))?;
    fs::create_dir_all(desk.0.join("state"))?;
    fs::write(
        desk.0.join("game").join("project.godot"),
        "config_version=5\n",
    )?;
    let graph = NamedGraph {
        id: GraphId::new(0),
        name: "Main".into(),
        data: GraphData::default(),
    };
    let held = DocumentData::new(DocumentId::new(5), vec![graph]);
    let text = encode(&held).map_err(|_| "not encoded")?;
    fs::write(desk.0.join("game").join("door.fwdoc"), &text)?;
    fs::write(desk.0.join("outside.fwdoc"), text)?;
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
    /// The exit code of the command and what it wrote.
    fn api(&self, request: &[u8]) -> Result<(Option<i32>, String), Box<dyn Error>> {
        let mut child = Command::new(env!("CARGO_BIN_EXE_editor"))
            .args(["api", "--project"])
            .arg(self.0.join("game"))
            .env("FRAMEWORKS_STATE", self.0.join("state"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let mut input = child.stdin.take().ok_or("no input")?;
        // The command stops reading at its limit, so the rest may not go in.
        let sent = input.write_all(request);
        drop(input);
        let output = child.wait_with_output()?;
        if let Err(error) = sent
            && error.kind() != std::io::ErrorKind::BrokenPipe
            && output.stdout.is_empty()
        {
            return Err(error.into());
        }
        let said = String::from_utf8(output.stdout)?;
        Ok((output.status.code(), said))
    }
}

#[test]
fn the_command_queries_a_project_and_writes_nothing() -> Outcome {
    let desk = desk()?;
    let before = held(&desk.0)?;

    let request = br#"{"version":1,"id":"1","verb":"list_graphs","params":{"path":"door.fwdoc"}}"#;
    let (code, said) = desk.api(request)?;
    assert_eq!(code, Some(0), "{said}");
    let start = r#"{"version":1,"id":"1","outcome":"done","receipt":{"verb":"list_graphs","#;
    assert!(said.starts_with(start), "{said}");
    let page = r#""total":1,"offset":0,"next":null,"items":[{"graph":0,"name":"Main""#;
    assert!(said.contains(page), "{said}");

    let request =
        br#"{"version":1,"id":"2","verb":"list_graphs","params":{"path":"../outside.fwdoc"}}"#;
    let (code, said) = desk.api(request)?;
    assert_eq!(code, Some(1));
    assert!(said.contains(r#""code":"outside_project""#), "{said}");

    let long = vec![b' '; (1 << 20) + 4096];
    let (code, said) = desk.api(&long)?;
    assert_eq!(code, Some(1));
    assert!(said.contains(r#""code":"payload_too_large""#), "{said}");

    assert_eq!(held(&desk.0)?, before);
    Ok(())
}
