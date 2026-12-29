//! An answer that asks two things, in the engine: it is offered and can be taken only when
//! both hold.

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
use visual::semantic::{Beat, Check, Content, Dialogue, Held, Offer, Then};

const NAME: &str = "dialogue-conditions";
const SCENE: &str = "[gd_scene format=3]\n\n\
[node name=\"Driver\" type=\"Driver\"]\n\n\
[node name=\"Hero\" type=\"Node\" parent=\".\"]\n\n\
[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Hero\"]\n\n\
[node name=\"Talk\" type=\"DialogueRunner\" parent=\"Hero\"]\n";

/// Slot 0 is five or more and slot 1 is two or more.
fn both() -> Vec<Check> {
    vec![
        Check::Number {
            key: 0,
            at_least: 5,
        },
        Check::Number {
            key: 1,
            at_least: 2,
        },
    ]
}

/// The first answer is grayed and the second hidden unless both numbers are reached.
fn dialogues(authoring: &Authoring) -> Made<Authoring> {
    let answer = |text: &str, shown, usable, then| Offer {
        text: text.into(),
        disabled: None,
        shown,
        usable,
        then,
    };
    let beats = vec![
        Beat::Offer {
            options: vec![
                answer("Pay.", vec![Check::Always], both(), Then::Beat(1)),
                answer("Whisper.", both(), vec![Check::Always], Then::End),
                answer(
                    "Leave.",
                    vec![Check::Always],
                    vec![Check::Always],
                    Then::End,
                ),
            ],
        },
        Beat::Say {
            speaker: 1,
            text: "Paid.".into(),
            then: Then::End,
        },
    ];
    let mut data = authoring.snapshot().map_err(|error| error.message())?;
    data.symbols.contents.push(Content {
        id: SymbolId::new(96_200),
        name: "gate".into(),
        what: Held::Dialogue(Dialogue { beats }),
    });
    Ok(Authoring::restore(&data).map_err(|error| error.message())?)
}

struct Driver {
    talk: Value,
}

impl Driver {
    /// Ask the question with the numbers of a file, one per byte, and say what is offered.
    fn offered(
        &self,
        author: &mut Author<'_>,
        folder: &Path,
        numbers: &str,
        (count, open): (i64, bool),
        words: &str,
    ) -> Outcome {
        author.run(("DialogueRunner", "cancel_dialogue"), self.talk, &[])?;
        let from = [Arg::Text(path(folder, numbers))];
        let numbers = author.stat(("FileAccess", "get_file_as_bytes"), &from)?;
        let args = [Arg::Name("gate"), Arg::Wire(numbers)];
        let said = author.ask(("DialogueRunner", "start_dialogue_with"), self.talk, &args)?;
        author.only(said, Pin::True)?;
        let seen = author.ask(("DialogueRunner", "choice_count"), self.talk, &[])?;
        author.equals(seen, count, words)?;
        let first = [Arg::Count(0)];
        let usable = author.ask(("DialogueRunner", "choice_enabled"), self.talk, &first)?;
        author.only(usable, if open { Pin::True } else { Pin::False })?;
        let taken = author.ask(("DialogueRunner", "choose"), self.talk, &first)?;
        author.only(taken, if open { Pin::True } else { Pin::False })
    }
}

fn path(folder: &Path, file: &str) -> String {
    folder.join(file).to_string_lossy().into_owned()
}

fn body(author: &mut Author<'_>, folder: &Path) -> Outcome {
    author.says("START")?;
    let driver = Driver {
        talk: author.find("DialogueRunner", "Hero/Talk")?,
    };
    let to = [Arg::Text(path(folder, "heard")), Arg::Count(2)];
    let heard = author.stat(("FileAccess", "open"), &to)?;
    driver.offered(author, folder, "first_short", (2, false), "one hidden")?;
    author.says("first short")?;
    driver.offered(author, folder, "second_short", (2, false), "one hidden")?;
    author.says("second short")?;
    driver.offered(author, folder, "both", (3, true), "all offered")?;
    let line = author.ask(("DialogueRunner", "current_line"), driver.talk, &[])?;
    author.run(("FileAccess", "store_line"), heard, &[Arg::Wire(line)])?;
    author.run(("FileAccess", "close"), heard, &[])?;
    author.says("DONE")
}

#[test]
fn an_answer_that_asks_two_things_is_offered_only_when_both_hold() -> Outcome {
    let library = project::sample()?;
    let ours = [String::from("Driver")];
    let catalog = project::catalog(&library, NAME, &ours)?;
    let folder = project::repository().join("target/dialogue-conditions-files");
    launch::clear(&folder)?;
    fs::create_dir_all(&folder)?;
    let folder = folder.canonicalize()?;
    for (file, numbers) in [
        ("first_short", [4_u8, 2]),
        ("second_short", [5, 1]),
        ("both", [5, 2]),
    ] {
        fs::write(folder.join(file), numbers)?;
    }

    let fixture = Fixture::new(0x2C0D)?;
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
    let settings = "config_version=5\n\n[application]\nconfig/name=\"dialogue_conditions\"\nrun/main_scene=\"res://main.tscn\"\n";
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
        "one hidden",
        "first short",
        "one hidden",
        "second short",
        "all offered",
        "DONE",
    ];
    assert_eq!(graph, steps, "{said}");
    let heard = fs::read_to_string(folder.join("heard"))?;
    assert_eq!(heard.lines().collect::<Vec<_>>(), ["Paid."], "{said}");
    assert!(
        !said.lines().any(|line| line.starts_with("ERROR:")),
        "{said}"
    );
    Ok(())
}
