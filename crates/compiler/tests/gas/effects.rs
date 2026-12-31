//! Stacking, chance, conditions, grants and cues of an effect: the optional
//! columns of `Effect` and the rows of `EffectTag`, `EffectGrant` and `EffectCue`.

use crate::tables::{Said, add, seconds, text};
use crate::written;
use visual::graph::Literal;
use visual::semantic::Symbols;

/// What a document says of its effects beyond their timing.
#[derive(Default)]
struct Game<'a> {
    /// What the row of `Aura`, an infinite effect, says of the new columns.
    aura: Said<'a>,
    tags: &'a [(&'a str, &'a str, &'a str)],
    grants: &'a [(&'a str, &'a str)],
    cues: &'a [(&'a str, &'a str)],
    /// The `Tags` of the ability `Jab`.
    jab: &'a str,
    /// Its `ActivationRequired` and `ActivationBlocked`.
    gates: (&'a str, &'a str),
}

/// Two rows may say the same thing, so each has a name of its own.
const ROWS: [&str; 10] = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j"];

fn rows_of<'a>(
    columns: &[&'a str],
    said: impl Iterator<Item = Vec<&'a str>>,
) -> Vec<(&'a str, Said<'a>)> {
    ROWS.iter()
        .zip(said)
        .map(|(row, values)| {
            let cells = columns.iter().zip(values);
            (
                *row,
                cells
                    .map(|(column, value)| (*column, text(value)))
                    .collect(),
            )
        })
        .collect()
}

fn table(symbols: &mut Symbols, at: u32, name: &str, columns: &[&str], said: Vec<Vec<&str>>) {
    let defaults: Vec<(&str, Literal)> = columns.iter().map(|column| (*column, text(""))).collect();
    add(
        symbols,
        at,
        name,
        &defaults,
        &rows_of(columns, said.into_iter()),
    );
}

fn symbols(game: &Game<'_>) -> Symbols {
    let mut symbols = Symbols::default();
    let (whole, yes) = (Literal::Integer, Literal::Boolean);
    let tags = [
        ("Effect.Poison", vec![]),
        ("State.Guard", vec![]),
        ("State.Marked", vec![]),
        ("Cue.Aura", vec![]),
    ];
    add(&mut symbols, 2, "Tag", &[("Note", text(""))], &tags);
    let mut aura: Said = game.aura.clone();
    if aura.iter().all(|(column, _)| *column != "Policy") {
        aura.push(("Policy", whole(2)));
    }
    add(
        &mut symbols,
        3,
        "Effect",
        &[
            ("Policy", whole(0)),
            ("Duration", seconds(0.0)),
            ("DurationCaller", text("")),
            ("Period", seconds(0.0)),
            ("Grants", text("")),
            ("Stacking", whole(0)),
            ("StackLimit", whole(0)),
            ("StackMagnitude", yes(true)),
            ("RefreshDuration", yes(false)),
            ("ResetPeriod", yes(false)),
            ("Expiration", whole(0)),
            ("DenyOverflow", yes(false)),
            ("ClearOnOverflow", yes(false)),
            ("Overflow", text("")),
            ("Chance", seconds(1.0)),
            ("ExecuteOnApplication", yes(false)),
            ("PeriodCaller", text("")),
        ],
        &[
            ("Hit", vec![]),
            ("Aura", aura),
            (
                "Burn",
                vec![
                    ("Policy", whole(1)),
                    ("Duration", seconds(3.0)),
                    ("Period", seconds(1.0)),
                ],
            ),
        ],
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
            ("Tags", text("")),
            ("ActivationRequired", text("")),
            ("ActivationBlocked", text("")),
        ],
        &[(
            "Jab",
            vec![
                ("Effect", text("Hit")),
                ("Tags", text(game.jab)),
                ("ActivationRequired", text(game.gates.0)),
                ("ActivationBlocked", text(game.gates.1)),
            ],
        )],
    );
    let tags = game.tags.iter().map(|row| vec![row.0, row.1, row.2]);
    table(
        &mut symbols,
        7,
        "EffectTag",
        &["Effect", "Role", "Tag"],
        tags.collect(),
    );
    let grants = game.grants.iter().map(|row| vec![row.0, row.1]);
    table(
        &mut symbols,
        8,
        "EffectGrant",
        &["Effect", "Ability"],
        grants.collect(),
    );
    let cues = game.cues.iter().map(|row| vec![row.0, row.1]);
    table(
        &mut symbols,
        9,
        "EffectCue",
        &["Effect", "Tag"],
        cues.collect(),
    );
    symbols
}

