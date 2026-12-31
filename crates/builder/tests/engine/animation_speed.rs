//! Speeds and transitions that wait for several things, in a running game: how long each state
//! lasts at its speed, a speed of 0, a parameter below it, the speed of the whole
//! machine over layers, what a paced blend space is given and the notifies of a
//! paced state.

use super::{edit, machine, made, project, ran, switches, with_inspector};
use crate::catalog;
use crate::support::{Fixture, Made, Outcome};
use compiler::{Input, compile};
use inspectors::{HEAD, SPEEDS, WHOLE};
use visual::authoring::Refactor;
use visual::graph::{DataType, Float, Literal, SymbolId};
use visual::semantic::{
    AnimationCondition, AnimationEdit, AnimationMotion, BlendAxes, BlendPoint, BlendSpace,
    Exported, LayerWeight, ParameterValue, PartId, TransitionDraft,
};

#[path = "animation_speed_inspectors.rs"]
mod inspectors;

const FLAGS: [&str; 6] = ["quick", "slow", "still", "rated", "armed", "loaded"];
const NUMBERS: [(&str, f64); 3] = [("rate", 1.0), ("pace", 1.0), ("along", 0.0)];

fn float(value: f64) -> Made<Float> {
    Ok(Float::new(value).ok_or("not finite")?)
}

/// `Hero` with the flags, the numbers and the signal `stepped`.
fn hero(fixture: &mut Fixture) -> Made<SymbolId> {
    let class = fixture.class("Hero")?;
    let export = |fixture: &mut Fixture, name: &str, ty, start| {
        let id = fixture.member(class, name, ty, start)?;
        let export = Some(Box::new(Exported::named(name)));
        fixture.commit(&Refactor::SetExport { id, export })?;
        Made::Ok(())
    };
    for name in FLAGS {
        export(fixture, name, DataType::Boolean, Literal::Boolean(false))?;
    }
    for (name, start) in NUMBERS {
        export(
            fixture,
            name,
            DataType::Float,
            Literal::Float(float(start)?),
        )?;
    }
    fixture.signal(class, "stepped", Vec::new())?;
    Ok(class)
}

/// A machine of `Hero` that starts in `Idle`, with a parameter for each of
/// `flags` and `numbers`, in order.
fn begun(
    fixture: &mut Fixture,
    class: SymbolId,
    flags: &[&str],
    numbers: &[&str],
) -> Made<(SymbolId, PartId, Vec<PartId>)> {
    let id = fixture.declare(&Refactor::CreateAnimation)?;
    let idle = machine(fixture, id)?.entry;
    let clip = AnimationEdit::SetClip {
        state: idle,
        clip: "idle".into(),
    };
    edit(fixture, id, clip)?;
    let bound = AnimationEdit::Bind {
        class: Some(class),
        player: "Player".into(),
    };
    edit(fixture, id, bound)?;
    let mut parameters = Vec::new();
    for name in flags {
        let what = AnimationEdit::AddParameter {
            name: (*name).into(),
            start: ParameterValue::Flag(false),
        };
        parameters.push(made(fixture, id, what)?);
    }
    for name in numbers {
        let start = NUMBERS.iter().find(|held| held.0 == *name);
        let what = AnimationEdit::AddParameter {
            name: (*name).into(),
            start: ParameterValue::Number(float(start.ok_or("no number")?.1)?),
        };
        parameters.push(made(fixture, id, what)?);
    }
    Ok((id, idle, parameters))
}

fn state(fixture: &mut Fixture, id: SymbolId, name: &str, clip: &str) -> Made<PartId> {
    let what = AnimationEdit::AddState {
        name: name.into(),
        clip: clip.into(),
    };
    made(fixture, id, what)
}

fn join(
    fixture: &mut Fixture,
    id: SymbolId,
    (from, to): (PartId, PartId),
    when: Vec<AnimationCondition>,
) -> Outcome {
    let draft = TransitionDraft {
        from,
        to,
        fade: Float::ZERO,
        priority: 0,
        when,
    };
    edit(fixture, id, AnimationEdit::AddTransition(draft))?;
    Ok(())
}

