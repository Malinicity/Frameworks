//! The rules a game decides for the cores are rows of tables, written with
//! the items and quests as the one content the game installs.

#[path = "host/bags.rs"]
mod bags;
#[path = "host/kits.rs"]
mod kits;
#[path = "host/partial.rs"]
mod partial;
#[path = "host/rewards.rs"]
mod rewards;
#[path = "host/saves.rs"]
mod saves;
mod tables;
#[path = "host/texts.rs"]
mod texts;

use tables::{Said, add, seconds, text};
use visual::graph::Literal;
use visual::semantic::Symbols;

fn whole(value: i64) -> Literal {
    Literal::Integer(value)
}

fn sample() -> Symbols {
    let mut symbols = Symbols::default();
    let item: Said = vec![("MaxStack", whole(5))];
    add(
        &mut symbols,
        1,
        "Item",
        &[
            ("Width", whole(1)),
            ("Height", whole(1)),
            ("Mass", whole(100)),
            ("MaxStack", whole(1)),
            ("Slots", whole(0)),
            ("Fills", whole(0)),
            (
                "State",
                Literal::List {
                    of: visual::graph::Element::Integer,
                    items: Box::new([]),
                },
            ),
        ],
        &[("herb", item), ("potion", vec![]), ("sword", vec![])],
    );
    add(
        &mut symbols,
        2,
        "Quest",
        &[
            ("Mode", whole(0)),
            ("Abandon", whole(1)),
            ("TimeLimit", seconds(0.0)),
            ("RepeatAfter", seconds(0.0)),
            ("Reward", text("")),
        ],
        &[("gather", vec![("Reward", text("paid"))])],
    );
    add(
        &mut symbols,
        3,
        "Objective",
        &[
            ("Quest", text("")),
            ("Goal", whole(0)),
            ("Name", text("")),
            ("Target", whole(1)),
            ("Optional", Literal::Boolean(false)),
            ("Hidden", Literal::Boolean(false)),
        ],
        &[(
            "a",
            vec![("Quest", text("gather")), ("Name", text("scout"))],
        )],
    );
    add(
        &mut symbols,
        4,
        "Bag",
        &[
            ("Width", whole(8)),
            ("Height", whole(6)),
            ("MayTurn", Literal::Boolean(true)),
            ("Capacity", whole(0)),
            ("MaxItems", whole(32)),
        ],
        &[("bag", vec![("Capacity", whole(6000))])],
    );
    add(
        &mut symbols,
        5,
        "Slot",
        &[("Note", text(""))],
        &[("hand", vec![])],
    );
    add(
        &mut symbols,
        6,
        "Kit",
        &[
            ("Item", text("")),
            ("Source", text("")),
            ("Requires", text("")),
            ("Tag", text("")),
            ("Ability", text("")),
            ("Effect", text("")),
            ("Consume", text("")),
        ],
        &[
            (
                "a",
                vec![("Item", text("sword")), ("Tag", text("Gear.Shiny"))],
            ),
            (
                "b",
                vec![("Item", text("potion")), ("Consume", text("Heal"))],
            ),
        ],
    );
    add(
        &mut symbols,
        7,
        "Reward",
        &[
            ("Take", text("")),
            ("TakeCount", whole(1)),
            ("Give", text("")),
            ("GiveCount", whole(1)),
            ("Effect", text("")),
            ("Ability", text("")),
            ("Event", text("")),
            ("Source", text("")),
        ],
        &[(
            "paid",
            vec![
                ("Take", text("herb")),
                ("TakeCount", whole(3)),
                ("Give", text("potion")),
                ("GiveCount", whole(2)),
            ],
        )],
    );
    add(
        &mut symbols,
        8,
        "Event",
        &[("Tag", text(""))],
        &[
            ("scout", vec![]),
            ("kill", vec![("Tag", text("Event.Kill"))]),
        ],
    );
    add(
        &mut symbols,
        9,
        "Level",
        &[("Source", whole(0)), ("Name", text(""))],
        &[
            ("herbs", vec![("Source", whole(1)), ("Name", text("herb"))]),
            ("fame", vec![]),
        ],
    );
    symbols
}

fn written(symbols: &Symbols) -> Result<String, Box<dyn std::error::Error>> {
    match compiler::content(symbols) {
        Ok(Some(source)) => Ok(source),
        Ok(None) => Err("nothing was written".into()),
        Err(why) => Err(why.into()),
    }
}