fn holds(game: &Game<'_>, lines: &[&str]) -> Result<(), Box<dyn std::error::Error>> {
    let source = written(&symbols(game))?;
    for line in lines {
        assert!(source.contains(line), "{line}\n{source}");
    }
    Ok(())
}

#[test]
fn the_stacking_columns_become_the_stacking_of_the_effect() -> Result<(), Box<dyn std::error::Error>>
{
    let whole = Literal::Integer;
    let yes = Literal::Boolean;
    let aura = vec![
        ("Stacking", whole(2)),
        ("StackLimit", whole(3)),
        ("RefreshDuration", yes(true)),
        ("ResetPeriod", yes(true)),
        ("Expiration", whole(1)),
        ("DenyOverflow", yes(true)),
        ("ClearOnOverflow", yes(true)),
        ("Overflow", text("Hit")),
    ];
    holds(
        &Game {
            aura,
            ..Game::default()
        },
        &[
            "effect.stacking = gas_core::effects::Stacking {",
            "kind: gas_core::effects::StackingType::AggregateByTarget,",
            "limit: 3,",
            "factor_in_stack_count: true,",
            "deny_overflow: true,",
            "clear_on_overflow: true,",
            "overflow: vec![gas_core::effects::EffectLink::Named(gas_core::identity::DefinitionId::from_path(\"Hit\")?)],",
            "duration_refresh: gas_core::effects::OnReapplication::Restart,",
            "period_reset: gas_core::effects::OnReapplication::Restart,",
            "expiration: gas_core::effects::StackExpiration::RemoveSingleStackAndRefreshDuration,",
        ],
    )?;
    let aura = vec![("Stacking", whole(1)), ("StackMagnitude", yes(false))];
    holds(
        &Game {
            aura,
            ..Game::default()
        },
        &[
            "kind: gas_core::effects::StackingType::AggregateBySource,",
            "limit: 0,",
            "factor_in_stack_count: false,",
            "overflow: Vec::new(),",
            "duration_refresh: gas_core::effects::OnReapplication::Never,",
            "expiration: gas_core::effects::StackExpiration::ClearEntireStack,",
        ],
    )
}

#[test]
fn a_chance_below_one_is_a_component() -> Result<(), Box<dyn std::error::Error>> {
    holds(
        &Game {
            aura: vec![("Chance", seconds(0.25))],
            ..Game::default()
        },
        &["effect.components = vec![gas_core::effects::Component::Chance(0.25)];"],
    )?;
    // A row that says nothing new is written as before the columns existed.
    let source = written(&symbols(&Game::default()))?;
    for absent in ["stacking", "components", "effect.cues"] {
        assert!(!source.contains(absent), "{absent}\n{source}");
    }
    Ok(())
}

