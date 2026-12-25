//! A kit the game could not put on an item is refused, not dropped in silence.

mod tables;

use tables::{Said, add, seconds, text};
use visual::graph::Literal;
use visual::semantic::Symbols;

fn whole(value: i64) -> Literal {
    Literal::Integer(value)
}

/// A game with one item to wear, one to drink and the kits given.
fn game(kits: &[(&str, Said)]) -> Symbols {
    let mut symbols = Symbols::default();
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
        &[("potion", vec![]), ("sword", vec![])],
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
        &[("gather", vec![])],
    );
    add(
        &mut symbols,
        3,
        "Objective",
        &[
            ("Quest", text("gather")),
            ("Goal", whole(0)),
            ("Name", text("scout")),
            ("Target", whole(1)),
            ("Optional", Literal::Boolean(false)),
            ("Hidden", Literal::Boolean(false)),
        ],
        &[("a", vec![])],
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
        &[("bag", vec![])],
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
        kits,
    );
    symbols
}

fn worn_and_drunk() -> Symbols {
    game(&[
        (
            "a",
            vec![("Item", text("sword")), ("Effect", text("Vigor"))],
        ),
        (
            "b",
            vec![("Item", text("potion")), ("Consume", text("Heal"))],
        ),
    ])
}

/// The table of effects: the worn `Vigor` as said, and `Heal`, which is drunk.
fn with_effects(mut symbols: Symbols, policy: i64, period: f64) -> Symbols {
    add(
        &mut symbols,
        10,
        "Effect",
        &[
            ("Policy", whole(0)),
            ("Duration", seconds(0.0)),
            ("Period", seconds(0.0)),
            ("Turns", whole(0)),
            ("Grants", text("")),
        ],
        &[
            (
                "Vigor",
                vec![
                    ("Policy", whole(policy)),
                    ("Duration", seconds(if policy == 1 { 3.0 } else { 0.0 })),
                    ("Period", seconds(period)),
                    ("Turns", whole(if policy == 3 { 2 } else { 0 })),
                ],
            ),
            ("Heal", vec![]),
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
fn a_worn_effect_that_does_not_last_until_removed_is_refused() {
    for (policy, period) in [(0, 0.0), (1, 0.0), (3, 0.0), (2, 1.0)] {
        let refused = compiler::content(&with_effects(worn_and_drunk(), policy, period));
        assert_eq!(
            refused,
            Err("A kit's effect is worn: it needs Policy 2 (infinite) and no Period."),
            "policy {policy}, period {period}"
        );
    }
}

#[test]
fn a_second_kit_of_one_item_is_refused() {
    let twice = game(&[
        (
            "a",
            vec![("Item", text("sword")), ("Tag", text("Gear.Shiny"))],
        ),
        (
            "b",
            vec![("Item", text("sword")), ("Tag", text("Gear.Dull"))],
        ),
    ]);
    assert_eq!(compiler::content(&twice), Err("An item has only one kit."));
}

/// What is declared by hand is only seen when the game builds its content, which then
/// fails. The check is no part of what a save is signed with.
#[test]
fn a_kit_of_effects_declared_by_hand_is_checked_as_the_content_is_built()
-> Result<(), Box<dyn std::error::Error>> {
    let by_hand = written(&worn_and_drunk())?;
    let in_table = written(&with_effects(worn_and_drunk(), 2, 0.0))?;
    let last_kit = by_hand.rfind("kits.set(").ok_or("no kit is set")?;
    let check = by_hand.find("kits.get(SWORD)?;").ok_or("no check")?;
    assert!(last_kit < check, "{by_hand}");
    // A drink is not worn, and a row of the table was checked as it was compiled.
    assert!(!by_hand.contains("kits.get(POTION)"), "{by_hand}");
    assert!(!in_table.contains("kits.get("), "{in_table}");
    let signed = |source: &str| {
        let (_, rest) = source.split_once("catalog()?.with_schema(")?;
        rest.get(..18).map(str::to_owned)
    };
    assert!(signed(&by_hand).is_some());
    assert_eq!(signed(&by_hand), signed(&in_table));
    Ok(())
}