#[test]
fn the_rows_become_the_content_the_game_installs() -> Result<(), Box<dyn std::error::Error>> {
    let source = written(&sample())?;
    for line in [
        "pub fn content(",
        "grid: Some(inventory_core::Grid { width: 8, height: 6, may_turn: true }),",
        "capacity: Some(inventory_core::Mass(6000)),",
        "max_items: 32,",
        "kits.set(\n        SWORD,",
        "tags: vec![table.find(\"Gear.Shiny\")?],",
        "Some(inventory_core::equipment::Consume::Effect(std::rc::Rc::clone(library.find_effect(\"Heal\")?)))",
        "take: vec![inventory_core::Need { proto: HERB, count: 3 }],",
        "give: vec![stock.offer(POTION, 2)?],",
        "source: std::rc::Rc::from(\"paid\"),",
        "(\"scout\", LOCAL_EVENT_0?)",
        "const LOCAL_EVENT_0: Option<quest_core::EventKey> = quest_core::gas::Bridge::local_event(0);",
        "keys = dialogue_core::bridge::Keys {",
        "(\"kill\", quest_core::gas::Bridge::event_key(table.find(\"Event.Kill\")?))",
        "(HERB, quest_core::LevelKey(0))",
        "rewards: &[(\"paid\", paid)],",
        "slots: vec![(\"hand\", inventory_core::SlotId::new(0)?)],",
        "scripts: Box::new(NoDialogues),",
    ] {
        assert!(source.contains(line), "{line}\n{source}");
    }
    Ok(())
}

#[test]
fn without_a_bag_there_is_no_content_to_install() -> Result<(), Box<dyn std::error::Error>> {
    let mut symbols = sample();
    symbols
        .contents
        .retain(|held| !matches!(&*held.name, "Bag") && held.name.as_ref() != "bag");
    symbols.structures.retain(|held| &*held.name != "Bag");
    assert!(!written(&symbols)?.contains("pub fn content("));
    Ok(())
}

/// The rows named as the editor names them, by the tables of the document.
fn named(mut symbols: Symbols) -> Symbols {
    let rows = visual::semantic::RowIndex::of([&symbols]);
    for content in &mut symbols.contents {
        content.what.name_rows(&rows, None);
    }
    symbols
}

/// The keys a dialogue acts with are written from the tables, with no code of the game's own.
#[test]
fn the_keys_of_tags_and_abilities_come_from_their_tables() -> Result<(), Box<dyn std::error::Error>>
{
    let source = written(&smith_sample())?;
    for line in [
        "tags: vec![table.find(\"Cooldown.Strike\")?, table.find(\"Event.Strike\")?",
        "abilities: vec![std::rc::Rc::clone(library.find_ability(\"Mend\")?), std::rc::Rc::clone(library.find_ability(\"Strike\")?)],",
    ] {
        assert!(source.contains(line), "{line}\n{source}");
    }
    Ok(())
}

/// The game with one dialogue that makes event `number` happen.
fn happening(number: u32) -> Symbols {
    use visual::semantic::{Act, Beat, Content, Dialogue, Held, Then};
    let mut symbols = sample();
    symbols.contents.push(Content {
        id: visual::graph::SymbolId::new(900),
        name: "Scout".into(),
        what: Held::Dialogue(Dialogue {
            beats: vec![Beat::Do {
                act: Act::QuestEvent(number.into()),
                then: Then::End,
            }],
        }),
    });
    named(symbols)
}

/// `do happen` names an event without a tag by 100 and its row, and is heard under the key of
/// that row. Any other number names no event of the game.
#[test]
fn a_dialogue_happens_the_local_event_of_its_row() -> Result<(), Box<dyn std::error::Error>> {
    let source = written(&happening(100))?;
    for line in [
        "Action::QuestEvent(match LOCAL_EVENT_0 {",
        "None => return Step::Failed(DialogueError::UnmappedEvent),",
    ] {
        assert!(source.contains(line), "{line}\n{source}");
    }
    // Row 1 has a tag, row 2 is not there, and a number under 100 is no row.
    for number in [101, 102, 1] {
        assert!(
            matches!(compiler::content(&happening(number)), Err(why) if why.contains("event")),
            "{number}"
        );
    }
    Ok(())
}

/// Changes the first action of the first dialogue that has one.
fn with_act(symbols: &mut Symbols, act: visual::semantic::Act) {
    let rows = visual::semantic::RowIndex::of([&*symbols]);
    for content in &mut symbols.contents {
        if let visual::semantic::Held::Dialogue(dialogue) = &mut content.what {
            for beat in &mut dialogue.beats {
                if let visual::semantic::Beat::Do { act: held, .. } = beat {
                    *held = act;
                    content.what.name_rows(&rows, None);
                    return;
                }
            }
        }
    }
}

