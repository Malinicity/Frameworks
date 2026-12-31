//! Animation state machines: edits as history steps, the winner rule,
//! references and persistence.

use super::support::{Fixture, Made, Outcome};
use visual::authoring::{Code, Refactor};
use visual::document::{decode, encode};
use visual::graph::{Float, SymbolId};
use visual::semantic::{
    Animation, AnimationCondition, AnimationEdit, AnimationError, AnimationFault, AnimationMotion,
    BlendAxes, BlendAxis, BlendPoint, BlendSpace, BlendSync, Comparison, LayerWeight,
    ParameterValue, PartId, RootMotion, StateAlias, TransitionDraft,
};

fn machine(fixture: &Fixture, id: SymbolId) -> Made<Animation> {
    let held = fixture.authoring.symbols().content(id);
    let held = held.and_then(|held| held.animation());
    Ok(held.ok_or("no animation")?.clone())
}

fn edit(fixture: &mut Fixture, id: SymbolId, edit: AnimationEdit) -> Made<Option<PartId>> {
    let outcome = fixture.plan_commit(&Refactor::EditAnimation { id, edit })?;
    Ok(outcome.part)
}

fn made(fixture: &mut Fixture, id: SymbolId, what: AnimationEdit) -> Made<PartId> {
    Ok(edit(fixture, id, what)?.ok_or("nothing was added")?)
}

fn state(fixture: &mut Fixture, id: SymbolId, name: &str) -> Made<PartId> {
    let what = AnimationEdit::AddState {
        name: name.into(),
        clip: name.to_lowercase().into(),
    };
    made(fixture, id, what)
}

fn refused(fixture: &Fixture, id: SymbolId, edit: AnimationEdit) -> Option<&'static str> {
    let planned = fixture
        .authoring
        .plan(&Refactor::EditAnimation { id, edit });
    planned.err().map(|error| error.message())
}

fn draft(
    from: PartId,
    to: PartId,
    priority: u8,
    condition: AnimationCondition,
) -> Made<TransitionDraft> {
    Ok(TransitionDraft {
        from,
        to,
        fade: Float::new(0.25).ok_or("not finite")?,
        priority,
        when: vec![condition],
    })
}

fn written(fixture: &Fixture) -> Made<String> {
    let data = fixture.snapshot()?;
    let text = encode(&data).map_err(|error| error.problem.message())?;
    let back = decode(&text).map_err(|error| error.problem.message())?;
    assert_eq!(back, data);
    let again = encode(&back).map_err(|error| error.problem.message())?;
    assert_eq!(again, text, "a repeat serialization is byte for byte");
    Ok(text)
}

struct Walker {
    id: SymbolId,
    idle: PartId,
    walk: PartId,
    run: PartId,
    moving: PartId,
}

fn walker(fixture: &mut Fixture) -> Made<Walker> {
    let id = fixture.declare(&Refactor::CreateAnimation)?;
    let idle = machine(fixture, id)?.entry;
    let clip = AnimationEdit::SetClip {
        state: idle,
        clip: "idle".into(),
    };
    edit(fixture, id, clip)?;
    let walk = state(fixture, id, "Walk")?;
    let run = state(fixture, id, "Run")?;
    let parameter = AnimationEdit::AddParameter {
        name: "moving".into(),
        start: ParameterValue::Flag(false),
    };
    let moving = made(fixture, id, parameter)?;
    Ok(Walker {
        id,
        idle,
        walk,
        run,
        moving,
    })
}

