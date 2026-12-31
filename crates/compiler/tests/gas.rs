//! The attributes, tags and effects of a game are rows of four tables, written
//! as what the game hands to the GAS library.

#[path = "gas/cues.rs"]
mod cues;
#[path = "gas/effects.rs"]
mod effects;
#[path = "gas/levels.rs"]
mod levels;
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
            ("CostByLevel", levels::numbers(&[])),
            ("CooldownByLevel", levels::numbers(&[])),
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
            // Three ranks in one row: the level of the grant picks the entry.
            (
                "Bolt",
                vec![
                    ("Effect", text("Damage")),
                    ("Cost", text("Mana")),
                    ("CostByLevel", levels::numbers(&[8.0, 12.0, 16.0])),
                    ("CooldownByLevel", levels::numbers(&[1.4, 1.5, 1.6])),
                    ("CooldownTag", text("State.Poisoned")),
                ],
            ),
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

/// An empty cell is not a wrong name: the refusal says what the row lacks.
#[test]
fn an_ability_with_neither_effect_nor_graph_says_so() {
    assert!(matches!(
        compiler::content(&with_abilities("")),
        Err(why) if why == "An ability needs an Effect, or a Graph that applies its own."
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

/// Rule tables as they are made now: turns, turn cooldowns and a change that
/// reads an attribute of the source.
fn duel() -> Symbols {
    let mut symbols = Symbols::default();
    let whole = Literal::Integer;
    add(
        &mut symbols,
        1,
        "Attribute",
        &[("Base", seconds(0.0)), ("Meta", Literal::Boolean(false))],
        &[
            ("Health", vec![("Base", seconds(500.0))]),
            ("Attack", vec![("Base", seconds(40.0))]),
        ],
    );
    add(
        &mut symbols,
        2,
        "Tag",
        &[("Note", text(""))],
        &[("Cooldown.Jab", vec![]), ("State.Guard", vec![])],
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
            ("Turns", whole(0)),
        ],
        &[
            ("Punch", vec![]),
            (
                "Guard",
                vec![
                    ("Policy", whole(3)),
                    ("Turns", whole(2)),
                    ("Grants", text("State.Guard")),
                ],
            ),
            (
                "Bleed",
                vec![
                    ("Policy", whole(3)),
                    ("Turns", whole(3)),
                    ("Period", seconds(1.0)),
                ],
            ),
        ],
    );
    let punch: Said = vec![
        ("Effect", text("Punch")),
        ("Attribute", text("Health")),
        ("SourceAttribute", text("Attack")),
        ("Coefficient", seconds(-1.0)),
        ("Amount", seconds(-150.0)),
    ];
    let bleed: Said = vec![
        ("Effect", text("Bleed")),
        ("Attribute", text("Health")),
        ("SourceAttribute", text("Attack")),
        ("Coefficient", seconds(-0.5)),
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
            ("SourceAttribute", text("")),
            ("Coefficient", seconds(1.0)),
        ],
        &[("a", punch), ("b", bleed)],
    );
    add(
        &mut symbols,
        5,
        "Ability",
        &[
            ("Effect", text("")),
            ("Target", whole(0)),
            ("Cost", text("")),
            ("CostAmount", seconds(0.0)),
            ("Cooldown", seconds(0.0)),
            ("CooldownTag", text("")),
            ("Cue", text("")),
            ("CooldownTurns", whole(0)),
        ],
        &[(
            "Jab",
            vec![
                ("Effect", text("Punch")),
                ("Target", whole(1)),
                ("CooldownTurns", whole(2)),
                ("CooldownTag", text("Cooldown.Jab")),
            ],
        )],
    );
    symbols
}

/// The duel with one field of one row of the table at `table` changed.
fn said(table: usize, row: usize, field: &str, value: Literal) -> Symbols {
    let mut symbols = duel();
    let Some(Held::Table(held)) = symbols.contents.get_mut(table).map(|held| &mut held.what) else {
        return symbols;
    };
    let Some(structure) = symbols.structures.iter().find(|of| of.id == held.of) else {
        return symbols;
    };
    let port = structure.fields.iter().find(|port| *port.name == *field);
    if let Some(port) = port
        && let Some(row) = held.rows.get_mut(row)
        && let Literal::Record { fields, .. } = &mut row.value
    {
        let mut kept: Vec<_> = fields
            .iter()
            .filter(|(at, _)| *at != port.id)
            .cloned()
            .collect();
        kept.push((port.id, value));
        *fields = kept.into();
    }
    symbols
}

/// The `gas_core` tests compile and run this file too.
#[test]
fn turns_and_source_attributes_are_written_to_the_byte() -> Result<(), Box<dyn std::error::Error>> {
    assert_eq!(written(&duel())?, include_str!("golden/duel.rs"));
    Ok(())
}

#[test]
fn a_wrong_turn_or_source_attribute_says_why() {
    let whole = Literal::Integer;
    let (effects, changes, abilities) = (2, 3, 4);
    for (symbols, why) in [
        (said(effects, 0, "Policy", whole(4)), "3 (turns)"),
        (
            said(effects, 1, "Turns", whole(0)),
            "needs Turns of 1 or more",
        ),
        (said(effects, 1, "Turns", whole(-1)), "zero or more"),
        (
            said(effects, 0, "Turns", whole(1)),
            "only for a turn-based effect",
        ),
        (
            said(effects, 1, "Duration", seconds(2.0)),
            "not by Duration",
        ),
        (
            said(changes, 0, "SourceAttribute", text("Nowhere")),
            "source attribute",
        ),
        (
            said(changes, 0, "Coefficient", seconds(0.0)),
            "Coefficient other than 0",
        ),
        (said(abilities, 0, "Cooldown", seconds(1.0)), "not both"),
        (said(abilities, 0, "CooldownTurns", whole(-2)), "in turns"),
        (said(abilities, 0, "CooldownTag", text("")), "needs a tag"),
    ] {
        let got = compiler::content(&symbols);
        assert!(matches!(got, Err(said) if said.contains(why)), "{why}");
    }
}

#[test]
fn the_browser_says_turns_and_source_attributes() {
    let lines = compiler::browse(&duel());
    for line in [
        "Effect  Guard  ·  turn-based, 2 turns  ·  grants State.Guard",
        "Effect  Bleed  ·  turn-based, 3 turns, ticks each turn",
        "Change  Punch  ·  Health add -1 × source Attack + -150",
        "Ability  Jab  ·  applies Punch to the target  ·  cooldown 2 turns",
    ] {
        assert!(lines.iter().any(|held| held == line), "{line}\n{lines:#?}");
    }
}