fn smith_sample() -> Symbols {
    let text = include_str!("../../../examples/action_sample/smith.fwdoc");
    visual::document::decode(text).map_or_else(|_| Symbols::default(), |data| data.symbols)
}

/// A number in a dialogue stands for a row of a table of the game: one that does not is refused.
#[test]
fn a_dialogue_that_names_what_the_game_lacks_is_refused() {
    use visual::semantic::Act;
    let wrong = [
        (Act::AddTag(999.into()), "tag"),
        (Act::ActivateAbility(999.into()), "ability"),
        (
            Act::GiveItem {
                key: 999.into(),
                count: 1,
            },
            "item",
        ),
        (Act::StartQuest(999.into()), "quest"),
        (
            Act::Trade {
                key: 999.into(),
                count: 1,
                give: 0.into(),
                units: 1,
            },
            "item",
        ),
        (
            Act::Trade {
                key: 0.into(),
                count: 1,
                give: 999.into(),
                units: 1,
            },
            "item",
        ),
    ];
    for (act, word) in wrong {
        let mut bad = smith_sample();
        with_act(&mut bad, act.clone());
        assert!(
            matches!(compiler::content(&bad), Err(why) if why.contains(word)),
            "{act:?}"
        );
    }
    // The rows that do exist are admitted.
    let mut good = smith_sample();
    with_act(&mut good, Act::ActivateAbility(1.into()));
    assert!(compiler::content(&good).is_ok());
}

/// Where a node sits means nothing to a save: the content and its signatures stay as they were.
#[test]
fn moving_a_node_keeps_the_signatures() -> Result<(), Box<dyn std::error::Error>> {
    let text = include_str!("../../../examples/action_sample/smith.fwdoc");
    let moved = text.replace("place 0 34 115", "place 0 340 511");
    assert_ne!(text, moved);
    let decoded = |text: &str| {
        visual::document::decode(text).map_err(|_| "the sample document does not decode")
    };
    assert_eq!(
        written(&decoded(text)?.symbols)?,
        written(&decoded(&moved)?.symbols)?
    );
    Ok(())
}

/// The signatures a save of the bag and of the quest log are checked against.
fn signatures(symbols: &Symbols) -> Result<[String; 2], Box<dyn std::error::Error>> {
    let source = written(symbols)?;
    let after = |marker: &str| -> Option<String> {
        let (_, rest) = source.split_once(marker)?;
        rest.get(..18).map(str::to_owned)
    };
    let items = after("catalog()?.with_schema(").ok_or("the items are not signed")?;
    let quests = after("})?\n    .with_schema(").ok_or("the quests are not signed")?;
    Ok([items, quests])
}

/// Runs `change` on the rows of the table called `name`.
fn rows_of(
    symbols: &mut Symbols,
    name: &str,
    change: impl FnOnce(&mut Vec<visual::semantic::Row>),
) {
    let held = symbols.contents.iter_mut().find(|held| &*held.name == name);
    if let Some(visual::semantic::Held::Table(table)) = held.map(|held| &mut held.what) {
        change(&mut table.rows);
    }
}

/// The sample with a second quest of one objective, like the first.
fn two_quests() -> Symbols {
    let mut symbols = sample();
    rows_of(&mut symbols, "Quest", |rows| {
        if let Some(mut second) = rows.first().cloned() {
            second.name = "hunt".into();
            rows.push(second);
        }
    });
    rows_of(&mut symbols, "Objective", |rows| {
        let Some(mut second) = rows.first().cloned() else {
            return;
        };
        second.name = "b".into();
        if let Literal::Record { fields, .. } = &mut second.value {
            let mut held = fields.to_vec();
            for (id, value) in &mut held {
                if id.number() == 301 {
                    *value = text("hunt");
                }
            }
            *fields = held.into();
        }
        rows.push(second);
    });
    symbols
}

/// A save of one build is refused by another whose numbers mean something else: rows of the same
/// shape that changed places are another content.
#[test]
fn rows_that_change_places_change_the_signature() -> Result<(), Box<dyn std::error::Error>> {
    let symbols = two_quests();
    let [items, quests] = signatures(&symbols)?;
    assert_eq!(signatures(&symbols)?, [items.clone(), quests.clone()]);

    let mut swapped = two_quests();
    rows_of(&mut swapped, "Item", |rows| rows.swap(1, 2));
    let [moved, _] = signatures(&swapped)?;
    assert_ne!(moved, items);

    let mut swapped = two_quests();
    rows_of(&mut swapped, "Quest", |rows| rows.swap(0, 1));
    let [same, moved] = signatures(&swapped)?;
    assert_ne!(moved, quests);
    // What the bag holds did not change, so its saves still load.
    assert_eq!(same, items);
    Ok(())
}
