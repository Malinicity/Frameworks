//! In the engine: one dialogue in two languages from the `Translation` table of its document,
//! `tr()` with the words of the game, random ways that repeat with their seed and saved memory,
//! and a branch on a quest that is ready. No table is written into the project.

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
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod tables;

use author::{Arg, Author, Value};
use builder::{DIALOGUE_LINES, Profile, Store, install, retire_dialogue_lines};
use compiler::{Input, compile};
use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use support::{Fixture, Made, Outcome};
use visual::authoring::Authoring;
use visual::graph::{Pin, SymbolId};
use visual::semantic::{Beat, Check, Content, Dialogue, Held, Then};

const NAME: &str = "dialogue-lines";
const SCENE: &str = "[gd_scene format=3]\n\n\
[node name=\"Driver\" type=\"Driver\"]\n\n\
[node name=\"Hero\" type=\"Node\" parent=\".\"]\n\n\
[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Hero\"]\n\n\
[node name=\"Journal\" type=\"QuestJournal\" parent=\"Hero\"]\n\n\
[node name=\"Talk\" type=\"DialogueRunner\" parent=\"Hero\"]\n\
journal = NodePath(\"../Journal\")\n";
/// The rows of the table: what is asked, in English and in Spanish. An empty cell says nothing.
const ROWS: [(&str, &str, &str); 6] = [
    ("npc.day", "", "Buenos días, {#0}."),
    ("Hail, friend \\ traveller.", "", "Salud, amigo \\ viajero."),
    ("Well met, {#0}.", "", ""),
    ("Well done.", "", "Bien hecho."),
    ("Not yet.", "", "Todavía no."),
    ("Play", "Play now", "Jugar"),
];
/// Each way of the greeting, in English and in Spanish.
const WAYS: [(&str, &str); 3] = [
    ("Good day, 4.", "Buenos días, 4."),
    ("Hail, friend \\ traveller.", "Salud, amigo \\ viajero."),
    ("Well met, 4.", "Well met, 4."),
];
/// What `tr()` is asked for by itself: the name of a line and a text of the game's own.
const ASKED: [&str; 2] = ["npc.day", "Play"];
const BEFORE: usize = 4;
const AFTER: usize = 8;

fn say(text: &str, then: Then) -> Beat {
    Beat::Say {
        speaker: 1,
        text: text.into(),
        then,
    }
}

fn dialogues(authoring: &Authoring) -> Made<Authoring> {
    let ways = (1..=3).map(|beat| (1, Then::Beat(beat))).collect();
    let greet = vec![
        Beat::Random { ways },
        say("Good day, {#0}.{key npc.day}", Then::End),
        say("Hail, friend \\ traveller.", Then::End),
        say("Well met, {#0}.", Then::End),
    ];
    let ready = Check::Quest {
        key: "hunt".into(),
        state: Check::READY,
    };
    let job = vec![
        Beat::Branch {
            checks: vec![ready],
            then: Then::Beat(1),
            otherwise: Then::Beat(2),
        },
        say("Well done.", Then::End),
        say("Not yet.", Then::End),
    ];
    let mut data = authoring.snapshot().map_err(|error| error.message())?;
    for (id, name, beats) in [(96_100, "greet", greet), (96_101, "job", job)] {
        data.symbols.contents.push(Content {
            id: SymbolId::new(id),
            name: name.into(),
            what: Held::Dialogue(Dialogue { beats }),
        });
    }
    let columns = ["Key", "en", "es"].map(|name| (name, tables::text("")));
    let names = ["day", "hail", "met", "done", "not_yet", "play"];
    let rows: Vec<(&str, tables::Said)> = names
        .into_iter()
        .zip(ROWS)
        .map(|(row, (key, en, es))| {
            let cells = [("Key", key), ("en", en), ("es", es)];
            let said = cells.into_iter().filter(|(_, words)| !words.is_empty());
            (
                row,
                said.map(|(at, words)| (at, tables::text(words))).collect(),
            )
        })
        .collect();
    tables::add(&mut data.symbols, 100_000, "Translation", &columns, &rows);
    // A document names each thing once, and a table is added under its structure's name.
    for held in &mut data.symbols.contents {
        if &*held.name == "Translation" {
            held.name = "Words".into();
        }
    }
    data.next_symbol = data.next_symbol.max(10_100_000);
    Ok(Authoring::restore(&data).map_err(|error| error.message())?)
}

