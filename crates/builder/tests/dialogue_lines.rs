//! In the engine: one dialogue in two languages from the table a build writes, random ways
//! that repeat with their seed and saved memory, and a branch on a quest that is ready; and the
//! words of the quests in that table.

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
use builder::{DIALOGUE_LINES, Profile, Store, install, write_dialogue_lines};
use compiler::{Input, compile};
use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use support::{Fixture, Made, Outcome};
use visual::authoring::Authoring;
use visual::graph::{Pin, SymbolId};
use visual::semantic::{Beat, Check, Content, Dialogue, Held, Symbols, Then};

const NAME: &str = "dialogue-lines";
const SCENE: &str = "[gd_scene format=3]\n\n\
[node name=\"Driver\" type=\"Driver\"]\n\n\
[node name=\"Hero\" type=\"Node\" parent=\".\"]\n\n\
[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Hero\"]\n\n\
[node name=\"Journal\" type=\"QuestJournal\" parent=\"Hero\"]\n\n\
[node name=\"Talk\" type=\"DialogueRunner\" parent=\"Hero\"]\n\
journal = NodePath(\"../Journal\")\n";
/// The table a translator hands back: the source column kept, a language added. One Spanish
/// cell is left empty.
const TRANSLATED: &str = "keys,en,es\n\
npc.day,\"Good day, {#0}.\",\"Buenos días, {#0}.\"\n\
\"Hail, friend \\ traveller.\",\"Hail, friend \\\\ traveller.\",\"Salud, amigo \\\\ viajero.\"\n\
\"Well met, {#0}.\",\"Well met, {#0}.\",\n\
Well done.,Well done.,Bien hecho.\n\
Not yet.,Not yet.,Todavía no.\n\
Old line.,Old line.,Frase antigua.\n";
/// Each way of the greeting, in English and in Spanish.
const WAYS: [(&str, &str); 3] = [
    ("Good day, 4.", "Buenos días, 4."),
    ("Hail, friend \\ traveller.", "Salud, amigo \\ viajero."),
    ("Well met, 4.", "Well met, 4."),
];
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
            check: ready,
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
    Ok(Authoring::restore(&data).map_err(|error| error.message())?)
}

struct Driver {
    talk: Value,
    journal: Value,
    heard: Value,
}

impl Driver {
    /// Start `name`, write its line down and end the conversation.
    fn hear(&self, author: &mut Author<'_>, name: &'static str) -> Outcome {
        author.run(
            ("DialogueRunner", "start_dialogue"),
            self.talk,
            &[Arg::Name(name)],
        )?;
        let line = author.ask(("DialogueRunner", "current_line"), self.talk, &[])?;
        author.run(("FileAccess", "store_line"), self.heard, &[Arg::Wire(line)])?;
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

    // The build writes the keys and source words, and lists the one language there is.
    let table = project.join(DIALOGUE_LINES);
    write_dialogue_lines(&project, [authoring.symbols()])?;
    let written = fs::read_to_string(&table)?;
    assert!(written.starts_with("keys,en\n"), "{written}");
    for row in [
        "npc.day,\"Good day, {#0}.\"\n",
        "\"Hail, friend \\ traveller.\",\"Hail, friend \\\\ traveller.\"\n",
        "Well done.,Well done.\n",
    ] {
        assert!(written.contains(row), "{row}\n{written}");
    }
    let listed = fs::read_to_string(project.join("project.godot"))?;
    assert!(
        listed.contains("PackedStringArray(\"res://dialogue_lines.en.translation\")"),
        "{listed}"
    );

    // A translator adds a language; the next build keeps every word of it.
    fs::write(&table, TRANSLATED)?;
    write_dialogue_lines(&project, [authoring.symbols()])?;
    // What the other dialogues say is added after the rows that were there.
    let kept = fs::read_to_string(&table)?;
    assert!(kept.starts_with(TRANSLATED), "{kept}");
    write_dialogue_lines(&project, [authoring.symbols()])?;
    assert_eq!(fs::read_to_string(&table)?, kept);
    let listed = fs::read_to_string(project.join("project.godot"))?;
    assert!(
        listed.contains("\"res://dialogue_lines.es.translation\""),
        "{listed}"
    );
    builder::import(&launch::godot()?, &project, &cancel)?;

    let english = played(&project, &folder, "en")?;
    let spanish = played(&project, &folder, "es")?;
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
fn the_table_holds_each_word_of_the_quests_once_by_the_string_itself() -> Outcome {
    let mut symbols = Symbols::default();
    let columns = [
        ("Title", tables::text("")),
        ("Description", tables::text("")),
    ];
    let hunt = vec![
        ("Title", tables::text("The hunt")),
        (
            "Description",
            tables::text("Find the wolves, then \"come back\"."),
        ),
    ];
    let again = vec![("Title", tables::text("The hunt"))];
    tables::add(
        &mut symbols,
        1_000,
        "Quest",
        &columns,
        &[("hunt", hunt), ("again", again)],
    );
    let goal = vec![("Text", tables::text("Wolves slain"))];
    let goals = [("wolves", goal), ("silent", Vec::new())];
    tables::add(
        &mut symbols,
        2_000,
        "Objective",
        &[("Text", tables::text(""))],
        &goals,
    );

    let project = project::repository().join("target/dialogue-lines-quests");
    launch::clear(&project)?;
    fs::create_dir_all(&project)?;
    fs::write(project.join("project.godot"), "config_version=5\n")?;
    write_dialogue_lines(&project, [&symbols])?;
    let table = fs::read_to_string(project.join(DIALOGUE_LINES))?;
    let rows = "keys,en\n\
The hunt,The hunt\n\
\"Find the wolves, then \"\"come back\"\".\",\"Find the wolves, then \"\"come back\"\".\"\n\
Wolves slain,Wolves slain\n";
    assert_eq!(table, rows);
    Ok(())
}

#[test]
fn a_quest_that_writes_no_title_says_the_one_of_its_structure() -> Outcome {
    let mut symbols = Symbols::default();
    let columns = [("Title", tables::text("An errand"))];
    let own = vec![("Title", tables::text("The hunt"))];
    let rows = [("errand", Vec::new()), ("hunt", own)];
    tables::add(&mut symbols, 1_000, "Quest", &columns, &rows);

    let project = project::repository().join("target/dialogue-lines-defaults");
    launch::clear(&project)?;
    fs::create_dir_all(&project)?;
    fs::write(project.join("project.godot"), "config_version=5\n")?;
    write_dialogue_lines(&project, [&symbols])?;
    let table = fs::read_to_string(project.join(DIALOGUE_LINES))?;
    assert_eq!(table, "keys,en\nAn errand,An errand\nThe hunt,The hunt\n");
    Ok(())
}