#[test]
fn every_edit_of_a_machine_is_one_step_of_history() -> Outcome {
    let mut fixture = Fixture::new()?;
    let held = walker(&mut fixture)?;
    let id = held.id;
    let asks = AnimationCondition::Parameter(held.moving);
    let what = AnimationEdit::AddTransition(draft(held.idle, held.walk, 1, asks)?);
    let transition = made(&mut fixture, id, what)?;
    let before = machine(&fixture, id)?;

    let changed = draft(held.idle, held.run, 0, AnimationCondition::AtEnd)?;
    let what = AnimationEdit::SetTransition {
        transition,
        draft: changed,
    };
    edit(&mut fixture, id, what)?;
    let after = machine(&fixture, id)?;
    assert_eq!(after.transition(transition).map(|t| t.to), Some(held.run));
    fixture.undo()?;
    assert_eq!(machine(&fixture, id)?, before);
    fixture.redo()?;
    assert_eq!(machine(&fixture, id)?, after);

    edit(
        &mut fixture,
        id,
        AnimationEdit::RemoveTransition(transition),
    )?;
    assert!(machine(&fixture, id)?.transitions.is_empty());
    let rename = AnimationEdit::RenameState {
        state: held.walk,
        name: "Stroll".into(),
    };
    edit(&mut fixture, id, rename)?;
    edit(&mut fixture, id, AnimationEdit::SetEntry(held.walk))?;
    let now = machine(&fixture, id)?;
    assert_eq!(now.entry, held.walk);
    assert_eq!(now.state(held.walk).map(|s| &*s.name), Some("Stroll"));
    Ok(())
}

#[test]
fn an_optional_state_is_written_in_schema_27() -> Outcome {
    let mut fixture = Fixture::new()?;
    let held = walker(&mut fixture)?;
    let optional = |state| AnimationEdit::SetOptional {
        state,
        optional: true,
    };
    assert!(refused(&fixture, held.id, optional(held.idle)).is_some());
    edit(&mut fixture, held.id, optional(held.run))?;
    let text = written(&fixture)?;
    assert!(text.starts_with("frameworks-document 27"), "{text}");
    assert!(
        text.contains(&["optional ", &held.run.0.to_string()].concat()),
        "{text}"
    );
    Ok(())
}

#[test]
fn an_edit_that_would_leave_it_wrong_is_refused() -> Outcome {
    let mut fixture = Fixture::new()?;
    let held = walker(&mut fixture)?;
    let id = held.id;
    let gone = PartId(999);
    let ends = AnimationCondition::AtEnd;
    let mut slow = draft(held.idle, held.walk, 0, ends)?;
    slow.fade = Float::new(61.0).ok_or("not finite")?;
    let cases = [
        (AnimationEdit::DeleteState(held.idle), AnimationError::Entry),
        (AnimationEdit::DeleteState(gone), AnimationError::Missing),
        (AnimationEdit::SetEntry(gone), AnimationError::Missing),
        (
            AnimationEdit::AddState {
                name: "Walk".into(),
                clip: "x".into(),
            },
            AnimationError::RepeatedName,
        ),
        (
            AnimationEdit::AddParameter {
                name: "moving".into(),
                start: ParameterValue::Flag(true),
            },
            AnimationError::RepeatedName,
        ),
        (
            AnimationEdit::AddParameter {
                name: "is moving".into(),
                start: ParameterValue::Flag(true),
            },
            AnimationError::Name,
        ),
        (
            AnimationEdit::AddTransition(draft(held.idle, gone, 0, ends)?),
            AnimationError::Missing,
        ),
        (
            AnimationEdit::AddTransition(draft(
                held.idle,
                held.walk,
                0,
                AnimationCondition::Parameter(held.walk),
            )?),
            AnimationError::Missing,
        ),
        (
            AnimationEdit::AddTransition(draft(held.idle, held.idle, 0, ends)?),
            AnimationError::Transition,
        ),
        (
            AnimationEdit::AddTransition(slow),
            AnimationError::Transition,
        ),
    ];
    for (what, why) in cases {
        let said = refused(&fixture, id, what.clone());
        assert_eq!(said, Some(why.message()), "{what:?}");
    }
    Ok(())
}

