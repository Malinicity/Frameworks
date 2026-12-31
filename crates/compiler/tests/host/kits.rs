//! A kit can consume by an ability and hand the state numbers of its item to its effect.

use super::tables::{Said, add, seconds, text};
use super::{sample, whole, written};
use visual::graph::{Element, Literal};
use visual::semantic::Symbols;

type Outcome = Result<(), Box<dyn std::error::Error>>;

fn list(of: &[i64]) -> Literal {
    Literal::List {
        of: Element::Integer,
        items: of.iter().copied().map(Literal::Integer).collect(),
    }
}

/// The sample with tables of tags, effects and abilities, a sword of two state numbers and
/// these kits.
fn kitted(kits: &[(&str, Said)]) -> Symbols {
    let mut symbols = sample();
    symbols
        .contents
        .retain(|held| !["Item", "Kit"].contains(&&*held.name));
    symbols
        .structures
        .retain(|held| !["Item", "Kit"].contains(&&*held.name));
    add(
        &mut symbols,
        20,
        "Item",
        &[
            ("Width", whole(1)),
            ("Height", whole(1)),
            ("Mass", whole(1)),
            ("MaxStack", whole(5)),
            ("Slots", whole(0)),
            ("Fills", whole(0)),
            ("State", list(&[])),
        ],
        &[
            ("herb", vec![]),
            ("potion", vec![]),
            (
                "sword",
                vec![
                    ("Slots", whole(1)),
                    ("Fills", whole(1)),
                    ("State", list(&[0, 0])),
                ],
            ),
        ],
    );
    add(
        &mut symbols,
        21,
        "Tag",
        &[("Note", text(""))],
        &[
            ("Upgrade.Attack", vec![]),
            ("Upgrade.Luck", vec![]),
            ("Event.Kill", vec![]),
            ("Gear.Shiny", vec![]),
        ],
    );
    add(
        &mut symbols,
        22,
        "Effect",
        &[
            ("Policy", whole(2)),
            ("Duration", seconds(0.0)),
            ("Period", seconds(0.0)),
            ("Grants", text("")),
        ],
        &[("Edge", vec![]), ("Heal", vec![("Policy", whole(0))])],
    );
    add(
        &mut symbols,
        23,
        "Ability",
        &[
            ("Effect", text("Heal")),
            ("Target", whole(0)),
            ("Cost", text("")),
            ("CostAmount", seconds(0.0)),
            ("Cooldown", seconds(0.0)),
            ("CooldownTag", text("")),
            ("Cue", text("")),
            ("Activation", whole(0)),
        ],
        &[
            ("Recall", vec![]),
            ("Strike", vec![("Target", whole(1))]),
            ("Aura", vec![("Activation", whole(1))]),
        ],
    );
    add(
        &mut symbols,
        24,
        "Kit",
        &[
            ("Item", text("")),
            ("Source", text("")),
            ("Requires", text("")),
            ("Tag", text("")),
            ("Ability", text("")),
            ("Effect", text("")),
            ("Consume", text("")),
            ("ConsumeAbility", text("")),
            ("StateTags", text("")),
        ],
        kits,
    );
    symbols
}

fn refused(kits: &[(&str, Said)], word: &str) {
    let answer = compiler::content(&kitted(kits));
    assert!(
        matches!(&answer, Err(why) if why.contains(word)),
        "{word}: {answer:?}"
    );
}

#[test]
fn a_kit_consumes_by_an_ability() -> Outcome {
    let source = written(&kitted(&[(
        "a",
        vec![("Item", text("potion")), ("ConsumeAbility", text("Recall"))],
    )]))?;
    let line = "consume: Some(inventory_core::equipment::Consume::Ability(std::rc::Rc::clone(library.find_ability(\"Recall\")?))),";
    assert!(source.contains(line), "{source}");
    Ok(())
}

/// One that acts on the target of its event is thrown by `consume_item_about`.
#[test]
fn a_kit_consumes_an_ability_that_acts_on_another() -> Outcome {
    let source = written(&kitted(&[(
        "a",
        vec![("Item", text("potion")), ("ConsumeAbility", text("Strike"))],
    )]))?;
    assert!(
        source.contains("library.find_ability(\"Strike\")"),
        "{source}"
    );
    Ok(())
}

#[test]
fn a_kit_that_cannot_consume_what_it_names_is_refused() {
    let both = vec![
        ("Item", text("potion")),
        ("Consume", text("Heal")),
        ("ConsumeAbility", text("Recall")),
    ];
    refused(&[("a", both)], "not both");
    // The grant would start it, and then the item would: paid twice, or refused with the
    // effect already applied.
    let eager = vec![("Item", text("potion")), ("ConsumeAbility", text("Aura"))];
    refused(&[("a", eager)], "Activation is 0");
    let unknown = vec![
        ("Item", text("potion")),
        ("ConsumeAbility", text("Nothing")),
    ];
    refused(&[("a", unknown)], "table of abilities");
}

