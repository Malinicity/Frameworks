//! Numbers given to a conversation as it starts, in the engine: a graph starts dialogues with
//! them, and the first branch and line show what arrived.

#[path = "saved_content/author.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod author;
#[path = "saved_content/content.rs"]
#[allow(dead_code, reason = "the versions this test has no use for")]
mod content;
#[path = "engine/launch.rs"]
mod launch;
#[path = "graph_members/project.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod project;
#[path = "../../compiler/tests/cases/support.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod support;
#[path = "../../compiler/tests/tables/mod.rs"]
mod tables;

use author::{Arg, Author, Value};
use builder::{Profile, Store, install};
use compiler::{Input, compile};
use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use support::{Fixture, Made, Outcome};
use visual::authoring::Authoring;
use visual::graph::{Pin, SymbolId};
use visual::semantic::{Beat, Check, Content, Dialogue, Held, Then};

const NAME: &str = "dialogue-numbers";
const SCENE: &str = "[gd_scene format=3]\n\n\
[node name=\"Driver\" type=\"Driver\"]\n\n\
[node name=\"Hero\" type=\"Node\" parent=\".\"]\n\n\
[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Hero\"]\n\n\
[node name=\"Talk\" type=\"DialogueRunner\" parent=\"Hero\"]\n";

fn say(text: &str, then: Then) -> Beat {
    Beat::Say {
        speaker: 1,
        text: text.into(),
        then,
    }
}

/// `price` greets by what slot 0 holds; `named` has the player type into slot 1.
fn dialogues(authoring: &Authoring) -> Made<Authoring> {
    let price = vec![
        Beat::Branch {
            checks: vec![Check::Number {
                key: 0,
                at_least: 5,
            }],
            then: Then::Beat(1),
            otherwise: Then::Beat(2),
        },
        say("Rich: {0} gold, {1} herbs.", Then::End),
        say("Poor: {0} gold.", Then::End),
    ];
    let named = vec![
        Beat::Ask {
            into: 1,
            then: Then::Beat(1),
        },
        say("{1} pays {0}.", Then::End),
    ];
    let mut data = authoring.snapshot().map_err(|error| error.message())?;
    for (id, name, beats) in [(96_000, "price", price), (96_001, "named", named)] {
        data.symbols.contents.push(Content {
            id: SymbolId::new(id),
            name: name.into(),
            what: Held::Dialogue(Dialogue { beats }),
        });
    }
    Ok(Authoring::restore(&data).map_err(|error| error.message())?)
}

struct Driver {
    talk: Value,
    heard: Value,
}

