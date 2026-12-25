//! Effects a state holds while it is active, and tag conditions that nest.

use super::{Outcome, rule, state, symbols, written};
use visual::semantic::{RulePriority, StateTree, Symbols, TagAsk, TagGroup, TreeState, TreeWhen};

#[path = "../tables/mod.rs"]
mod tables;

use tables::{Said, add, seconds, text};
use visual::graph::Literal;

fn group(matching: TagAsk, tags: &[&str], groups: Vec<TagGroup>) -> TagGroup {
    TagGroup {
        matching,
        tags: tags.iter().map(|tag| Box::from(*tag)).collect(),
        groups,
    }
}

/// Wards itself while armed and either hurt or not scared; hides unless armed
/// and scared; else rests.
pub fn warden() -> StateTree {
    let calm = group(TagAsk::Absent, &["Is.Scared"], Vec::new());
    let ward = TreeState {
        requires: vec!["Is.Armed".into()],
        groups: vec![group(TagAsk::Any, &["Is.Hurt"], vec![calm])],
        effects: vec!["Ward".into()],
        ..state("Ward", Some(0))
    };
    let both = group(TagAsk::All, &["Is.Armed", "Is.Scared"], Vec::new());
    let hide = TreeState {
        matching: TagAsk::Absent,
        groups: vec![both],
        ..state("Hide", Some(0))
    };
    StateTree {
        states: vec![state("Warden", None), ward, hide, state("Rest", Some(0))],
        ..StateTree::default()
    }
}

/// A tag table and an effect table after whatever `symbols` holds: `Ward`
/// only grants a tag, `Burn` passes, `Pulse` repeats and `Drain` changes a
/// number.
pub fn effects(symbols: &mut Symbols) {
    let whole = Literal::Integer;
    add(
        symbols,
        40,
        "Tag",
        &[("Note", text(""))],
        &[("State.Warded", vec![])],
    );
    let forever = |more: Said<'static>| {
        let mut said: Said = vec![("Policy", whole(2))];
        said.extend(more);
        said
    };
    add(
        symbols,
        41,
        "Effect",
        &[
            ("Policy", whole(0)),
            ("Duration", seconds(0.0)),
            ("Period", seconds(0.0)),
            ("Grants", text("")),
        ],
        &[
            ("Ward", forever(vec![("Grants", text("State.Warded"))])),
            (
                "Burn",
                vec![("Policy", whole(1)), ("Duration", seconds(3.0))],
            ),
            ("Pulse", forever(vec![("Period", seconds(1.0))])),
            ("Drain", forever(Vec::new())),
        ],
    );
}

fn changes(symbols: &mut Symbols) {
    add(
        symbols,
        42,
        "Attribute",
        &[("Base", seconds(0.0)), ("Meta", Literal::Boolean(false))],
        &[("Health", vec![])],
    );
    let drain: Said = vec![
        ("Effect", text("Drain")),
        ("Attribute", text("Health")),
        ("Amount", seconds(-1.0)),
    ];
    add(
        symbols,
        43,
        "Change",
        &[
            ("Effect", text("")),
            ("Attribute", text("")),
            ("Operation", Literal::Integer(0)),
            ("Amount", seconds(0.0)),
        ],
        &[("a", drain)],
    );
}

fn holding(effect: &str) -> Symbols {
    let mut tree = warden();
    if let Some(ward) = tree.states.get_mut(1) {
        ward.effects = vec![effect.into()];
    }
    let mut out = symbols(vec![("Warden", tree)]);
    effects(&mut out);
    changes(&mut out);
    out
}

#[test]
fn a_state_holds_only_an_effect_that_stays_and_only_grants_tags() -> Outcome {
    let compiled = |name| compiler::content(&holding(name)).map(drop);
    assert_eq!(compiled("Ward"), Ok(()));
    let more =
        Err("A state holds only an effect that is infinite, does not repeat and only grants tags.");
    for name in ["Burn", "Pulse", "Drain"] {
        assert_eq!(compiled(name), more, "{name}");
    }
    let unknown = Err("A state holds an effect that is not in the table of effects.");
    assert_eq!(compiled("Missing"), unknown);
    let without = symbols(vec![("Warden", warden())]);
    assert_eq!(compiler::content(&without).map(drop), unknown);
    Ok(())
}

#[test]
fn nested_conditions_are_written_as_queries_and_change_the_record() -> Outcome {
    let out = written(&holding("Ward"))?;
    assert!(out.contains("fn tag_queries"), "{out}");
    assert!(out.contains("Operator::AnyOf"), "{out}");
    assert!(out.contains("facts.asks(1)"), "{out}");
    assert!(out.contains("&[\"Ward\"]"), "{out}");

    let hash = |tree: StateTree| -> Result<String, &'static str> {
        let mut held = symbols(vec![("Warden", tree)]);
        effects(&mut held);
        changes(&mut held);
        let text = written(&held)?;
        let mut lines = text.lines().skip_while(|line| !line.contains("fn hash"));
        Ok(lines.nth(1).ok_or("no hash")?.trim().to_owned())
    };
    let before = hash(warden())?;
    for spoil in [
        |tree: &mut StateTree| {
            let held = tree
                .states
                .get_mut(1)
                .and_then(|state| state.groups.first_mut());
            if let Some(group) = held {
                group.matching = TagAsk::All;
            }
        },
        |tree: &mut StateTree| {
            if let Some(state) = tree.states.get_mut(1) {
                state.effects.clear();
            }
        },
    ] {
        let mut tree = warden();
        spoil(&mut tree);
        assert_ne!(hash(tree)?, before);
    }
    Ok(())
}

#[test]
fn a_nested_condition_keeps_a_rule_at_once_from_being_sure() -> Outcome {
    let mut tree = StateTree {
        states: vec![
            state("Round", None),
            state("Here", Some(0)),
            state("There", Some(0)),
        ],
        ..StateTree::default()
    };
    if let Some(here) = tree.states.get_mut(1) {
        here.rules
            .push(rule(TreeWhen::Now, 2, RulePriority::Normal));
    }
    if let Some(there) = tree.states.get_mut(2) {
        there.groups = vec![group(TagAsk::Any, &["Has.Key"], Vec::new())];
        there
            .rules
            .push(rule(TreeWhen::Now, 1, RulePriority::Normal));
    }
    compiler::content(&symbols(vec![("Round", tree)]))?;
    Ok(())
}