#[test]
fn each_role_of_a_tag_is_a_component() -> Result<(), Box<dyn std::error::Error>> {
    let tags = [
        ("Aura", "Asset", "Effect.Poison"),
        ("Aura", "Grant", "State.Guard"),
        ("Aura", "Require", "State.Marked"),
        ("Aura", "Forbid", "State.Guard"),
        ("Aura", "Immunity", "Effect.Poison"),
        ("Aura", "Remove", "Effect.Poison"),
        ("Aura", "BlockAbilities", "State.Marked"),
        ("Aura", "CancelAbilities", "State.Marked"),
    ];
    holds(
        &Game {
            tags: &tags,
            ..Game::default()
        },
        &[
            "gas_core::effects::Component::AssetTags(vec![table.find(\"Effect.Poison\")?])",
            "gas_core::effects::Component::TargetTags(vec![table.find(\"State.Guard\")?])",
            "gas_core::effects::Component::Requirements { application: gas_core::tags::TagQuery::new(gas_core::tags::TagQueryExpression { operator: gas_core::tags::Operator::AllOf, tags: vec![table.find(\"State.Marked\")?], expressions: vec![gas_core::tags::TagQueryExpression { operator: gas_core::tags::Operator::NoneOf, tags: vec![table.find(\"State.Guard\")?], expressions: Vec::new() }] }), ongoing: gas_core::tags::TagQuery::default(), removal: gas_core::tags::TagQuery::default() }",
            "gas_core::effects::Component::Immunity(gas_core::effects::EffectQuery { asset_tags: gas_core::tags::TagQuery::new(",
            "gas_core::effects::Component::RemoveOther(gas_core::effects::EffectQuery { asset_tags: ",
            "gas_core::effects::Component::BlockAbilities(gas_core::tags::TagQuery::new(",
            "gas_core::effects::Component::CancelAbilities(gas_core::tags::TagQuery::new(",
        ],
    )?;
    let lasting = [
        ("Aura", "OngoingRequire", "State.Marked"),
        ("Aura", "RemovalForbid", "State.Guard"),
    ];
    holds(
        &Game {
            tags: &lasting,
            ..Game::default()
        },
        &[
            "gas_core::effects::Component::Requirements { application: gas_core::tags::TagQuery::default(), ongoing: gas_core::tags::TagQuery::new(gas_core::tags::TagQueryExpression { operator: gas_core::tags::Operator::AllOf, tags: vec![table.find(\"State.Marked\")?], expressions: Vec::new() }), removal: gas_core::tags::TagQuery::new(gas_core::tags::TagQueryExpression { operator: gas_core::tags::Operator::NoneOf, tags: vec![table.find(\"State.Guard\")?], expressions: Vec::new() }) }",
        ],
    )?;
    let only = [("Aura", "Forbid", "State.Guard")];
    holds(
        &Game {
            tags: &only,
            ..Game::default()
        },
        &["operator: gas_core::tags::Operator::NoneOf, tags: vec![table.find(\"State.Guard\")?]"],
    )
}

#[test]
fn an_effect_grants_abilities_by_their_names() -> Result<(), Box<dyn std::error::Error>> {
    holds(
        &Game {
            grants: &[("Aura", "Jab")],
            ..Game::default()
        },
        &[
            "gas_core::effects::Component::GrantAbilities(vec![gas_core::effects::AbilityGrant { ability: gas_core::identity::DefinitionId::from_path(\"Jab\")?, level: None, input: None, removal: gas_core::effects::GrantRemoval::CancelAndRemove }])",
        ],
    )
}

#[test]
fn an_effect_plays_its_cues_while_it_lasts() -> Result<(), Box<dyn std::error::Error>> {
    let cues = [
        ("Aura", "Cue.Aura"),
        ("Hit", "Cue.Aura"),
        ("Burn", "Cue.Aura"),
    ];
    let source = written(&symbols(&Game {
        cues: &cues,
        ..Game::default()
    }))?;
    let bound = |kind: &str| {
        [
            "gas_core::effects::CueBinding { tag: table.find(\"Cue.Aura\")?, kind: gas_core::effects::CueKind::",
            kind,
            ", magnitude_attribute: None, min_level: 0.0, max_level: 0.0, local_only: false }",
        ]
        .concat()
    };
    for (kind, times) in [("OnApplication", 1), ("Persistent", 2), ("OnPeriodic", 1)] {
        assert_eq!(
            source.matches(&bound(kind)).count(),
            times,
            "{kind}\n{source}"
        );
    }
    Ok(())
}