#[test]
fn one_transition_wins_and_always_the_same_one() -> Outcome {
    let mut fixture = Fixture::new()?;
    let held = walker(&mut fixture)?;
    let id = held.id;
    let asks = AnimationCondition::Parameter(held.moving);
    let ends = AnimationCondition::AtEnd;
    let mut add = |to, priority, condition| {
        let what = AnimationEdit::AddTransition(draft(held.idle, to, priority, condition)?);
        made(&mut fixture, id, what)
    };
    let late = add(held.walk, 2, asks)?;
    let first = add(held.run, 1, asks)?;
    let tied = add(held.walk, 1, asks)?;
    let ended = add(held.walk, 0, ends)?;
    let now = machine(&fixture, id)?;
    let winner = |moving: bool, done: bool| {
        let flag = |parameter| Some(ParameterValue::Flag(parameter == held.moving && moving));
        let won = now.winner(held.idle, flag, done);
        won.map(|transition| transition.id)
    };
    assert_eq!(winner(false, false), None);
    assert_eq!(
        winner(true, false),
        Some(first),
        "lowest number, then oldest"
    );
    assert_eq!(
        winner(true, true),
        Some(first),
        "a parameter is heard before the end of the clip, whatever the numbers"
    );
    assert_eq!(winner(false, true), Some(ended));
    assert!(first < tied && late < first);
    let all = |_| Some(ParameterValue::Flag(true));
    assert_eq!(now.winner(held.walk, all, true), None);
    Ok(())
}

#[test]
fn what_names_something_gone_is_told_and_kept() -> Outcome {
    let mut fixture = Fixture::new()?;
    let held = walker(&mut fixture)?;
    let id = held.id;
    let asks = AnimationCondition::Parameter(held.moving);
    let what = AnimationEdit::AddTransition(draft(held.idle, held.walk, 0, asks)?);
    let transition = made(&mut fixture, id, what)?;
    let what = AnimationEdit::AddTransition(draft(held.walk, held.idle, 0, asks)?);
    let back = made(&mut fixture, id, what)?;
    assert!(machine(&fixture, id)?.faults().is_empty());

    edit(&mut fixture, id, AnimationEdit::DeleteState(held.walk))?;
    edit(
        &mut fixture,
        id,
        AnimationEdit::RemoveParameter(held.moving),
    )?;
    let now = machine(&fixture, id)?;
    assert_eq!(now.transitions.len(), 2, "nothing is dropped unsaid");
    assert_eq!(
        now.faults(),
        [
            AnimationFault::Target(transition),
            AnimationFault::Parameter(transition),
            AnimationFault::Source(back),
            AnimationFault::Parameter(back),
        ]
    );
    let all = |_| Some(ParameterValue::Flag(true));
    assert_eq!(now.winner(held.idle, all, true), None);
    let found = fixture.authoring.diagnostics();
    for code in [Code::MissingAnimationState, Code::MissingAnimationParameter] {
        assert!(
            found
                .iter()
                .any(|held| held.code == code && held.symbol == Some(id)),
            "{code:?}"
        );
    }
    written(&fixture)?;

    // What was removed leaves its identity spent.
    let fresh = state(&mut fixture, id, "Jump")?;
    assert!(fresh > back);

    // A dangling end does not keep the rest of its transition from being changed.
    let kept = draft(held.idle, held.walk, 7, asks)?;
    let what = AnimationEdit::SetTransition {
        transition,
        draft: kept,
    };
    edit(&mut fixture, id, what)?;
    Ok(())
}

#[test]
fn a_state_without_a_clip_is_told() -> Outcome {
    let mut fixture = Fixture::new()?;
    let id = fixture.declare(&Refactor::CreateAnimation)?;
    let now = machine(&fixture, id)?;
    assert_eq!(now.faults(), [AnimationFault::Clip(now.entry)]);
    let found = fixture.authoring.diagnostics();
    assert!(found.iter().any(|held| held.code == Code::MissingClip));
    Ok(())
}

#[test]
fn a_machine_names_its_class_and_player_and_keeps_them() -> Outcome {
    let mut fixture = Fixture::new()?;
    let held = walker(&mut fixture)?;
    let class = fixture.declare(&Refactor::CreateClass)?;
    let bind = |class, player: &str| AnimationEdit::Bind {
        class,
        player: player.into(),
    };
    let before = machine(&fixture, held.id)?;
    edit(&mut fixture, held.id, bind(Some(class), "Model/Player"))?;
    let after = machine(&fixture, held.id)?;
    assert_eq!(after.class, Some(class));
    assert_eq!(&*after.player, "Model/Player");
    fixture.undo()?;
    assert_eq!(machine(&fixture, held.id)?, before);
    fixture.redo()?;

    let text = written(&fixture)?;
    assert!(text.contains("\nplayer \"Model/Player\"\n"), "{text}");
    let twice = "\nplayer \"Model/Player\"\nplayer \"Other\"\n";
    let twice = text.replacen("\nplayer \"Model/Player\"\n", twice, 1);
    assert!(decode(&twice).is_err(), "a player said twice");

    // What names no class is refused, and so is a path that is not one line.
    let gone = bind(Some(held.id), "Player");
    assert!(refused(&fixture, held.id, gone).is_some());
    let broken = bind(Some(class), "a\nb");
    let said = refused(&fixture, held.id, broken);
    assert_eq!(said, Some(AnimationError::Player.message()));
    let users = fixture.authoring.references(class);
    assert!(
        users.len() > 1,
        "the machine is a user of its class: {users:?}"
    );
    Ok(())
}