fn speed(
    fixture: &mut Fixture,
    id: SymbolId,
    state: PartId,
    (speed, parameter): (f64, Option<PartId>),
) -> Outcome {
    let speed = float(speed)?;
    let what = AnimationEdit::SetSpeed {
        state,
        speed,
        parameter,
    };
    edit(fixture, id, what)?;
    Ok(())
}

/// How many frames the machine stayed in `name`, the first time.
fn stayed(taken: &[(i64, String)], name: &str) -> Made<i64> {
    let at = taken.iter().position(|(_, to)| to == name);
    let at = at.ok_or_else(|| ["never ", name].concat())?;
    let entered = taken.get(at).ok_or("no switch")?.0;
    let left = taken
        .get(at + 1)
        .ok_or_else(|| ["stuck in ", name].concat())?
        .0;
    Ok(left - entered)
}

#[test]
fn states_last_by_their_speeds_and_transitions_wait_for_everything() -> Outcome {
    let engine = catalog::catalog()?;
    let mut fixture = Fixture::new(0x3dae)?;
    let class = hero(&mut fixture)?;
    let (id, idle, parameters) = begun(&mut fixture, class, &FLAGS, &["rate"])?;
    let [quick, slow, still, rated, armed, ready, rate] = parameters[..] else {
        return Err("seven parameters".into());
    };
    let ends = AnimationCondition::AtEnd;
    let set = AnimationCondition::Parameter;
    // A clip that loops has to end through the blend tree of its state too.
    for (name, clip, paced, flag) in [
        ("Quick", "walk", (2.0, None), quick),
        ("Slow", "stroll", (0.5, None), slow),
        ("Still", "walk", (0.0, None), still),
        ("Rated", "walk", (1.0, Some(rate)), rated),
    ] {
        let held = state(&mut fixture, id, name, clip)?;
        speed(&mut fixture, id, held, paced)?;
        join(&mut fixture, id, (idle, held), vec![set(flag)])?;
        let back = if name == "Still" {
            vec![AnimationCondition::Not(flag)]
        } else {
            vec![ends]
        };
        join(&mut fixture, id, (held, idle), back)?;
        if name == "Quick" {
            let add = AnimationEdit::AddNotify {
                part: held,
                clip: "walk".into(),
                name: "stepped".into(),
            };
            let notify = made(&mut fixture, id, add)?;
            let at = AnimationEdit::SetNotify {
                notify,
                clip: "walk".into(),
                name: "stepped".into(),
                time: float(0.25)?,
            };
            edit(&mut fixture, id, at)?;
        }
    }
    let both = state(&mut fixture, id, "Both", "walk")?;
    join(&mut fixture, id, (idle, both), vec![set(armed), set(ready)])?;
    let over = vec![ends, AnimationCondition::Not(armed)];
    join(&mut fixture, id, (both, idle), over)?;
    let model = machine(&fixture, id)?;
    assert!(model.faults().is_empty(), "{:?}", model.faults());

    let input = Input::capture(&fixture.authoring, |_| None)?;
    let inspector = [HEAD, SPEEDS].concat();
    let made = with_inspector(compile(&input.against(Some(&engine)))?, &inspector)?;
    let made = project(&made, "game-project-animation-speed", "SpeedInspector")?;
    let said = ran(&made)?;
    assert!(!said.contains("ERROR"), "{said}");

    let taken = switches(&said);
    // Half a second of clip: at speed 2, at 0.5 and at 4 of its parameter.
    let quick = stayed(&taken, "Quick")?;
    assert!((14..=17).contains(&quick), "{quick}\n{said}");
    let slow = stayed(&taken, "Slow")?;
    assert!((59..=62).contains(&slow), "{slow}\n{said}");
    let rated = stayed(&taken, "Rated")?;
    assert!((7..=10).contains(&rated), "{rated}\n{said}");
    // At speed 0 its end never comes; it left when its flag was false.
    let still = stayed(&taken, "Still")?;
    assert!((59..=61).contains(&still), "{still}\n{said}");
    // One flag of two is not enough, and its end waited for the other flag.
    let entered = |name: &str| taken.iter().find(|(_, to)| to == name).map(|held| held.0);
    assert_eq!(entered("Both"), Some(281), "{said}");
    assert_eq!(stayed(&taken, "Both")?, 50, "{said}");
    // A parameter below zero is given to the tree, which plays backwards.
    assert!(said.contains("SCALE -2"), "{said}");
    assert_eq!(
        taken.last().map(|held| held.1.as_str()),
        Some("Rated"),
        "{said}"
    );
    // The notify of a paced state, told once, half way of its sixteen frames.
    assert_eq!(said.matches("TOLD ").count(), 1, "{said}");
    Ok(())
}

