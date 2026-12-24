use super::*;
use debugger::{Breakpoint, ReceiverRole};
use visual::graph::{Compare, Condition, Hits, Message, SymbolId};

fn group(line: u32) -> Group {
    vec![vec![Breakpoint {
        file: String::from("functions.rs"),
        line,
        role: ReceiverRole::Free,
        use_depth: None,
    }]]
}

fn target(beat: u32) -> Target {
    Target::Beat {
        document: 1,
        symbol: SymbolId::new(1),
        beat,
    }
}

fn local() -> Watched {
    Watched::Variable(SymbolId::new(2))
}

fn above_two() -> Trigger {
    Trigger {
        condition: Some(Condition {
            value: local(),
            compare: Compare::Greater,
            against: Constant::Integer(2),
        }),
        ..Trigger::default()
    }
}

/// Whether the game is held each time the value is each of `values`.
fn held(rules: &mut Rules, values: &[Option<i64>]) -> Vec<bool> {
    let at = group(7);
    values
        .iter()
        .map(|value| rules.judge(&[&at], |_, _| value.map(Constant::Integer)))
        .collect()
}

#[test]
fn a_condition_and_then_a_hit_count_decide_whether_it_stops() {
    let mut rules = Rules::default();
    let trigger = Trigger {
        hits: Some(Hits::Exactly(2)),
        ..above_two()
    };
    rules.replace(vec![Rule::new(target(0), group(7), trigger.clone())]);
    // Only the arrivals with the condition true are counted.
    let values = [Some(1), Some(3), Some(0), Some(4), Some(5)];
    assert_eq!(
        held(&mut rules, &values),
        [false, false, false, true, false]
    );
    // The same rule again keeps its count; a new one starts over.
    rules.replace(vec![Rule::new(target(0), group(7), trigger)]);
    assert_eq!(held(&mut rules, &[Some(9)]), [false]);
    rules.replace(vec![Rule::new(target(0), group(7), above_two())]);
    assert_eq!(held(&mut rules, &[Some(9)]), [true]);
}

#[test]
fn what_cannot_be_read_holds_the_game_and_says_so() {
    let mut rules = Rules::default();
    rules.replace(vec![Rule::new(target(0), group(7), above_two())]);
    assert_eq!(held(&mut rules, &[None]), [true]);
    assert!(
        rules
            .said
            .iter()
            .any(|line| line.text.contains("could not be read"))
    );
}

#[test]
fn a_logpoint_writes_its_values_and_does_not_stop() {
    let mut rules = Rules::default();
    let trigger = Trigger {
        log: Some(Message {
            text: "seen".into(),
            values: vec![local()],
        }),
        ..Trigger::default()
    };
    rules.replace(vec![Rule::new(target(0), group(7), trigger)]);
    assert_eq!(held(&mut rules, &[Some(4)]), [false]);
    let line = Said {
        target: target(0),
        text: "seen".into(),
        values: vec![(local(), Some(String::from("4")))],
    };
    assert_eq!(rules.said.pop_front(), Some(line));
}

#[test]
fn log_lines_are_bounded_where_they_are_shown_without_the_game_printing()
-> crate::studio::draft::Outcome {
    let mut studio = Studio::new().map_err(|error| error.message())?;
    for _ in 0..3 {
        let mut rules = studio.run.rules.lock().map_err(|_| "no rules")?;
        for _ in 0..KEPT {
            rules.say(Said {
                target: target(0),
                text: "seen".into(),
                values: Vec::new(),
            });
        }
        drop(rules);
        studio.take_logged();
    }
    assert_eq!(studio.run.live.len(), super::super::tail::KEPT);
    assert_eq!(studio.run.logged.len(), KEPT);
    Ok(())
}

#[test]
fn a_breakpoint_that_went_passes_and_a_place_without_a_rule_holds() {
    let mut rules = Rules::default();
    rules.replace(vec![Rule::new(target(0), group(7), Trigger::default())]);
    assert_eq!(held(&mut rules, &[None]), [true]);
    rules.replace(Vec::new());
    assert_eq!(held(&mut rules, &[None]), [false]);
    // A state has no rule: it stops as it always did.
    let (state, node) = (group(9), group(7));
    assert!(rules.judge(&[&node, &state], |_, _| None));
    // Two nodes at one place: either of them holds it.
    rules.replace(vec![
        Rule::new(target(1), group(7), above_two()),
        Rule::new(target(2), group(7), Trigger::default()),
    ]);
    assert_eq!(held(&mut rules, &[Some(0)]), [true]);
}