struct Driver {
    talk: Value,
    journal: Value,
    heard: Value,
}

impl Driver {
    fn write(&self, author: &mut Author<'_>, words: Value) -> Outcome {
        author.run(
            ("FileAccess", "store_line"),
            self.heard,
            &[Arg::Wire(words)],
        )
    }

    /// Start `name`, write its line down and end the conversation.
    fn hear(&self, author: &mut Author<'_>, name: &'static str) -> Outcome {
        author.run(
            ("DialogueRunner", "start_dialogue"),
            self.talk,
            &[Arg::Name(name)],
        )?;
        let line = author.ask(("DialogueRunner", "current_line"), self.talk, &[])?;
        self.write(author, line)?;
        author.run(("DialogueRunner", "continue_dialogue"), self.talk, &[])
    }

    fn progress(&self, author: &mut Author<'_>) -> Outcome {
        let args = [Arg::Name("go"), Arg::Count(1)];
        author.run(("QuestJournal", "hear_event"), self.journal, &args)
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
        journal: author.find("QuestJournal", "Hero/Journal")?,
        heard: author.stat(("FileAccess", "open"), &to)?,
    };
    for asked in ASKED {
        let words = author.ask(("Object", "tr"), driver.talk, &[Arg::Name(asked)])?;
        driver.write(author, words)?;
    }
    let seed = [Arg::Count(7)];
    author.run(("DialogueRunner", "set_dialogue_seed"), driver.talk, &seed)?;
    let kept = [Arg::Count(0), Arg::Count(4)];
    author.run(("DialogueRunner", "set_saved_int"), driver.talk, &kept)?;

    driver.hear(author, "job")?;
    let fame = [Arg::Name("fame"), Arg::Count(5)];
    author.run(("QuestJournal", "set_level"), driver.journal, &fame)?;
    let hunt = [Arg::Name("hunt")];
    author.run(("QuestJournal", "accept_quest"), driver.journal, &hunt)?;
    driver.progress(author)?;
    driver.hear(author, "job")?;
    driver.progress(author)?;
    driver.hear(author, "job")?;

    for _ in 0..BEFORE {
        driver.hear(author, "greet")?;
    }
    let saved = author.ask(("DialogueRunner", "save_memory"), driver.talk, &[])?;
    for _ in 0..AFTER {
        driver.hear(author, "greet")?;
    }
    let args = [Arg::Wire(saved)];
    let loaded = author.ask(("DialogueRunner", "load_memory"), driver.talk, &args)?;
    author.only(loaded, Pin::True)?;
    for _ in 0..AFTER {
        driver.hear(author, "greet")?;
    }
    author.run(("FileAccess", "close"), driver.heard, &[])?;
    author.says("DONE")
}

/// The lines the game heard when it ran in `language`.
fn played(project: &Path, folder: &Path, language: &str) -> Made<Vec<String>> {
    let args = ["--language", language, "--quit-after", "10"];
    let run = project::Running::start(project, "engine.log", &args)?;
    let said = run.finished()?;
    assert!(said.lines().any(|line| line == "DONE"), "{said}");
    assert!(
        !said.lines().any(|line| line.starts_with("ERROR:")),
        "{said}"
    );
    let heard = fs::read_to_string(folder.join("heard"))?;
    Ok(heard.lines().map(str::to_owned).collect())
}

