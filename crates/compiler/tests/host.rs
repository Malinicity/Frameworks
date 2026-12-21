//! The rules a game decides for the cores are rows of tables, written with
//! the items and quests as the one content the game installs.

mod tables;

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
fn a_kit_that_names_no_item_is_refused() {
    let mut bad = sample();
    for held in &mut bad.contents {
        if let visual::semantic::Held::Table(table) = &mut held.what
            && let Some(row) = table.rows.first_mut()
            && let Literal::Record { fields, .. } = &mut row.value
            && fields.iter().any(|(id, _)| id.number() == 601)
        {
            *fields = vec![(visual::graph::SymbolId::new(601), text("shield"))].into();
        }
    }
    assert!(matches!(compiler::content(&bad), Err(why) if why.contains("item")));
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

/// Changes the first action of the first dialogue that has one.
fn with_act(symbols: &mut Symbols, act: visual::semantic::Act) {
    for held in &mut symbols.contents {
        if let visual::semantic::Held::Dialogue(dialogue) = &mut held.what {
            for beat in &mut dialogue.beats {
                if let visual::semantic::Beat::Do { act: held, .. } = beat {
                    *held = act;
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
        (Act::AddTag(999), "tag"),
        (Act::ActivateAbility(999), "ability"),
        (Act::GiveItem { key: 999, count: 1 }, "item"),
        (Act::StartQuest(999), "quest"),
    ];
    for (act, word) in wrong {
        let mut bad = smith_sample();
        with_act(&mut bad, act);
        assert!(
            matches!(compiler::content(&bad), Err(why) if why.contains(word)),
            "{act:?}"
        );
    }
    // The rows that do exist are admitted.
    let mut good = smith_sample();
    with_act(&mut good, Act::ActivateAbility(1));
    assert!(compiler::content(&good).is_ok());
}