#[test]
fn the_speed_of_the_machine_is_over_its_states_and_layers() -> Outcome {
    let engine = catalog::catalog()?;
    let mut fixture = Fixture::new(0x3daf)?;
    let class = hero(&mut fixture)?;
    let (id, idle, parameters) = begun(&mut fixture, class, &["quick"], &["pace", "along"])?;
    let [quick, pace, along] = parameters[..] else {
        return Err("three parameters".into());
    };
    let point = |clip: &str, x: f64| {
        Made::Ok(BlendPoint {
            clip: clip.into(),
            x: float(x)?,
            y: Float::ZERO,
            bound: [None; 2],
        })
    };
    let points = vec![point("idle", 0.0)?, point("stroll", 1.0)?];
    let space = BlendSpace::new(BlendAxes::One(Some(along)), points);
    let motion = AnimationMotion::Space(space);
    edit(
        &mut fixture,
        id,
        AnimationEdit::SetMotion { part: idle, motion },
    )?;
    speed(&mut fixture, id, idle, (2.0, None))?;
    let walk = state(&mut fixture, id, "Walk", "walk")?;
    let flag = AnimationCondition::Parameter(quick);
    join(&mut fixture, id, (idle, walk), vec![flag])?;
    join(
        &mut fixture,
        id,
        (walk, idle),
        vec![AnimationCondition::AtEnd],
    )?;
    edit(
        &mut fixture,
        id,
        AnimationEdit::SetSpeedParameter(Some(pace)),
    )?;
    let add = AnimationEdit::AddLayer { name: "Aim".into() };
    let layer = made(&mut fixture, id, add)?;
    let motion = AnimationMotion::Clip("stroll".into());
    edit(
        &mut fixture,
        id,
        AnimationEdit::SetMotion {
            part: layer,
            motion,
        },
    )?;
    let weighed = AnimationEdit::SetLayer {
        layer,
        name: "Aim".into(),
        additive: false,
        weight: LayerWeight::Fixed(float(0.5)?),
        tracks: Vec::new(),
    };
    edit(&mut fixture, id, weighed)?;

    let input = Input::capture(&fixture.authoring, |_| None)?;
    let inspector = [HEAD, WHOLE].concat();
    let made = with_inspector(compile(&input.against(Some(&engine)))?, &inspector)?;
    let made = project(&made, "game-project-animation-pace", "SpeedInspector")?;
    let said = ran(&made)?;
    assert!(!said.contains("ERROR"), "{said}");
    assert!(said.contains("GIVEN 1 2 2"), "{said}");
    let taken = switches(&said);
    // Twice as fast: half a second of clip in 15 frames.
    let first = stayed(&taken, "Walk")?;
    assert!((14..=17).contains(&first), "{first}\n{said}");
    // Held still from its first frame until the machine moves again at 120.
    assert!(said.contains("FROZEN 0\n"), "{said}");
    let mut left = taken
        .iter()
        .filter(|(frame, to)| *frame > 50 && to == "Idle");
    let back = left.next().map(|(frame, _)| *frame).ok_or("stuck")?;
    assert!((148..=153).contains(&back), "{back}\n{said}");
    Ok(())
}