impl Driver {
    /// Start `name` with the numbers the file holds, one per byte, and go on by `taken`.
    fn start(
        &self,
        author: &mut Author<'_>,
        folder: &Path,
        (name, numbers): (&'static str, &str),
        taken: bool,
    ) -> Outcome {
        let from = [Arg::Text(path(folder, numbers))];
        let numbers = author.stat(("FileAccess", "get_file_as_bytes"), &from)?;
        let args = [Arg::Name(name), Arg::Wire(numbers)];
        let said = author.ask(("DialogueRunner", "start_dialogue_with"), self.talk, &args)?;
        author.only(said, if taken { Pin::True } else { Pin::False })
    }

    /// Write the line on screen down and end the conversation.
    fn hear(&self, author: &mut Author<'_>) -> Outcome {
        let line = author.ask(("DialogueRunner", "current_line"), self.talk, &[])?;
        author.run(("FileAccess", "store_line"), self.heard, &[Arg::Wire(line)])?;
        author.run(("DialogueRunner", "continue_dialogue"), self.talk, &[])
    }

    fn idle(&self, author: &mut Author<'_>) -> Outcome {
        let running = author.ask(("DialogueRunner", "is_running"), self.talk, &[])?;
        author.only(running, Pin::False)
    }
}

fn path(folder: &Path, file: &str) -> String {
    folder.join(file).to_string_lossy().into_owned()
}

fn body(author: &mut Author<'_>, folder: &Path) -> Outcome {
    author.says("START")?;
    let to = [Arg::Text(path(folder, "heard")), Arg::Count(2)];
    let driver = Driver {
        talk: author.find("DialogueRunner", "Hero/Talk")?,
        heard: author.stat(("FileAccess", "open"), &to)?,
    };

    driver.start(author, folder, ("price", "rich"), true)?;
    // A conversation under way is not replaced.
    driver.start(author, folder, ("price", "poor"), false)?;
    driver.hear(author)?;
    author.says("rich")?;

    driver.start(author, folder, ("price", "poor"), true)?;
    driver.hear(author)?;
    author.says("poor")?;

    driver.start(author, folder, ("price", "eleven"), false)?;
    driver.idle(author)?;
    let args = [Arg::Count(0)];
    let kept = author.ask(("DialogueRunner", "get_session_int"), driver.talk, &args)?;
    author.equals(kept, 2, "too many refused, nothing changed")?;
    driver.start(author, folder, ("named", "poor_twice"), false)?;
    driver.idle(author)?;
    author.says("typed slot refused")?;

    let args = [Arg::Name("price")];
    author.run(("DialogueRunner", "start_dialogue"), driver.talk, &args)?;
    driver.hear(author)?;
    author.says("plain")?;

    driver.start(author, folder, ("named", "poor"), true)?;
    let typed = [Arg::Text("Ada".into())];
    author.run(("DialogueRunner", "submit_text"), driver.talk, &typed)?;
    driver.hear(author)?;
    author.run(("FileAccess", "close"), driver.heard, &[])?;
    author.says("DONE")
}

#[test]
fn numbers_given_at_the_start_reach_the_first_branch_and_line() -> Outcome {
    let library = project::sample()?;
    let ours = [String::from("Driver")];
    let catalog = project::catalog(&library, NAME, &ours)?;
    let folder = project::repository().join("target/dialogue-numbers-files");
    launch::clear(&folder)?;
    fs::create_dir_all(&folder)?;
    let folder = folder.canonicalize()?;
    for (file, numbers) in [
        ("rich", &[7_u8, 3][..]),
        ("poor", &[2]),
        ("poor_twice", &[2, 4]),
        ("eleven", &[1; 11]),
    ] {
        fs::write(folder.join(file), numbers)?;
    }

    let fixture = Fixture::new(0x10B5)?;
    let fixture = Author::driver(fixture, &catalog, |author| body(author, &folder))?;
    let authoring = content::declare(&fixture.authoring, content::Version::First)?;
    let authoring = dialogues(&authoring)?;
    let input = Input::capture(&authoring, |_| None)?.agreeing(&catalog, true)?;
    let generated = compile(&input)?;
    let repository = project::repository();
    let store = Store::open(&repository.join("target/game-store-debug"))?;
    let built = store.build(&generated, Profile::Debug, &AtomicBool::new(false))?;
    let project = repository.join(["target/game-project-", NAME].concat());
    launch::clear(&project)?;
    install(&built.generation, &project)?;
    let settings = "config_version=5\n\n[application]\nconfig/name=\"dialogue_numbers\"\nrun/main_scene=\"res://main.tscn\"\n";
    fs::write(project.join("project.godot"), settings)?;
    fs::write(project.join("main.tscn"), SCENE)?;

    let run = project::Running::start(&project, "engine.log", &["--quit-after", "10"])?;
    let said = run.finished()?;
    let graph: Vec<&str> = said
        .lines()
        .skip_while(|line| *line != "START")
        .filter(|line| {
            !["ERROR:", "WARNING:", " "]
                .iter()
                .any(|p| line.starts_with(p))
        })
        .collect();
    let steps = [
        "START",
        "rich",
        "poor",
        "too many refused, nothing changed",
        "typed slot refused",
        "plain",
        "DONE",
    ];
    assert_eq!(graph, steps, "{said}");
    let heard = fs::read_to_string(folder.join("heard"))?;
    let lines = [
        "Rich: 7 gold, 3 herbs.",
        "Poor: 2 gold.",
        "Poor: 0 gold.",
        "Ada pays 2.",
    ];
    assert_eq!(heard.lines().collect::<Vec<_>>(), lines, "{said}");
    let errors: Vec<&str> = said.lines().filter(|l| l.starts_with("ERROR:")).collect();
    let refusals = [
        "it takes at most 10 numbers",
        "it keeps typed text in slot 1, which was given a number",
    ];
    assert_eq!(errors.len(), refusals.len(), "{said}");
    for (error, why) in errors.iter().zip(refusals) {
        assert!(error.contains(why), "{error}");
    }
    Ok(())
}
