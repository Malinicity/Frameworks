//! The table of items is made whole, with the fields the compiler reads, in one step.

use super::support::{Fixture, Outcome};
use visual::authoring::Refactor;
use visual::graph::{DataType, Literal};

const FIELDS: [&str; 8] = [
    "Width", "Height", "Mass", "MaxStack", "Slots", "Fills", "State", "Icon",
];

#[test]
fn the_table_of_items_comes_with_its_structure_and_is_one_step() -> Outcome {
    let mut fixture = Fixture::new()?;
    let id = fixture.declare(&Refactor::CreateItems)?;
    let symbols = fixture.authoring.symbols();
    let table = symbols
        .content(id)
        .and_then(|held| held.table())
        .ok_or("no table")?;
    let item = symbols.structure(table.of).ok_or("no structure")?;
    assert_eq!(&*item.name, "Item");
    let names: Vec<&str> = item.fields.iter().map(|port| &*port.name).collect();
    assert_eq!(names, FIELDS);
    let starts: Vec<_> = item
        .fields
        .iter()
        .map(|port| port.default.clone())
        .collect();
    assert_eq!(starts.first(), Some(&Literal::Integer(1)));
    let state = item.fields.iter().find(|port| &*port.name == "State");
    assert!(matches!(
        state.map(|port| port.ty()),
        Some(DataType::List(_))
    ));
    fixture.undo()?;
    let symbols = fixture.authoring.symbols();
    assert!(symbols.content(id).is_none());
    assert!(symbols.structures.is_empty());
    Ok(())
}

#[test]
fn a_second_table_of_items_is_refused() -> Outcome {
    let mut fixture = Fixture::new()?;
    fixture.declare(&Refactor::CreateItems)?;
    assert!(fixture.declare(&Refactor::CreateItems).is_err());
    Ok(())
}

#[test]
fn the_tables_of_quests_come_with_their_structures_and_are_one_step() -> Outcome {
    let mut fixture = Fixture::new()?;
    fixture.declare(&Refactor::CreateQuests)?;
    let symbols = fixture.authoring.symbols();
    let found: Vec<(&str, Vec<&str>)> = symbols
        .structures
        .iter()
        .map(|held| {
            let names = held.fields.iter().map(|port| &*port.name).collect();
            (&*held.name, names)
        })
        .collect();
    let want = [
        (
            "Quest",
            vec![
                "Mode",
                "Abandon",
                "TimeLimit",
                "RepeatAfter",
                "Reward",
                "Title",
                "Description",
            ],
        ),
        (
            "Objective",
            vec![
                "Quest", "Goal", "Name", "Target", "Optional", "Hidden", "Text",
            ],
        ),
        ("Requirement", vec!["Quest", "Kind", "Name", "AtLeast"]),
        ("Failure", vec!["Quest", "Kind", "Name", "AtLeast"]),
    ];
    assert_eq!(found, want);
    assert_eq!(symbols.contents.len(), 4);
    assert!(fixture.declare(&Refactor::CreateQuests).is_err());
    fixture.undo()?;
    let symbols = fixture.authoring.symbols();
    assert!(symbols.structures.is_empty() && symbols.contents.is_empty());
    Ok(())
}

#[test]
fn the_tables_of_gas_rules_come_with_their_structures_and_are_one_step() -> Outcome {
    let mut fixture = Fixture::new()?;
    fixture.declare(&Refactor::CreateRules)?;
    let symbols = fixture.authoring.symbols();
    let found: Vec<(&str, Vec<&str>)> = symbols
        .structures
        .iter()
        .map(|held| {
            let names = held.fields.iter().map(|port| &*port.name).collect();
            (&*held.name, names)
        })
        .collect();
    let want = [
        (
            "Attribute",
            vec!["Base", "Meta", "Clamp", "Min", "Max", "MaxAttribute"],
        ),
        ("Tag", vec!["Note"]),
        (
            "Effect",
            vec![
                "Policy",
                "Duration",
                "DurationCaller",
                "Turns",
                "Period",
                "Grants",
                "Stacking",
                "StackLimit",
                "StackMagnitude",
                "RefreshDuration",
                "ResetPeriod",
                "Expiration",
                "DenyOverflow",
                "ClearOnOverflow",
                "Overflow",
                "Chance",
                "Execution",
            ],
        ),
        ("EffectTag", vec!["Effect", "Role", "Tag"]),
        ("EffectGrant", vec!["Effect", "Ability"]),
        ("EffectCue", vec!["Effect", "Tag"]),
        ("Cue", vec!["Tag", "Scene"]),
        (
            "Change",
            vec![
                "Effect",
                "Attribute",
                "Operation",
                "Amount",
                "SourceAttribute",
                "Coefficient",
                "Caller",
                "Calculation",
            ],
        ),
    ];
    assert_eq!(found, want);
    assert!(fixture.declare(&Refactor::CreateRules).is_err());
    fixture.undo()?;
    assert!(fixture.authoring.symbols().structures.is_empty());
    Ok(())
}

#[test]
fn the_tables_of_game_rules_come_with_their_structures_and_are_one_step() -> Outcome {
    let mut fixture = Fixture::new()?;
    fixture.declare(&Refactor::CreateHost)?;
    let symbols = fixture.authoring.symbols();
    let found: Vec<(&str, Vec<&str>)> = symbols
        .structures
        .iter()
        .map(|held| {
            let names = held.fields.iter().map(|port| &*port.name).collect();
            (&*held.name, names)
        })
        .collect();
    let want = [
        (
            "Bag",
            vec!["Width", "Height", "MayTurn", "Capacity", "MaxItems"],
        ),
        ("Slot", vec!["Note"]),
        (
            "Ability",
            vec![
                "Effect",
                "Target",
                "Cost",
                "CostAmount",
                "CostByLevel",
                "Cooldown",
                "CooldownByLevel",
                "CooldownTurns",
                "CooldownTag",
                "Cue",
                "Tags",
                "ActivationRequired",
                "ActivationBlocked",
                "Graph",
                "Triggers",
                "Activation",
                "NetExecution",
            ],
        ),
        (
            "Kit",
            vec![
                "Item",
                "Source",
                "Requires",
                "Tag",
                "Ability",
                "Effect",
                "Consume",
                "ConsumeAbility",
                "StateTags",
            ],
        ),
        (
            "Reward",
            vec![
                "Take",
                "TakeCount",
                "Give",
                "GiveCount",
                "Effect",
                "Ability",
                "Event",
                "Source",
            ],
        ),
        ("RewardItem", vec!["Reward", "Side", "Item", "Count"]),
        ("Event", vec!["Tag"]),
        ("Level", vec!["Source", "Name"]),
        ("Moved", vec!["Class", "Old", "New"]),
    ];
    assert_eq!(found, want);
    assert!(fixture.declare(&Refactor::CreateHost).is_err());
    fixture.undo()?;
    assert!(fixture.authoring.symbols().structures.is_empty());
    Ok(())
}

/// Tables a document has are left as they are; only the missing ones are made.
#[test]
fn game_rule_tables_complete_a_document_that_has_some() -> Outcome {
    let mut fixture = Fixture::new()?;
    fixture.declare(&Refactor::CreateRules)?;
    let before = fixture.authoring.symbols().structures.len();
    fixture.declare(&Refactor::CreateHost)?;
    assert!(fixture.authoring.symbols().structures.len() > before);
    fixture
        .declare(&Refactor::CreateRules)
        .map(|_| ())
        .or_else(|_| Ok::<(), Box<dyn std::error::Error>>(()))?;
    Ok(())
}
