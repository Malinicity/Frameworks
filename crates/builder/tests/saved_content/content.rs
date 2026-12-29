//! The tables and the dialogue of the game in its three versions.

use super::support::Made;
use super::tables::{Said, add, seconds, text};
use visual::authoring::Authoring;
use visual::graph::{Element, Literal, SymbolId};
use visual::semantic::{Beat, Content, Dialogue, Held, Symbols, Then};

/// The game as first released, with rows added before every saved one, and then with rows
/// that were saved gone.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Version {
    First,
    Grown,
    Shrunk,
}

impl Version {
    pub fn name(self) -> &'static str {
        match self {
            Self::First => "first",
            Self::Grown => "grown",
            Self::Shrunk => "shrunk",
        }
    }
}

fn whole(value: i64) -> Literal {
    Literal::Integer(value)
}

fn items(symbols: &mut Symbols, version: Version) {
    let state = Literal::List {
        of: Element::Integer,
        items: Box::new([]),
    };
    let grown = version != Version::First;
    let potion = if grown { "tonic" } else { "potion" };
    let stacked: Said = vec![("MaxStack", whole(5))];
    // A new slot stands before the hand, so the sword names another bit.
    let sword = vec![
        ("Slots", whole(if grown { 2 } else { 1 })),
        ("Fills", whole(1)),
    ];
    let mut rows: Vec<(&str, Said)> = Vec::new();
    if grown {
        rows.push(("gem", vec![]));
    }
    if version != Version::Shrunk {
        rows.push(("herb", stacked.clone()));
    }
    rows.push(("sword", sword));
    rows.push((potion, stacked));
    add(
        symbols,
        90_000,
        "Item",
        &[
            ("Width", whole(1)),
            ("Height", whole(1)),
            ("Mass", whole(1)),
            ("MaxStack", whole(1)),
            ("Slots", whole(0)),
            ("Fills", whole(0)),
            ("State", state),
        ],
        &rows,
    );
    add(
        symbols,
        90_100,
        "Bag",
        &[
            ("Width", whole(8)),
            ("Height", whole(2)),
            ("MayTurn", Literal::Boolean(false)),
            ("Capacity", whole(0)),
            ("MaxItems", whole(8)),
        ],
        &[("bag", vec![])],
    );
    let mut slots: Vec<(&str, Said)> = vec![("hand", vec![])];
    if grown {
        slots.insert(0, ("head", vec![]));
    }
    add(symbols, 90_200, "Slot", &[("Note", text(""))], &slots);
}

fn quests(symbols: &mut Symbols, version: Version) {
    let grown = version != Version::First;
    let mut quests: Vec<(&str, Said)> = vec![("hunt", vec![])];
    let asked = |quest, target| {
        vec![
            ("Quest", text(quest)),
            ("Name", text("go")),
            ("Target", whole(target)),
        ]
    };
    let mut objectives: Vec<(&str, Said)> = Vec::new();
    if grown {
        quests.insert(0, ("intro", vec![]));
        objectives.push(("meet", asked("intro", 1)));
        objectives.push(("howl", asked("hunt", 3)));
    }
    if version != Version::Shrunk {
        objectives.push(("wolves", asked("hunt", 2)));
    }
    add(
        symbols,
        90_300,
        "Quest",
        &[
            ("Mode", whole(1)),
            ("Abandon", whole(1)),
            ("TimeLimit", seconds(0.0)),
            ("RepeatAfter", seconds(0.0)),
            ("Reward", text("")),
        ],
        &quests,
    );
    add(
        symbols,
        90_400,
        "Objective",
        &[
            ("Quest", text("")),
            ("Goal", whole(0)),
            ("Name", text("")),
            ("Target", whole(1)),
            ("Optional", Literal::Boolean(false)),
            ("Hidden", Literal::Boolean(false)),
        ],
        &objectives,
    );
    let mut events: Vec<(&str, Said)> = vec![("go", vec![])];
    let mut levels: Vec<(&str, Said)> = vec![("fame", vec![])];
    if grown {
        events.insert(0, ("call", vec![]));
        levels.insert(0, ("renown", vec![]));
    }
    add(symbols, 90_500, "Event", &[("Tag", text(""))], &events);
    add(
        symbols,
        90_600,
        "Level",
        &[("Source", whole(0)), ("Name", text(""))],
        &levels,
    );
    // The hunt asks for fame, so the journal keeps that level.
    let famed = vec![
        ("Quest", text("hunt")),
        ("Kind", whole(1)),
        ("Name", text("fame")),
    ];
    add(
        symbols,
        90_660,
        "Requirement",
        &[
            ("Quest", text("")),
            ("Kind", whole(0)),
            ("Name", text("")),
            ("AtLeast", whole(1)),
        ],
        &[("famed", famed)],
    );
}

fn smith(version: Version) -> Vec<Beat> {
    let lines: &[&str] = match version {
        Version::First => &["Welcome.", "Take this."],
        Version::Grown => &["Psst.", "Welcome.", "Take this."],
        Version::Shrunk => &["Psst.", "Welcome."],
    };
    let last = lines.len().saturating_sub(1);
    (0_u32..)
        .zip(lines)
        .enumerate()
        .map(|(at, (beat, line))| Beat::Say {
            speaker: 1,
            text: (*line).into(),
            then: if at == last {
                Then::End
            } else {
                Then::Beat(beat + 1)
            },
        })
        .collect()
}

/// The content of one version beside what the graphs of the document declare.
pub fn declare(authoring: &Authoring, version: Version) -> Made<Authoring> {
    let mut data = authoring.snapshot().map_err(|error| error.message())?;
    let symbols = &mut data.symbols;
    items(symbols, version);
    quests(symbols, version);
    if version != Version::First {
        let renamed = vec![
            ("Class", text("Item")),
            ("Old", text("potion")),
            ("New", text("tonic")),
        ];
        add(
            symbols,
            90_700,
            "Moved",
            &[("Class", text("")), ("Old", text("")), ("New", text(""))],
            &[("potion", renamed)],
        );
    }
    // A document names each thing once, and `add` names a table as its structure.
    for held in &mut symbols.contents {
        if held.id.number() >= 90_000 {
            held.name = [&*held.name, "Rows"].concat().into();
        }
    }
    symbols.contents.push(Content {
        id: SymbolId::new(95_000),
        name: "smith".into(),
        what: Held::Dialogue(Dialogue {
            beats: smith(version),
        }),
    });
    data.next_symbol = 10_000_000;
    Ok(Authoring::restore(&data).map_err(|error| error.message())?)
}
