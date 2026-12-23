//! A state that chooses among its children by score or by weight.

use super::*;
use visual::semantic::{TreePick, TreeScore, TreeValue, TreeVariable, Weight};

fn scored(name: &str, parent: u16, variable: u16) -> TreeState {
    TreeState {
        score: TreeScore::Variable(variable),
        ..state(name, Some(parent))
    }
}

fn weighed(name: &str, parent: u16, weight: u32) -> TreeState {
    TreeState {
        weight: Weight(weight),
        ..state(name, Some(parent))
    }
}

/// Takes the higher of two moods, or draws one of three moves.
pub(crate) fn chooser() -> Result<StateTree, &'static str> {
    use RulePriority::Normal;
    let variable = |name: &str, start: f64| {
        Ok::<_, &'static str>(TreeVariable {
            id: 0,
            name: name.into(),
            start: TreeValue::Number(seconds(start)?),
        })
    };
    let group = |name: &str, pick| TreeState {
        pick,
        ..state(name, Some(0))
    };
    let mut tree = StateTree {
        issued: 0,
        states: vec![
            state("Chooser", None),
            state("Idle", Some(0)),
            group("Best", TreePick::Highest),
            scored("Calm", 2, 0),
            scored("Angry", 2, 1),
            group("Draw", TreePick::Weighted),
            weighed("Often", 5, 3),
            weighed("Never", 5, 0),
            weighed("Rare", 5, 1),
        ],
        variables: vec![variable("calm", 1.0)?, variable("anger", 0.0)?],
    };
    let on = |name: &str| TreeWhen::Event(name.into());
    if let Some(idle) = tree.states.get_mut(1) {
        idle.rules.push(rule(on("Best"), 2, Normal));
        idle.rules.push(rule(on("Draw"), 5, Normal));
    }
    for at in [2, 5] {
        if let Some(held) = tree.states.get_mut(at) {
            held.rules.push(rule(on("Back"), 1, Normal));
        }
    }
    Ok(tree)
}

#[test]
fn a_choice_that_could_never_be_made_is_refused() -> Outcome {
    let mut tree = chooser()?;
    if let Some(angry) = tree.states.get_mut(4) {
        angry.score = TreeScore::None;
    }
    let refused = compiler::content(&symbols(vec![("Chooser", tree)]));
    assert_eq!(refused, Err("A state chosen by score needs a score."));
    let mut tree = chooser()?;
    for child in tree
        .states
        .iter_mut()
        .filter(|state| state.parent == Some(5))
    {
        child.weight = Weight(0);
    }
    let refused = compiler::content(&symbols(vec![("Chooser", tree)]));
    assert_eq!(
        refused,
        Err("A state that draws by weight needs a child with a weight above zero.")
    );
    Ok(())
}