#[test]
fn an_effect_can_take_its_duration_from_its_caller() -> Result<(), Box<dyn std::error::Error>> {
    let aura = vec![
        ("Policy", Literal::Integer(1)),
        ("Duration", seconds(5.0)),
        ("DurationCaller", text("Effect.Poison")),
    ];
    holds(
        &Game {
            aura,
            ..Game::default()
        },
        &[
            "effect.duration = 5.0;",
            "effect.duration_magnitude = Some(gas_core::magnitudes::Magnitude::SetByCaller(gas_core::magnitudes::SetByCaller { tag: table.find(\"Effect.Poison\")?, default: 5.0, required: false }));",
        ],
    )?;
    let source = written(&symbols(&Game::default()))?;
    assert!(!source.contains("duration_magnitude"), "{source}");
    Ok(())
}

#[test]
fn a_periodic_effect_can_run_when_applied_and_take_its_period_from_its_caller()
-> Result<(), Box<dyn std::error::Error>> {
    let aura = vec![
        ("Period", seconds(1.0)),
        ("ExecuteOnApplication", Literal::Boolean(true)),
        ("PeriodCaller", text("Effect.Poison")),
    ];
    holds(
        &Game {
            aura,
            ..Game::default()
        },
        &[
            "effect.period = 1.0;",
            "effect.execute_on_application = true;",
            "effect.period_magnitude = Some(gas_core::magnitudes::Magnitude::SetByCaller(gas_core::magnitudes::SetByCaller { tag: table.find(\"Effect.Poison\")?, default: 1.0, required: false }));",
        ],
    )?;
    let source = written(&symbols(&Game::default()))?;
    assert!(!source.contains("execute_on_application"), "{source}");
    assert!(!source.contains("period_magnitude"), "{source}");
    Ok(())
}

