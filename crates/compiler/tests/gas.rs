//! The attributes, tags and effects of a game are rows of four tables, written
//! as what the game hands to the GAS library.

mod tables;

use tables::{Said, add, seconds, text};
use visual::graph::Literal;
use visual::semantic::{Held, Symbols};

fn sample() -> Symbols {
    let mut symbols = Symbols::default();
    let whole = Literal::Integer;
    add(
        &mut symbols,
        1,
        "Attribute",
        &[("Base", seconds(0.0)), ("Meta", Literal::Boolean(false))],
        &[
            ("Health", vec![("Base", seconds(100.0))]),
            ("Mana", vec![("Base", seconds(50.0))]),
        ],
    );
    add(
        &mut symbols,
        2,
        "Tag",
        &[("Note", text(""))],
        &[("State.Poisoned", vec![]), ("Event.Strike", vec![])],
    );
    add(
        &mut symbols,
        3,
        "Effect",
        &[
            ("Policy", whole(0)),
            ("Duration", seconds(0.0)),
            ("Period", seconds(0.0)),
            ("Grants", text("")),
        ],
        &[
            ("Damage", vec![]),
            (
                "Poison",
                vec![
                    ("Policy", whole(1)),
                    ("Duration", seconds(3.0)),
                    ("Period", seconds(1.0)),
                    ("Grants", text("State.Poisoned")),
                ],
            ),
        ],
    );
    let said: Said = vec![
        ("Effect", text("Damage")),
        ("Attribute", text("Health")),
        ("Amount", seconds(-25.0)),
    ];
    let again: Said = vec![
        ("Effect", text("Poison")),
        ("Attribute", text("Health")),
        ("Amount", seconds(-5.0)),
    ];
    add(
        &mut symbols,
        4,
        "Change",
        &[
            ("Effect", text("")),
            ("Attribute", text("")),
            ("Operation", whole(0)),
            ("Amount", seconds(0.0)),
        ],
        &[("a", said), ("b", again)],
    );
    symbols
}

fn written(symbols: &Symbols) -> Result<String, Box<dyn std::error::Error>> {
    match compiler::content(symbols) {
        Ok(Some(source)) => Ok(source),
        _ => Err("the declarations were not written".into()),
    }
}

#[test]
fn the_rows_become_what_the_game_hands_to_the_library() -> Result<(), Box<dyn std::error::Error>> {
    let source = written(&sample())?;
    for line in [
        "pub const HEALTH: gas_core::identity::AttributeId = gas_core::identity::AttributeId::new(1);",
        "pub const MANA: gas_core::identity::AttributeId = gas_core::identity::AttributeId::new(2);",
        "declarations.add(\"State.Poisoned\").ok()?;",
        "library.attribute(\"Health\", HEALTH).ok()?;",
        "base: 100.0,",
        "library.effect(\"Damage\", effect).ok()?;",
        "EffectDefinition::new(gas_core::effects::DurationPolicy::Duration)",
        "effect.duration = 3.0;",
        "effect.period = 1.0;",
        "change(HEALTH, gas_core::attributes::ModifierOp::Add, -25.0)",
        "table.find(\"State.Poisoned\")?",
        "pub fn declare(library: &mut gas_core::library::Library, table: &gas_core::tags::TagTable) -> Option<()> {",
    ] {
        assert!(source.contains(line), "{line}\n{source}");
    }
    Ok(())
}

#[test]
fn a_change_that_names_nothing_is_refused() {
    let mut bad = sample();
    if let Some(Held::Table(table)) = bad.contents.get_mut(3).map(|held| &mut held.what)
        && let Some(row) = table.rows.first_mut()
        && let Literal::Record { fields, .. } = &mut row.value
    {
        *fields = vec![(visual::graph::SymbolId::new(401), text("Nowhere"))].into();
    }
    assert!(matches!(compiler::content(&bad), Err(why) if why.contains("effect")));
}

#[test]
fn the_browser_lists_what_the_tables_declare() {
    let lines = compiler::browse(&sample());
    for line in [
        "Attribute  Health  ·  base 100",
        "Tag  State.Poisoned",
        "Effect  Damage  ·  instant",
        "Effect  Poison  ·  duration 3 s, every 1 s  ·  grants State.Poisoned",
        "Change  Damage  ·  Health add -25",
    ] {
        assert!(lines.iter().any(|held| held == line), "{line}\n{lines:#?}");
    }
}

#[test]
fn a_document_without_rules_lists_nothing() {
    assert!(compiler::browse(&Symbols::default()).is_empty());
}

fn with_abilities(effect: &str) -> Symbols {
    let mut symbols = sample();
    add(
        &mut symbols,
        5,
        "Ability",
        &[
            ("Effect", text("")),
            ("Target", Literal::Integer(0)),
            ("Cost", text("")),
            ("CostAmount", seconds(0.0)),
            ("Cooldown", seconds(0.0)),
            ("CooldownTag", text("")),
            ("Cue", text("")),
        ],
        &[
            (
                "Strike",
                vec![
                    ("Effect", text(effect)),
                    ("Target", Literal::Integer(1)),
                    ("Cost", text("Mana")),
                    ("CostAmount", seconds(20.0)),
                    ("Cooldown", seconds(2.0)),
                    ("CooldownTag", text("Event.Strike")),
                    ("Cue", text("Event.Strike, State.Poisoned")),
                ],
            ),
            // On its owner, free: what an ability is when its row says nothing else.
            ("Mend", vec![("Effect", text("Damage"))]),
        ],
    );
    symbols
}

#[test]
fn an_ability_pays_applies_and_cools_down() -> Result<(), Box<dyn std::error::Error>> {
    let source = written(&with_abilities("Damage"))?;
    for line in [
        "impl gas_core::world::Ability for Applies {",
        "library.find_effect(\"Damage\")?",
        "made.requires_event_target = true;",
        "if cx.is_current()",
        "target: MANA,",
        "gas_core::magnitudes::Scalable::flat(20.0)",
        "cooldown.duration = 2.0;",
        "table.find(\"Event.Strike\")?, table.find(\"State.Poisoned\")?",
        "library.ability(\"Strike\", made).ok()?;",
    ] {
        assert!(source.contains(line), "{line}\n{source}");
    }
    Ok(())
}

#[test]
fn an_ability_that_applies_nothing_known_is_refused() {
    assert!(matches!(
        compiler::content(&with_abilities("Nowhere")),
        Err(why) if why.contains("effect")
    ));
}

/// The `gas_core` tests compile and run this file: it is what the compiler writes, to the byte.
#[test]
fn what_the_runtime_tests_run_is_what_is_written() -> Result<(), Box<dyn std::error::Error>> {
    assert_eq!(
        written(&with_abilities("Damage"))?,
        include_str!("golden/strike.rs")
    );
    Ok(())
}