fn point(clip: &str, x: f64, y: f64) -> Made<BlendPoint> {
    Ok(BlendPoint {
        clip: clip.into(),
        x: Float::new(x).ok_or("not finite")?,
        y: Float::new(y).ok_or("not finite")?,
        bound: [None; 2],
    })
}

#[test]
fn a_blend_point_may_take_its_place_from_a_number_parameter() -> Outcome {
    let mut fixture = Fixture::new()?;
    let held = walker(&mut fixture)?;
    let id = held.id;
    let speed = number(&mut fixture, id, "speed")?;
    let run = number(&mut fixture, id, "run_speed")?;
    let space = |bound: PartId| -> Made<AnimationMotion> {
        let mut fast = point("run", 3.75, 0.0)?;
        fast.bound = [Some(bound), None];
        Ok(AnimationMotion::Space(BlendSpace::new(
            BlendAxes::One(Some(speed)),
            Vec::from([point("walk", 0.0, 0.0)?, fast]),
        )))
    };
    let what = AnimationEdit::SetMotion {
        part: held.walk,
        motion: space(PartId(9999))?,
    };
    assert!(edit(&mut fixture, id, what).is_err(), "no such parameter");
    let what = AnimationEdit::SetMotion {
        part: held.walk,
        motion: space(run)?,
    };
    edit(&mut fixture, id, what)?;
    let text = written(&fixture)?;
    let record = [
        "\nbound ",
        &held.walk.0.to_string(),
        " 1 ",
        &run.0.to_string(),
        " 0\n",
    ];
    assert!(text.contains(&record.concat()), "{text}");
    edit(&mut fixture, id, AnimationEdit::RemoveParameter(run))?;
    assert!(
        machine(&fixture, id)?
            .faults()
            .contains(&AnimationFault::Parameter(held.walk))
    );
    Ok(())
}

fn number(fixture: &mut Fixture, id: SymbolId, name: &str) -> Made<PartId> {
    let what = AnimationEdit::AddParameter {
        name: name.into(),
        start: ParameterValue::Number(Float::ZERO),
    };
    made(fixture, id, what)
}