#[test]
fn a_wrong_column_or_row_says_why() {
    let (whole, yes) = (Literal::Integer, Literal::Boolean);
    let stacked = |said: &[(&'static str, Literal)]| {
        let mut aura: Said = vec![("Stacking", whole(2))];
        aura.extend(said.iter().cloned());
        Game {
            aura,
            ..Game::default()
        }
    };
    let aura = |said: Said<'static>| Game {
        aura: said,
        ..Game::default()
    };
    let tag = |row: &'static [(&str, &str, &str)]| Game {
        tags: row,
        ..Game::default()
    };
    let grant = |row: &'static [(&str, &str)]| Game {
        grants: row,
        ..Game::default()
    };
    let cue = |row: &'static [(&str, &str)]| Game {
        cues: row,
        ..Game::default()
    };
    for (game, why) in [
        (aura(vec![("Stacking", whole(3))]), "Stacking of an effect"),
        (aura(vec![("StackLimit", whole(2))]), "need Stacking"),
        (
            aura(vec![("Stacking", whole(1)), ("Policy", whole(0))]),
            "instant effect",
        ),
        (stacked(&[("StackLimit", whole(-1))]), "StackLimit"),
        (stacked(&[("Expiration", whole(3))]), "Expiration"),
        (stacked(&[("DenyOverflow", yes(true))]), "need a StackLimit"),
        (stacked(&[("Overflow", text("Hit"))]), "need a StackLimit"),
        (
            stacked(&[("StackLimit", whole(2)), ("ClearOnOverflow", yes(true))]),
            "needs DenyOverflow",
        ),
        (
            stacked(&[("StackLimit", whole(2)), ("Overflow", text("Nowhere"))]),
            "Overflow names an effect",
        ),
        (aura(vec![("Chance", seconds(1.5))]), "Chance"),
        (
            aura(vec![("ExecuteOnApplication", yes(true))]),
            "needs a Period",
        ),
        (
            aura(vec![("PeriodCaller", text("State.Guard"))]),
            "needs a Period",
        ),
        (
            aura(vec![
                ("Period", seconds(1.0)),
                ("PeriodCaller", text("Nowhere")),
            ]),
            "period from a tag that is not in the table of tags",
        ),
        (
            aura(vec![("DurationCaller", text("State.Guard"))]),
            "only for an effect with a duration",
        ),
        (
            aura(vec![
                ("Policy", whole(1)),
                ("DurationCaller", text("Nowhere")),
            ]),
            "tag that is not in the table of tags",
        ),
        (
            tag(&[("Nowhere", "Asset", "State.Guard")]),
            "table of effects",
        ),
        (tag(&[("Aura", "Asset", "Nowhere")]), "table of tags"),
        (
            tag(&[("Aura", "Owns", "State.Guard")]),
            "Role of an effect tag",
        ),
        (
            tag(&[
                ("Aura", "Asset", "State.Guard"),
                ("Aura", "Asset", "State.Guard"),
            ]),
            "same tag",
        ),
        (tag(&[("Hit", "Immunity", "State.Guard")]), "instant effect"),
        (tag(&[("Hit", "Grant", "State.Guard")]), "instant effect"),
        (
            tag(&[("Hit", "RemovalRequire", "State.Guard")]),
            "no Ongoing or Removal row",
        ),
        (grant(&[("Aura", "Nowhere")]), "table of abilities"),
        (grant(&[("Nowhere", "Jab")]), "table of effects"),
        (grant(&[("Aura", "Jab"), ("Aura", "Jab")]), "same ability"),
        (grant(&[("Hit", "Jab")]), "instant effect"),
        (
            Game {
                aura: vec![("Grants", text("State.Guard"))],
                tags: &[("Aura", "Grant", "State.Guard")],
                ..Game::default()
            },
            "granted a tag once",
        ),
        (cue(&[("Aura", "Nowhere")]), "table of tags"),
        (cue(&[("Nowhere", "Cue.Aura")]), "table of effects"),
        (
            cue(&[("Aura", "Cue.Aura"), ("Aura", "Cue.Aura")]),
            "same cue",
        ),
    ] {
        let got = compiler::content(&symbols(&game));
        assert!(matches!(got, Err(said) if said.contains(why)), "{why}");
    }
    // Rows with no rules beside them are refused, not left out.
    let mut alone = symbols(&tag(&[("Aura", "Asset", "State.Guard")]));
    alone.contents.retain(|held| &*held.name == "EffectTag");
    assert!(matches!(compiler::content(&alone), Err(why) if why.contains("table of effects")));
}

/// What `BlockAbilities` and `CancelAbilities` match on a table ability.
#[test]
fn an_ability_carries_the_tags_of_its_column() -> Result<(), Box<dyn std::error::Error>> {
    holds(
        &Game {
            jab: "State.Guard",
            ..Game::default()
        },
        &["made.ability_tags = vec![table.find(\"State.Guard\")?];"],
    )
}

/// An ability activates only where its owner has every required tag and none of
/// the blocking ones.
#[test]
fn an_ability_is_gated_by_the_tags_of_its_columns() -> Result<(), Box<dyn std::error::Error>> {
    holds(
        &Game {
            gates: ("State.Guard", "State.Guard"),
            ..Game::default()
        },
        &[
            "made.activation_required = gas_core::tags::TagQuery::new(gas_core::tags::TagQueryExpression { operator: gas_core::tags::Operator::AllOf, tags: vec![table.find(\"State.Guard\")?], expressions: Vec::new() });",
            "made.activation_blocked = gas_core::tags::TagQuery::new(gas_core::tags::TagQueryExpression { operator: gas_core::tags::Operator::AnyOf, tags: vec![table.find(\"State.Guard\")?], expressions: Vec::new() });",
        ],
    )?;
    let got = compiler::content(&symbols(&Game {
        gates: ("State.Nowhere", ""),
        ..Game::default()
    }));
    assert!(matches!(got, Err(said) if said.contains("table of tags")));
    Ok(())
}