#[test]
fn a_dialogue_speaks_two_languages_and_repeats_its_random_ways() -> Outcome {
    let library = project::sample()?;
    let ours = [String::from("Driver")];
    let catalog = project::catalog(&library, NAME, &ours)?;
    let folder = project::repository().join("target/dialogue-lines-files");
    launch::clear(&folder)?;
    fs::create_dir_all(&folder)?;
    let folder = folder.canonicalize()?;

    let fixture = Fixture::new(0x11A7)?;
    let fixture = Author::driver(fixture, &catalog, |author| body(author, &folder))?;
    let authoring = content::declare(&fixture.authoring, content::Version::First)?;
    let authoring = dialogues(&authoring)?;
    let input = Input::capture(&authoring, |_| None)?.agreeing(&catalog, true)?;
    let generated = compile(&input)?;
    let repository = project::repository();
    let store = Store::open(&repository.join("target/game-store-debug"))?;
    let cancel = AtomicBool::new(false);
    let built = store.build(&generated, Profile::Debug, &cancel)?;
    let project = repository.join(["target/game-project-", NAME].concat());
    launch::clear(&project)?;
    install(&built.generation, &project)?;
    let settings = "config_version=5\n\n[application]\nconfig/name=\"dialogue_lines\"\nrun/main_scene=\"res://main.tscn\"\n";
    fs::write(project.join("project.godot"), settings)?;
    fs::write(project.join("main.tscn"), SCENE)?;
    builder::import(&launch::godot()?, &project, &cancel)?;
    assert!(!project.join(DIALOGUE_LINES).exists());

    let english = played(&project, &folder, "en")?;
    let spanish = played(&project, &folder, "es")?;
    // `tr()` answers the name of a line with its words, and a row says its own English.
    assert_eq!(english[..2], ["Good day, {#0}.", "Play now"]);
    assert_eq!(spanish[..2], ["Buenos días, {#0}.", "Jugar"]);
    let (english, spanish) = (&english[2..], &spanish[2..]);
    assert_eq!(english.len(), 3 + BEFORE + 2 * AFTER, "{english:?}");
    assert_eq!(english[..3], ["Not yet.", "Not yet.", "Well done."]);
    assert_eq!(spanish[..3], ["Todavía no.", "Todavía no.", "Bien hecho."]);
    // The same seed draws the same ways in either language.
    let drawn: Vec<usize> = english[3..]
        .iter()
        .filter_map(|line| WAYS.iter().position(|way| way.0 == line))
        .collect();
    let said: Vec<&str> = drawn.iter().map(|way| WAYS[*way].1).collect();
    assert_eq!(drawn.len(), BEFORE + 2 * AFTER, "{english:?}");
    assert_eq!(spanish[3..], said);
    // Loading the memory goes on with the ways it was saved before.
    assert_eq!(
        drawn[BEFORE..BEFORE + AFTER],
        drawn[BEFORE + AFTER..],
        "{english:?}"
    );
    let ways: std::collections::BTreeSet<usize> = drawn.into_iter().collect();
    assert_eq!(ways.len(), WAYS.len(), "every way is drawn: {english:?}");
    Ok(())
}

#[test]
fn a_build_takes_back_what_it_listed_for_the_table_and_keeps_the_table() -> Outcome {
    let project = project::repository().join("target/dialogue-lines-old");
    launch::clear(&project)?;
    fs::create_dir_all(&project)?;
    let settings = "config_version=5\n\n[internationalization]\n\nlocale/translations=PackedStringArray(\"res://mine.po\", \"res://dialogue_lines.en.translation\", \"res://dialogue_lines.es.translation\")\n";
    fs::write(project.join("project.godot"), settings)?;
    fs::write(project.join(DIALOGUE_LINES), "keys,en\na,b\n")?;

    assert!(retire_dialogue_lines(&project)?);
    let held = fs::read_to_string(project.join("project.godot"))?;
    assert!(
        held.contains("locale/translations=PackedStringArray(\"res://mine.po\")"),
        "{held}"
    );
    assert_eq!(
        fs::read_to_string(project.join(DIALOGUE_LINES))?,
        "keys,en\na,b\n"
    );
    // Without the table nothing is left to say, and the settings stay as they are.
    fs::remove_file(project.join(DIALOGUE_LINES))?;
    assert!(!retire_dialogue_lines(&project)?);
    assert_eq!(fs::read_to_string(project.join("project.godot"))?, held);
    Ok(())
}
