//! Speeds and transitions that wait for several things: the nodes a paced state
//! and a paced machine are made of, the conditions they are given, what an idle
//! step reads once and what is refused.

use super::{Machine, compiled, edit, machine, made, position};
use crate::support::{Fixture, Made, Outcome};
use compiler::{Input, Reason};
use visual::authoring::Code;
use visual::graph::{DataType, Float, Literal};
use visual::semantic::{
    AnimationCondition, AnimationEdit, Comparison, ParameterValue, PartId, TransitionDraft,
};

fn classes(fixture: &Fixture) -> Made<String> {
    let generated = compiled(fixture)?;
    let mut files = generated.files.into_iter();
    let found = files.find(|file| file.path == "src/classes.rs");
    Ok(found.ok_or("no classes.rs")?.text)
}

/// The float variable `name` of the class and its number parameter.
fn number(fixture: &mut Fixture, held: &Machine, name: &str) -> Made<PartId> {
    let start = Float::new(1.0).ok_or("not finite")?;
    fixture.member(held.class, name, DataType::Float, Literal::Float(start))?;
    let what = AnimationEdit::AddParameter {
        name: name.into(),
        start: ParameterValue::Number(start),
    };
    made(fixture, held.id, what)
}

#[test]
fn speeds_are_time_scales_over_a_state_and_over_the_machine() -> Outcome {
    let mut fixture = Fixture::new(0xac)?;
    let held = machine(&mut fixture)?;
    let rate = number(&mut fixture, &held, "rate")?;
    let pace = number(&mut fixture, &held, "pace")?;
    let speed = |fixture: &mut Fixture, state, speed, parameter| {
        let speed = Float::new(speed).ok_or("not finite")?;
        let what = AnimationEdit::SetSpeed {
            state,
            speed,
            parameter,
        };
        edit(fixture, held.id, what)?;
        Made::Ok(())
    };
    speed(&mut fixture, held.walk, 2.0, None)?;
    speed(&mut fixture, held.run, 1.5, Some(rate))?;
    let plain = classes(&fixture)?;
    assert_eq!(
        plain.matches("AnimationNodeTimeScale").count(),
        2,
        "{plain}"
    );
    position(&plain, "parameters/Walk/speed/scale")?;
    position(&plain, "let speed: f64 = 2.0")?;
    position(&plain, "parameters/Run/speed/scale")?;
    position(&plain, " * f64::from_bits(")?;
    // A parameter below zero is given as it is: it plays backwards.
    assert!(!plain.contains(".max(0.0)"), "{plain}");
    assert!(!plain.contains("PlayMode::BACKWARD"), "{plain}");
    position(&plain, "parameters/conditions/moving")?;

    edit(
        &mut fixture,
        held.id,
        AnimationEdit::SetSpeedParameter(Some(pace)),
    )?;
    let paced = classes(&fixture)?;
    assert_eq!(
        paced.matches("AnimationNodeTimeScale").count(),
        3,
        "{paced}"
    );
    position(&paced, "tree.set_tree_root(&root)")?;
    position(&paced, "support::name(\"parameters/speed/scale\")")?;
    position(&paced, "parameters/states/Run/speed/scale")?;
    position(&paced, "parameters/states/conditions/moving")?;
    Ok(())
}

#[test]
fn a_speed_below_zero_is_a_play_mode_and_its_size_a_time_scale() -> Outcome {
    let mut fixture = Fixture::new(0xb0)?;
    let held = machine(&mut fixture)?;
    let rate = number(&mut fixture, &held, "rate")?;
    for (state, speed, parameter) in [(held.walk, -2.0, None), (held.run, -1.5, Some(rate))] {
        let speed = Float::new(speed).ok_or("not finite")?;
        let what = AnimationEdit::SetSpeed {
            state,
            speed,
            parameter,
        };
        edit(&mut fixture, held.id, what)?;
    }
    let text = classes(&fixture)?;
    assert_eq!(text.matches("PlayMode::BACKWARD").count(), 2, "{text}");
    position(&text, "let speed: f64 = 2.0")?;
    position(&text, " * f64::from_bits(4609434218613702656))")?;
    assert!(!text.contains("-2.0") && !text.contains("-1.5"), "{text}");
    Ok(())
}

#[test]
fn a_transition_that_waits_for_several_things_has_a_condition_of_its_own() -> Outcome {
    let mut fixture = Fixture::new(0xad)?;
    let held = machine(&mut fixture)?;
    let rate = number(&mut fixture, &held, "rate")?;
    let off = Literal::Boolean(false);
    fixture.member(held.class, "down", DataType::Boolean, off)?;
    let what = AnimationEdit::AddParameter {
        name: "down".into(),
        start: ParameterValue::Flag(false),
    };
    let down = made(&mut fixture, held.id, what)?;
    let fast = AnimationCondition::Compare {
        parameter: rate,
        comparison: Comparison::Greater,
        against: Float::ZERO,
    };
    let draft = TransitionDraft {
        from: held.run,
        to: held.walk,
        fade: Float::ZERO,
        priority: 0,
        when: vec![
            fast,
            AnimationCondition::Not(down),
            AnimationCondition::AtEnd,
        ],
    };
    let joined = made(&mut fixture, held.id, AnimationEdit::AddTransition(draft))?;
    let text = classes(&fixture)?;
    let name = ["when-", &joined.0.to_string()].concat();
    position(&text, &["set_advance_condition(\"", &name, "\")"].concat())?;
    position(&text, &["parameters/conditions/", &name].concat())?;
    position(&text, " > 0.0_f64 && !held.")?;
    // It also waits for the end, so it goes after those that do not.
    assert_eq!(text.matches("set_priority(256)").count(), 2, "{text}");
    Ok(())
}

#[test]
fn an_idle_step_reads_each_advance_once() -> Outcome {
    let mut fixture = Fixture::new(0xae)?;
    let held = machine(&mut fixture)?;
    let plain = classes(&fixture)?;
    assert!(!plain.contains("mixer_applied"), "{plain}");
    let what = AnimationEdit::AddNotify {
        part: held.walk,
        clip: "walk".into(),
        name: "stepped".into(),
    };
    edit(&mut fixture, held.id, what)?;
    fixture.signal(held.class, "stepped", Vec::new())?;
    let text = classes(&fixture)?;
    position(&text, "tree.connect(\"mixer_applied\"")?;
    let read = position(
        &text,
        "let advanced = tree.get_meta(&applied).booleanize();",
    )?;
    assert!(position(&text, "if advanced {")? > read, "{text}");
    Ok(())
}

#[test]
fn a_speed_parameter_that_is_gone_is_refused() -> Outcome {
    let mut fixture = Fixture::new(0xaf)?;
    let held = machine(&mut fixture)?;
    let pace = number(&mut fixture, &held, "pace")?;
    edit(
        &mut fixture,
        held.id,
        AnimationEdit::SetSpeedParameter(Some(pace)),
    )?;
    edit(&mut fixture, held.id, AnimationEdit::RemoveParameter(pace))?;
    // What names it is a finding, so nothing is built of the document.
    let Err(told) = Input::capture(&fixture.authoring, |_| None) else {
        return Err("it was accepted".into());
    };
    let found = told.all().first().map(|held| &held.reason);
    assert!(
        matches!(
            found,
            Some(Reason::Finding(Code::MissingAnimationParameter))
        ),
        "{told}"
    );
    Ok(())
}