#[test]
fn blend_spaces_layers_and_root_motion_are_kept_checked_and_written() -> Outcome {
    let mut fixture = Fixture::new()?;
    let held = walker(&mut fixture)?;
    let id = held.id;
    let speed = number(&mut fixture, id, "speed")?;
    let side = number(&mut fixture, id, "side")?;
    let line = AnimationMotion::Space(BlendSpace::new(
        BlendAxes::One(Some(speed)),
        Vec::from([point("walk", 0.0, 0.0)?, point("run", 5.0, 0.0)?]),
    ));
    let what = AnimationEdit::SetMotion {
        part: held.walk,
        motion: line,
    };
    edit(&mut fixture, id, what)?;
    let what = AnimationEdit::AddLayer {
        name: "Upper".into(),
    };
    let layer = made(&mut fixture, id, what)?;
    // A new layer lacks a clip and says so.
    assert!(
        machine(&fixture, id)?
            .faults()
            .contains(&AnimationFault::Clip(layer))
    );
    let plane = |points| {
        AnimationMotion::Space(BlendSpace::new(
            BlendAxes::Two([Some(speed), Some(side)]),
            points,
        ))
    };
    let in_line = Vec::from([
        point("a", 0.0, 0.0)?,
        point("b", 1.0, 1.0)?,
        point("c", 2.0, 2.0)?,
    ]);
    let what = AnimationEdit::SetMotion {
        part: layer,
        motion: plane(in_line),
    };
    edit(&mut fixture, id, what)?;
    assert!(
        machine(&fixture, id)?
            .faults()
            .contains(&AnimationFault::Clip(layer))
    );
    let corners = Vec::from([
        point("a", 0.0, 0.0)?,
        point("b", 1.0, 0.0)?,
        point("c", 0.0, 1.0)?,
    ]);
    let what = AnimationEdit::SetMotion {
        part: layer,
        motion: plane(corners),
    };
    edit(&mut fixture, id, what)?;
    let weighed = |weight| AnimationEdit::SetLayer {
        layer,
        name: "Upper".into(),
        additive: true,
        weight,
        tracks: Vec::from(["Skeleton3D:Spine".into()]),
    };
    edit(&mut fixture, id, weighed(LayerWeight::Parameter(side)))?;
    let root = RootMotion {
        track: "Skeleton3D:Root".into(),
        position: "moved".into(),
        rotation: "".into(),
    };
    edit(&mut fixture, id, AnimationEdit::SetRootMotion(root))?;
    assert!(machine(&fixture, id)?.faults().is_empty());

    let text = written(&fixture)?;
    assert!(text.starts_with("frameworks-document 16\n"), "{text}");
    let older = text.replacen("frameworks-document 16", "frameworks-document 15", 1);
    assert!(
        decode(&older).is_err(),
        "a blend space under an older header"
    );

    // A flag is no axis and no weight, and a number is not waited for.
    let shared = AnimationMotion::Space(BlendSpace::new(
        BlendAxes::One(Some(held.moving)),
        Vec::new(),
    ));
    let what = AnimationEdit::SetMotion {
        part: held.run,
        motion: shared,
    };
    assert_eq!(
        refused(&fixture, id, what),
        Some(AnimationError::Missing.message())
    );
    let flag = weighed(LayerWeight::Parameter(held.moving));
    assert_eq!(
        refused(&fixture, id, flag),
        Some(AnimationError::Missing.message())
    );
    let heavy = weighed(LayerWeight::Fixed(Float::new(2.0).ok_or("not finite")?));
    assert_eq!(
        refused(&fixture, id, heavy),
        Some(AnimationError::Layer.message())
    );
    let waits = draft(
        held.idle,
        held.walk,
        0,
        AnimationCondition::Parameter(speed),
    )?;
    assert_eq!(
        refused(&fixture, id, AnimationEdit::AddTransition(waits)),
        Some(AnimationError::Missing.message())
    );

    // What uses a removed parameter stays and says so.
    edit(&mut fixture, id, AnimationEdit::RemoveParameter(side))?;
    let now = machine(&fixture, id)?;
    assert_eq!(now.faults(), [AnimationFault::Parameter(layer)]);
    written(&fixture)?;
    edit(&mut fixture, id, AnimationEdit::RemoveLayer(layer))?;
    assert!(machine(&fixture, id)?.layers.is_empty());
    fixture.undo()?;
    assert_eq!(machine(&fixture, id)?, now);
    Ok(())
}

#[test]
fn a_machine_is_written_whole_and_only_under_its_schema() -> Outcome {
    let mut fixture = Fixture::new()?;
    let held = walker(&mut fixture)?;
    let asks = AnimationCondition::Parameter(held.moving);
    for what in [
        draft(held.idle, held.walk, 0, asks)?,
        draft(held.walk, held.run, 3, AnimationCondition::AtEnd)?,
    ] {
        edit(&mut fixture, held.id, AnimationEdit::AddTransition(what))?;
    }
    let text = written(&fixture)?;
    assert!(text.starts_with("frameworks-document 15\n"), "{text}");
    let older = text.replacen("frameworks-document 15", "frameworks-document 14", 1);
    assert!(decode(&older).is_err(), "a machine under an older header");

    let repeated = "\nparameter 4 false \"moving\"\n";
    assert!(text.contains(repeated), "{text}");
    for (from, to) in [
        (repeated, "\nparameter 1 false \"moving\"\n"),
        ("fade=0.25", "fade=NaN"),
        ("fade=0.25", "fade=-1"),
        ("entry=1", "entry=99"),
        ("\nids 6\n", "\nids 2\n"),
        ("\nids 6\n", "\n"),
    ] {
        assert!(text.contains(from), "{from}: {text}");
        assert!(decode(&text.replacen(from, to, 1)).is_err(), "{to}");
    }
    Ok(())
}