#[test]
fn a_kit_hands_its_state_numbers_to_its_effect() -> Outcome {
    let sword = vec![
        ("Item", text("sword")),
        ("Effect", text("Edge")),
        ("StateTags", text("Upgrade.Attack, Upgrade.Luck")),
    ];
    let source = written(&kitted(&[("a", sword)]))?;
    let line = "state_tags: vec![table.find(\"Upgrade.Attack\")?, table.find(\"Upgrade.Luck\")?],";
    assert!(source.contains(line), "{source}");
    Ok(())
}

#[test]
fn state_tags_that_cannot_be_read_are_refused() {
    let sword = |effect: &'static str, tags: &'static str| {
        vec![(
            "a",
            vec![
                ("Item", text("sword")),
                ("Effect", text(effect)),
                ("StateTags", text(tags)),
            ],
        )]
    };
    refused(&sword("", "Upgrade.Attack"), "needs the Effect");
    refused(&sword("Edge", "Upgrade.Attack,"), "none left out");
    refused(&sword("Edge", "Upgrade.Attack, Upgrade.Attack"), "once");
    refused(&sword("Edge", "Upgrade.Nothing"), "table of tags");
    let potion = vec![
        ("Item", text("potion")),
        ("Effect", text("Edge")),
        ("StateTags", text("Upgrade.Attack")),
    ];
    refused(&[("a", potion)], "State numbers");
}

/// A table made before the columns existed writes what it wrote: no ability, no state.
#[test]
fn a_kit_table_without_the_new_columns_is_written_as_before() -> Outcome {
    let source = written(&sample())?;
    assert!(source.contains("state_tags: Vec::new(),"), "{source}");
    assert!(!source.contains("Consume::Ability"), "{source}");
    Ok(())
}

/// The kit of a sword whose effect changes attack by what these rows say.
fn called(changes: &[(&str, Said)]) -> Symbols {
    let mut symbols = kitted(&[(
        "a",
        vec![
            ("Item", text("sword")),
            ("Effect", text("Edge")),
            ("StateTags", text("Upgrade.Attack, Upgrade.Luck")),
        ],
    )]);
    add(
        &mut symbols,
        25,
        "Attribute",
        &[
            ("Base", seconds(1.0)),
            ("Meta", Literal::Boolean(false)),
            ("Clamp", Literal::Boolean(false)),
            ("Min", seconds(0.0)),
            ("Max", seconds(0.0)),
            ("MaxAttribute", text("")),
        ],
        &[("Attack", vec![])],
    );
    add(
        &mut symbols,
        26,
        "Change",
        &[
            ("Effect", text("Edge")),
            ("Attribute", text("Attack")),
            ("Operation", whole(0)),
            ("Amount", seconds(2.0)),
            ("SourceAttribute", text("")),
            ("Coefficient", seconds(1.0)),
            ("Caller", text("Upgrade.Attack")),
        ],
        changes,
    );
    symbols
}

#[test]
fn a_change_takes_its_amount_from_the_caller() -> Outcome {
    let source = written(&called(&[
        ("a", vec![]),
        (
            "b",
            vec![
                ("Caller", text("Upgrade.Luck")),
                ("Coefficient", seconds(3.0)),
            ],
        ),
    ]))?;
    for line in [
        "push(called(ATTACK, gas_core::attributes::ModifierOp::Add, table.find(\"Upgrade.Attack\")?, 2.0));",
        "push(scaled(ATTACK, gas_core::attributes::ModifierOp::Add, table.find(\"Upgrade.Luck\")?, 3.0, 2.0));",
        "impl gas_core::magnitudes::MagnitudeCalculation for Scaled",
    ] {
        assert!(source.contains(line), "{line}\n{source}");
    }
    Ok(())
}

#[test]
fn a_caller_that_cannot_bring_the_amount_is_refused() {
    let wrong = [
        (vec![("Caller", text("Upgrade.Nothing"))], "table of tags"),
        (vec![("SourceAttribute", text("Attack"))], "not both"),
        (vec![("Coefficient", seconds(0.0))], "other than 0"),
    ];
    for (row, word) in wrong {
        let answer = compiler::content(&called(&[("a", row)]));
        assert!(
            matches!(&answer, Err(why) if why.contains(word)),
            "{word}: {answer:?}"
        );
    }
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
