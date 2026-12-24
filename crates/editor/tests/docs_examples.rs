//! Every JSON example of `docs/llms.md`, sent in the order it is written to the
//! program itself, on a new project. An answer has to hold what the document
//! shows: an object may hold more, a list is compared whole and `"..."` stands
//! for any value.

use builder::{Json, parse_json};
use std::error::Error;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

type Outcome = Result<(), Box<dyn Error>>;

const DOCUMENT: &str = include_str!("../../../docs/llms.md");

/// A fenced JSON block: the words after `json` and what it holds.
struct Block {
    line: usize,
    kind: String,
    flags: Vec<String>,
    held: Json,
}

/// What is wrong, at its line of the document.
fn at_line(line: usize, why: &str) -> String {
    ["line ", &line.to_string(), ": ", why].concat()
}

fn blocks() -> Result<Vec<Block>, Box<dyn Error>> {
    let mut found = Vec::new();
    let mut lines = DOCUMENT.lines().enumerate();
    while let Some((at, line)) = lines.next() {
        let Some(words) = line.strip_prefix("```json") else {
            continue;
        };
        let line = at + 1;
        let mut words = words.split_whitespace().map(str::to_owned);
        let kind = words.next();
        let kind = kind.ok_or_else(|| at_line(line, "the block says no kind"))?;
        let body: Vec<&str> = lines
            .by_ref()
            .map(|(_, held)| held)
            .take_while(|held| *held != "```")
            .collect();
        let held = parse_json(&body.join("\n"));
        let held = held.ok_or_else(|| at_line(line, "not JSON"))?;
        found.push(Block {
            line,
            kind,
            flags: words.collect(),
            held,
        });
    }
    Ok(found)
}

/// What earlier answers gave that later requests refer to.
#[derive(Default)]
struct Given {
    first: Option<Json>,
    revision: Option<Json>,
    undo: Option<Json>,
}

impl Given {
    fn filled(&self, held: &Json) -> Result<Json, Box<dyn Error>> {
        let named = |held: &Option<Json>| held.clone().ok_or("nothing gave that value yet");
        Ok(match held {
            Json::Text(word) if word == "$first" => named(&self.first)?,
            Json::Text(word) if word == "$revision" => named(&self.revision)?,
            Json::Text(word) if word == "$undo" => named(&self.undo)?,
            Json::List(items) => {
                let items = items.iter().map(|item| self.filled(item));
                Json::List(items.collect::<Result<_, _>>()?)
            }
            Json::Object(members) => {
                let members = members
                    .iter()
                    .map(|(name, held)| Ok((name.clone(), self.filled(held)?)));
                Json::Object(members.collect::<Result<_, Box<dyn Error>>>()?)
            }
            other => other.clone(),
        })
    }

    fn keep(&mut self, answer: &Json) {
        let result = answer.get("receipt").and_then(|held| held.get("result"));
        let document = result.and_then(|held| held.get("document"));
        let revision = document.and_then(|held| held.get("revision"));
        if let Some(revision) = revision.filter(|held| **held != Json::Null) {
            self.revision = Some(revision.clone());
            self.first.get_or_insert_with(|| revision.clone());
        }
        let undo = result.and_then(|held| held.get("undo"));
        if let Some(params) = undo.and_then(|held| held.get("params")) {
            self.undo = Some(params.clone());
        }
    }
}

/// Where `answer` does not hold what `shown` says, if anywhere.
fn differs(shown: &Json, answer: &Json, at: &str) -> Option<String> {
    match (shown, answer) {
        (Json::Text(word), _) if word == "..." => None,
        (Json::Object(members), Json::Object(_)) => members.iter().find_map(|(name, held)| {
            let at = [at, ".", name].concat();
            match answer.get(name) {
                Some(found) => differs(held, found, &at),
                None => Some([&at, " is missing"].concat()),
            }
        }),
        (Json::List(shown), Json::List(found)) if shown.len() == found.len() => {
            let mut pairs = shown.iter().zip(found).enumerate();
            pairs.find_map(|(index, (shown, found))| {
                let at = [at, "[", &index.to_string(), "]"].concat();
                differs(shown, found, &at)
            })
        }
        _ if shown == answer => None,
        _ => Some([at, " is not what is shown"].concat()),
    }
}