/// The walker with the number parameter `speed` and the alias `Moving`, of its
/// walk and run.
fn ruled(fixture: &mut Fixture) -> Made<(Walker, PartId, PartId)> {
    let held = walker(fixture)?;
    let start = ParameterValue::Number(Float::ZERO);
    let what = AnimationEdit::AddParameter {
        name: "speed".into(),
        start,
    };
    let speed = made(fixture, held.id, what)?;
    let what = AnimationEdit::AddAlias {
        name: "Moving".into(),
    };
    let moving = made(fixture, held.id, what)?;
    let what = AnimationEdit::SetAlias {
        state: moving,
        alias: StateAlias::Of(vec![held.walk, held.run]),
    };
    edit(fixture, held.id, what)?;
    Ok((held, speed, moving))
}

fn compares(parameter: PartId, comparison: Comparison, against: f64) -> Made<AnimationCondition> {
    Ok(AnimationCondition::Compare {
        parameter,
        comparison,
        against: Float::new(against).ok_or("not finite")?,
    })
}

#[test]
fn a_number_is_compared_and_an_alias_leads_from_each_state_it_stands_for() -> Outcome {
    let mut fixture = Fixture::new()?;
    let (held, speed, alias) = ruled(&mut fixture)?;
    let fast = compares(speed, Comparison::Greater, 0.5)?;
    let slow = compares(speed, Comparison::AtMost, 0.5)?;
    let what = AnimationEdit::AddTransition(draft(held.idle, held.walk, 0, fast)?);
    let goes = made(&mut fixture, held.id, what)?;
    let what = AnimationEdit::AddTransition(draft(alias, held.idle, 0, slow)?);
    let stops = made(&mut fixture, held.id, what)?;
    let now = machine(&fixture, held.id)?;
    assert!(now.faults().is_empty(), "{:?}", now.faults());
    let taken = |from, value: f64| {
        let given = |id| {
            let value = Float::new(value).map(ParameterValue::Number);
            value.filter(|_| id == speed)
        };
        now.winner(from, given, false).map(|held| held.id)
    };
    assert_eq!(taken(held.idle, 0.5), None);
    assert_eq!(taken(held.idle, 0.6), Some(goes));
    assert_eq!(taken(held.walk, 0.5), Some(stops));
    assert_eq!(taken(held.run, 0.0), Some(stops));
    assert_eq!(taken(held.run, 0.6), None);
    assert_eq!(taken(alias, 0.0), None, "a machine is never in an alias");

    let text = written(&fixture)?;
    assert!(text.starts_with("frameworks-document 18\n"), "{text}");
    let older = text.replacen("frameworks-document 18", "frameworks-document 17", 1);
    assert!(decode(&older).is_err(), "rules under an older header");

    // A state that is deleted is stood for no more; an alias of none says so.
    edit(&mut fixture, held.id, AnimationEdit::DeleteState(held.run))?;
    let every = AnimationEdit::SetAlias {
        state: alias,
        alias: StateAlias::Every,
    };
    let now = machine(&fixture, held.id)?;
    let stood = now.state(alias).and_then(|held| held.motion.alias());
    assert_eq!(stood, Some(&StateAlias::Of(vec![held.walk])));
    let none = AnimationEdit::SetAlias {
        state: alias,
        alias: StateAlias::Of(Vec::new()),
    };
    edit(&mut fixture, held.id, none)?;
    let now = machine(&fixture, held.id)?;
    assert_eq!(now.faults(), [AnimationFault::Nowhere(stops)]);
    written(&fixture)?;

    // The engine keeps one transition from a state to another.
    edit(&mut fixture, held.id, every)?;
    let what = AnimationEdit::AddTransition(draft(held.walk, held.idle, 1, fast)?);
    let second = made(&mut fixture, held.id, what)?;
    let now = machine(&fixture, held.id)?;
    assert_eq!(now.faults(), [AnimationFault::Repeated(second)]);
    assert!(written(&fixture)?.contains(" every\n"));
    Ok(())
}

