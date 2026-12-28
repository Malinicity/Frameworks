//! What a quest screen reads from the journal, in the engine: the quests in a
//! state and their words, translated where the game has a translation.

#[path = "journal_game/author.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod author;
#[path = "journal_game/game.rs"]
mod game;
#[path = "engine/launch.rs"]
mod launch;
#[path = "graph_members/project.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod project;
#[path = "../../compiler/tests/tables/mod.rs"]
mod rows;
#[path = "../../compiler/tests/cases/support.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod support;
#[path = "journal_game/tables.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod tables;

use author::{Arg, Author};
use game::Game;
use rows::{add, text};
use support::Outcome;
use tables::whole;
use visual::graph::{Element, Literal};
use visual::semantic::Symbols;

const NODES: &str = "[node name=\"Journal\" type=\"QuestJournal\" parent=\"Hero\"]\n";
const SETTINGS: &str = "\n[internationalization]\n\
locale/translations=PackedStringArray(\"res://es.po\")\nlocale/test=\"es\"\n";
/// The description has no entry, so it is shown as written.
const SPANISH: &str = "msgid \"\"\nmsgstr \"\"\n\
\"Language: es\\n\"\n\"Content-Type: text/plain; charset=UTF-8\\n\"\n\n\
msgid \"The Hunt\"\nmsgstr \"La caza\"\n\n\
msgid \"Find the tracks\"\nmsgstr \"Encuentra las huellas\"\n";
const SAID: &[&str] = &[
    "START",
    "both offered",
    "one active",
    "one offered",
    "title translated",
    "description as written",
    "no title",
    "two objectives",
    "objective translated",
    "objective without words",
    "three wolves",
    "no such objective",
    "DONE",
];

/// `hunt` has its words; `rest` says nothing.
fn declare(symbols: &mut Symbols) {
    tables::items(symbols);
    let mut quest = tables::quest_columns();
    quest.extend([("Title", text("")), ("Description", text(""))]);
    let written = vec![
        ("Title", text("The Hunt")),
        ("Description", text("Wolves at the gate.")),
    ];
    add(
        symbols,
        90_200,
        "Quest",
        &quest,
        &[("hunt", written), ("rest", vec![])],
    );
    let mut objective = tables::objective_columns();
    objective.push(("Text", text("")));
    let asked = |quest, target, words| {
        vec![
            ("Quest", text(quest)),
            ("Name", text("go")),
            ("Target", whole(target)),
            ("Text", text(words)),
        ]
    };
    add(
        symbols,
        90_300,
        "Objective",
        &objective,
        &[
            ("tracks", asked("hunt", 1, "Find the tracks")),
            ("wolves", asked("hunt", 3, "")),
            ("sleep", asked("rest", 1, "")),
        ],
    );
    add(
        symbols,
        90_400,
        "Event",
        &[("Tag", text(""))],
        &[("go", vec![])],
    );
}

fn names(of: &[&str]) -> Literal {
    Literal::List {
        of: Element::Text,
        items: of.iter().map(|name| text(name)).collect(),
    }
}

fn body(author: &mut Author<'_>) -> Outcome {
    author.says("START")?;
    let journal = author.find("QuestJournal", "Hero/Journal")?;
    let class = "QuestJournal";
    let available = [Arg::Count(1)];
    let held = author.ask((class, "quest_names"), journal, &available)?;
    author.is(held, names(&["hunt", "rest"]), "both offered")?;
    let hunt = [Arg::Name("hunt")];
    author.run((class, "accept_quest"), journal, &hunt)?;
    let held = author.ask((class, "quest_names"), journal, &[Arg::Count(2)])?;
    author.is(held, names(&["hunt"]), "one active")?;
    let held = author.ask((class, "quest_names"), journal, &available)?;
    author.is(held, names(&["rest"]), "one offered")?;
    let title = author.ask((class, "quest_title"), journal, &hunt)?;
    author.is(title, text("La caza"), "title translated")?;
    let description = author.ask((class, "quest_description"), journal, &hunt)?;
    let written = text("Wolves at the gate.");
    author.is(description, written, "description as written")?;
    let title = author.ask((class, "quest_title"), journal, &[Arg::Name("rest")])?;
    author.is(title, text(""), "no title")?;
    let count = author.ask((class, "objective_count"), journal, &hunt)?;
    author.is(count, whole(2), "two objectives")?;
    for (at, words, said) in [
        (0, "Encuentra las huellas", "objective translated"),
        (1, "", "objective without words"),
    ] {
        let args = [Arg::Name("hunt"), Arg::Count(at)];
        let found = author.ask((class, "objective_text"), journal, &args)?;
        author.is(found, text(words), said)?;
    }
    for (at, target, said) in [(1, 3, "three wolves"), (2, 0, "no such objective")] {
        let args = [Arg::Name("hunt"), Arg::Count(at)];
        let found = author.ask((class, "objective_target"), journal, &args)?;
        author.is(found, whole(target), said)?;
    }
    author.says("DONE")
}

#[test]
fn a_quest_screen_lists_quests_and_reads_their_translated_words() -> Outcome {
    let game = Game {
        name: "journal-texts",
        nodes: NODES,
        settings: SETTINGS,
        files: &[("es.po", SPANISH)],
    };
    game::says(&game, declare, body, SAID)
}