struct Desk(PathBuf);

impl Drop for Desk {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.0));
    }
}

fn desk() -> Result<Desk, Box<dyn Error>> {
    let id = std::process::id().to_string();
    let desk = Desk(std::env::temp_dir().join(["frameworks-docs-", &id].concat()));
    fs::create_dir_all(desk.0.join("game"))?;
    fs::create_dir_all(desk.0.join("state"))?;
    fs::write(
        desk.0.join("game").join("project.godot"),
        "config_version=5\n",
    )?;
    Ok(desk)
}

impl Desk {
    fn start(&self, adapter: &str, flags: &[String]) -> Result<Child, Box<dyn Error>> {
        let state = self.0.join("state");
        // Any file will do for the engine: no example starts it.
        let engine = env!("CARGO_BIN_EXE_editor");
        let flags = flags.iter().map(|flag| match flag.as_str() {
            "$engine" => engine,
            other => other,
        });
        let child = Command::new(env!("CARGO_BIN_EXE_editor"))
            .args([adapter, "--project"])
            .arg(self.0.join("game"))
            .args(flags)
            .env("FRAMEWORKS_STATE", &state)
            .env("LOCALAPPDATA", &state)
            .env("APPDATA", &state)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        Ok(child)
    }

    /// One request of `editor api`: its exit code and its answer.
    fn api(&self, flags: &[String], request: &str) -> Result<(Option<i32>, Json), Box<dyn Error>> {
        let mut child = self.start("api", flags)?;
        let mut input = child.stdin.take().ok_or("no input")?;
        input.write_all(request.as_bytes())?;
        drop(input);
        let output = child.wait_with_output()?;
        let text = String::from_utf8(output.stdout)?;
        let answer = parse_json(text.trim_end()).ok_or_else(|| text.clone())?;
        Ok((output.status.code(), answer))
    }

    /// One message to a server of its own, which ends once it has answered.
    fn mcp(&self, flags: &[String], message: &str) -> Result<Json, Box<dyn Error>> {
        let mut child = self.start("mcp", flags)?;
        let mut input = child.stdin.take().ok_or("no input")?;
        input.write_all(message.as_bytes())?;
        input.write_all(b"\n")?;
        input.flush()?;
        let mut line = String::new();
        BufReader::new(child.stdout.take().ok_or("no output")?).read_line(&mut line)?;
        drop(input);
        child.wait()?;
        Ok(parse_json(line.trim_end()).ok_or_else(|| line.clone())?)
    }
}

#[test]
fn every_example_of_the_document_is_what_the_program_answers() -> Outcome {
    let desk = desk()?;
    let mut given = Given::default();
    let mut blocks = blocks()?.into_iter();
    let mut ran = 0;
    while let Some(asked) = blocks.next() {
        let line = asked.line;
        let shown = blocks.next();
        let shown = shown.ok_or_else(|| at_line(line, "no answer is shown"))?;
        let request = given.filled(&asked.held)?.write();
        let request = request.ok_or("the request cannot be written")?;
        let answer = match (asked.kind.as_str(), shown.kind.as_str()) {
            ("request", "answer") => {
                let (code, answer) = desk.api(&asked.flags, &request)?;
                let outcome = answer.get("outcome").and_then(Json::text);
                let expected = i32::from(outcome != Some("done"));
                assert_eq!(code, Some(expected), "line {line}: exit code");
                given.keep(&answer);
                answer
            }
            ("mcp", "mcp-answer") => desk.mcp(&asked.flags, &request)?,
            _ => return Err(at_line(line, "not a request and its answer").into()),
        };
        if let Some(why) = differs(&shown.held, &answer, "answer") {
            let said = answer.write().ok_or("the answer cannot be written")?;
            return Err(at_line(shown.line, &[&why, "\n", &said].concat()).into());
        }
        ran += 1;
    }
    assert!(ran > 0, "the document has no example");
    Ok(())
}