#[test]
fn an_alias_neither_plays_nor_is_led_to_nor_started_in() -> Outcome {
    let mut fixture = Fixture::new()?;
    let (held, speed, alias) = ruled(&mut fixture)?;
    let id = held.id;
    let ends = AnimationCondition::AtEnd;
    let cases = [
        AnimationEdit::SetEntry(alias),
        AnimationEdit::AddTransition(draft(held.idle, alias, 0, ends)?),
        AnimationEdit::SetClip {
            state: alias,
            clip: "idle".into(),
        },
        AnimationEdit::SetAlias {
            state: held.walk,
            alias: StateAlias::Every,
        },
        AnimationEdit::SetAlias {
            state: alias,
            alias: StateAlias::Of(vec![alias]),
        },
        AnimationEdit::SetAlias {
            state: alias,
            alias: StateAlias::Of(vec![held.walk, held.walk]),
        },
    ];
    for what in cases {
        let said = refused(&fixture, id, what.clone());
        assert_eq!(said, Some(AnimationError::Alias.message()), "{what:?}");
    }
    let flag = compares(held.moving, Comparison::Equal, 1.0)?;
    let what = AnimationEdit::AddTransition(draft(held.idle, held.walk, 0, flag)?);
    let missing = Some(AnimationError::Missing.message());
    assert_eq!(refused(&fixture, id, what), missing, "a flag is no number");
    let number = AnimationCondition::Parameter(speed);
    let what = AnimationEdit::AddTransition(draft(held.idle, held.walk, 0, number)?);
    assert_eq!(refused(&fixture, id, what), missing, "a number is no flag");
    Ok(())
}

#[test]
fn a_space_is_gridded_smoothed_and_synced_and_a_layer_names_branches() -> Outcome {
    let mut fixture = Fixture::new()?;
    let held = walker(&mut fixture)?;
    let id = held.id;
    let speed = number(&mut fixture, id, "speed")?;
    let float = |value: f64| Float::new(value).ok_or("not finite");
    let mut space = BlendSpace::new(
        BlendAxes::One(Some(speed)),
        Vec::from([point("walk", 0.0, 0.0)?]),
    );
    let set = |space: &BlendSpace| AnimationEdit::SetMotion {
        part: held.walk,
        motion: AnimationMotion::Space(space.clone()),
    };
    edit(&mut fixture, id, set(&space))?;
    let layer = made(
        &mut fixture,
        id,
        AnimationEdit::AddLayer {
            name: "Upper".into(),
        },
    )?;

    // What is not asked for is not written, and is read as before.
    let plain = written(&fixture)?;
    for record in ["\naxis ", "\nsync ", "\nsynced ", "\nbranch "] {
        assert!(!plain.contains(record), "{plain}");
    }
    let read = machine(&fixture, id)?;
    let kept = read.state(held.walk).and_then(|state| state.motion.space());
    let kept = kept.ok_or("no space")?;
    assert_eq!((kept.axis, kept.sync), Default::default());

    let axis = BlendAxis {
        low: float(0.0)?,
        high: float(10.0)?,
        divisions: 4,
        snap: true,
        smoothing: float(0.25)?,
    };
    for (given, snapped) in [(3.4, 2.5), (3.8, 5.0), (-7.0, 0.0), (11.0, 10.0)] {
        assert_eq!(axis.snapped(float(given)?), float(snapped)?);
    }
    let free = BlendAxis {
        snap: false,
        ..axis
    };
    assert_eq!(free.snapped(float(3.4)?), float(3.4)?);

    space.axis[0] = axis;
    space.sync = BlendSync::Cyclic;
    edit(&mut fixture, id, set(&space))?;
    let tune = |sync, branch: &str| AnimationEdit::TuneLayer {
        layer,
        sync,
        branches: Vec::from([branch.into()]),
    };
    edit(&mut fixture, id, tune(true, "Skeleton3D:Spine"))?;
    let text = written(&fixture)?;
    assert!(text.starts_with("frameworks-document 19\n"), "{text}");
    for record in ["\naxis ", "\nsync ", "\nsynced ", "\nbranch "] {
        assert!(text.contains(record), "{record}: {text}");
    }

    for branch in ["Skeleton3D", ":Spine", "Skeleton3D:"] {
        assert_eq!(
            refused(&fixture, id, tune(true, branch)),
            Some(AnimationError::Layer.message()),
            "{branch}"
        );
    }
    for wrong in [
        BlendAxis {
            divisions: 0,
            ..axis
        },
        BlendAxis {
            high: float(0.0)?,
            ..axis
        },
        BlendAxis {
            smoothing: float(-1.0)?,
            ..axis
        },
    ] {
        space.axis[0] = wrong;
        assert_eq!(
            refused(&fixture, id, set(&space)),
            Some(AnimationError::Space.message())
        );
    }
    Ok(())
}

#[test]
fn speeds_and_several_conditions_are_kept_under_the_newest_schema() -> Outcome {
    let mut fixture = Fixture::new()?;
    let (held, speed, _) = ruled(&mut fixture)?;
    let id = held.id;
    let half = Float::new(0.5).ok_or("not finite")?;
    let paced = |state, speed, parameter| AnimationEdit::SetSpeed {
        state,
        speed,
        parameter,
    };
    edit(&mut fixture, id, paced(held.walk, half, None))?;
    edit(&mut fixture, id, paced(held.run, Float::ONE, Some(speed)))?;
    edit(
        &mut fixture,
        id,
        AnimationEdit::SetSpeedParameter(Some(speed)),
    )?;
    let mut waits = draft(held.idle, held.walk, 0, AnimationCondition::AtEnd)?;
    waits.when.push(AnimationCondition::Not(held.moving));
    let joined = made(
        &mut fixture,
        id,
        AnimationEdit::AddTransition(waits.clone()),
    )?;
    let text = written(&fixture)?;
    assert!(text.starts_with("frameworks-document 20\n"), "{text}");
    for record in ["\npace ", "\nspeed ", " at-end unless="] {
        assert!(text.contains(record), "{record}: {text}");
    }
    // A state is given its speed once.
    let line = text.lines().find(|line| line.starts_with("speed "));
    let line = [line.ok_or("no speed")?, "\n"].concat();
    let twice = text.replacen(&line, &line.repeat(2), 1);
    assert!(decode(&twice).is_err(), "a speed said twice");

    // A speed below zero plays backwards and is kept, a parameter of one is a
    // number, and a transition waits for one thing at least, each once.
    let below = Float::new(-1.0).ok_or("not finite")?;
    edit(&mut fixture, id, paced(held.walk, below, None))?;
    let text = written(&fixture)?;
    assert!(text.starts_with("frameworks-document 20\n"), "{text}");
    let kept = machine(&fixture, id)?;
    let walk = kept.state(held.walk).ok_or("no state")?;
    assert_eq!((walk.speed, walk.is_reversed()), (below, true));
    let flag = paced(held.walk, half, Some(held.moving));
    let told = refused(&fixture, id, flag);
    assert_eq!(told, Some(AnimationError::Missing.message()));
    for when in [
        Vec::new(),
        vec![AnimationCondition::AtEnd, AnimationCondition::AtEnd],
    ] {
        let draft = TransitionDraft {
            when,
            ..waits.clone()
        };
        let what = AnimationEdit::SetTransition {
            transition: joined,
            draft,
        };
        let told = refused(&fixture, id, what);
        assert_eq!(told, Some(AnimationError::Transition.message()));
    }

    // All it waits for has to hold.
    let model = machine(&fixture, id)?;
    let still = |_| Some(ParameterValue::Flag(false));
    let taken = model.winner(held.idle, still, true).map(|held| held.id);
    assert_eq!(taken, Some(joined));
    assert!(model.winner(held.idle, still, false).is_none());

    // What is removed stays named and is said at the part that names it.
    edit(&mut fixture, id, AnimationEdit::RemoveParameter(speed))?;
    let faults = machine(&fixture, id)?.faults();
    // The state's at its part, the whole machine's by itself.
    for fault in [AnimationFault::Parameter(held.run), AnimationFault::Pace] {
        assert!(faults.contains(&fault), "{faults:?}");
    }
    Ok(())
}
