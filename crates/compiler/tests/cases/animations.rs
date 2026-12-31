//! Animation state machines as the `AnimationTree` a class makes of itself.

use super::support::{Fixture, Made, Outcome};
use compiler::{Generated, Input, Origin, Reason, Refusal, compile};
use visual::authoring::Refactor;
use visual::catalog::{Availability, Catalog, Owner};
use visual::graph::{DataType, Float, Literal, SymbolId};
use visual::semantic::{
    AnimationCondition, AnimationEdit, AnimationMotion, BlendAxes, BlendPoint, BlendSpace,
    BlendSync, Comparison, Holding, LayerWeight, NativeSort, ParameterValue, PartId, RootMotion,
    TransitionDraft,
};

#[path = "animation_clock.rs"]
mod clock;
#[path = "animation_optional.rs"]
mod optional;
#[path = "animation_speed.rs"]
mod speed;

fn engine() -> Made<Catalog> {
    let owners = Vec::from([Owner {
        name: "Node".into(),
        sort: NativeSort::Class,
        holding: Holding::Identity,
        lineage: Vec::from(["Object".into()]),
        required: Vec::new(),
        creatable: true,
        availability: Availability::Available,
        help: "".into(),
        members: Vec::new(),
    }]);
    Ok(Catalog::new("4.8", owners, Vec::new()).ok_or("the catalog is not well formed")?)
}

fn edit(fixture: &mut Fixture, id: SymbolId, edit: AnimationEdit) -> Made<Option<PartId>> {
    let made = fixture.commit(&Refactor::EditAnimation { id, edit })?;
    Ok(made.part)
}

fn made(fixture: &mut Fixture, id: SymbolId, what: AnimationEdit) -> Made<PartId> {
    Ok(edit(fixture, id, what)?.ok_or("nothing was added")?)
}

struct Machine {
    id: SymbolId,
    class: SymbolId,
    walk: PartId,
    run: PartId,
}

fn clip(fixture: &mut Fixture, id: SymbolId, state: PartId, clip: &str) -> Outcome {
    let what = AnimationEdit::SetClip {
        state,
        clip: clip.into(),
    };
    edit(fixture, id, what)?;
    Ok(())
}

fn state(fixture: &mut Fixture, id: SymbolId, name: &str) -> Made<PartId> {
    let what = AnimationEdit::AddState {
        name: name.into(),
        clip: name.to_lowercase().into(),
    };
    made(fixture, id, what)
}

fn join(
    fixture: &mut Fixture,
    id: SymbolId,
    (from, to): (PartId, PartId),
    priority: u8,
    condition: AnimationCondition,
) -> Made<PartId> {
    let draft = TransitionDraft {
        from,
        to,
        fade: Float::new(0.25).ok_or("not finite")?,
        priority,
        when: vec![condition],
    };
    made(fixture, id, AnimationEdit::AddTransition(draft))
}

/// `Hero` with the flag `moving`, and a machine of three states bound to it.
fn machine(fixture: &mut Fixture) -> Made<Machine> {
    let class = fixture.class("Hero")?;
    fixture.member(class, "moving", DataType::Boolean, Literal::Boolean(false))?;
    let id = fixture.declare(&Refactor::CreateAnimation)?;
    let held = fixture.authoring.symbols().content(id);
    let held = held.and_then(|held| held.animation());
    let idle = held.ok_or("no animation")?.entry;
    clip(fixture, id, idle, "idle")?;
    let walk = state(fixture, id, "Walk")?;
    let run = state(fixture, id, "Run")?;
    let parameter = AnimationEdit::AddParameter {
        name: "moving".into(),
        start: ParameterValue::Flag(false),
    };
    let moving = made(fixture, id, parameter)?;
    let bound = AnimationEdit::Bind {
        class: Some(class),
        player: "Model/Player".into(),
    };
    edit(fixture, id, bound)?;
    let asks = AnimationCondition::Parameter(moving);
    join(fixture, id, (idle, walk), 1, asks)?;
    join(fixture, id, (idle, run), 1, asks)?;
    join(fixture, id, (walk, idle), 0, AnimationCondition::AtEnd)?;
    Ok(Machine {
        id,
        class,
        walk,
        run,
    })
}

fn compiled(fixture: &Fixture) -> Made<Generated> {
    let catalog = engine()?;
    let input = Input::capture(&fixture.authoring, |_| None)?;
    Ok(compile(&input.against(Some(&catalog)))?)
}

fn refused(fixture: &Fixture) -> Made<Refusal> {
    let catalog = engine()?;
    let input = Input::capture(&fixture.authoring, |_| None)?;
    let Err(told) = compile(&input.against(Some(&catalog))) else {
        return Err("it was accepted".into());
    };
    Ok(told.all().first().ok_or("nothing was said")?.clone())
}

fn position(text: &str, held: &str) -> Made<usize> {
    let found = text.find(held);
    Ok(found.ok_or_else(|| ["missing `", held, "` in:\n", text].concat())?)
}

#[test]
fn a_class_builds_the_tree_of_its_machine_with_direct_calls() -> Outcome {
    let mut fixture = Fixture::new(0xa0)?;
    machine(&mut fixture)?;
    let generated = compiled(&fixture)?;
    let classes = generated.files.iter();
    let classes = { classes }.find(|file| file.path == "src/classes.rs");
    let classes = &classes.ok_or("no classes.rs")?.text;
    for held in [
        "godot::classes::AnimationTree::new_alloc()",
        "godot::classes::AnimationNodeStateMachine::new_gd()",
        "try_get_node_as::<godot::classes::AnimationPlayer>(\"Model/Player\")",
        "has_animation(\"idle\")",
        "set_animation(\"walk\")",
        "add_transition(\"Start\", \"Idle\"",
        "set_advance_condition(\"moving\")",
        "SwitchMode::AT_END",
        "set_xfade_time(",
        "support::name(\"parameters/conditions/moving\")",
        "set_process(true)",
    ] {
        position(classes, held)?;
    }
    assert!(!classes.contains("tres"), "{classes}");
    // The engine takes the last added of those with the same priority, and the
    // model the oldest: they are added newest first.
    let older = position(classes, "add_transition(\"Idle\", \"Walk\"")?;
    let newer = position(classes, "add_transition(\"Idle\", \"Run\"")?;
    assert!(newer < older, "{classes}");
    // One that waits for the end never keeps a flag from being heard.
    position(classes, "set_priority(256)")?;
    Ok(())
}

#[test]
fn a_parameter_is_a_boolean_variable_of_the_class_by_its_name() -> Outcome {
    let mut fixture = Fixture::new(0xa1)?;
    let held = machine(&mut fixture)?;
    let parameter = AnimationEdit::AddParameter {
        name: "jumping".into(),
        start: ParameterValue::Flag(false),
    };
    let part = made(&mut fixture, held.id, parameter)?;
    let refusal = refused(&fixture)?;
    assert!(
        matches!(refusal.reason, Reason::Animation { part: at, .. } if at == part.0),
        "{refusal}"
    );
    assert_eq!(refusal.reason.id(), "FC0036");
    let at = Origin::declaration(fixture.authoring.id(), held.id);
    assert_eq!(refusal.origin, Some(at));

    // One of another type is not it.
    fixture.member(
        held.class,
        "jumping",
        DataType::Integer,
        Literal::Integer(0),
    )?;
    assert!(matches!(
        refused(&fixture)?.reason,
        Reason::Animation { .. }
    ));

    // Nor is one that starts otherwise: the start is said once.
    let mut fixture = Fixture::new(0xa2)?;
    let held = machine(&mut fixture)?;
    let parameter = AnimationEdit::AddParameter {
        name: "armed".into(),
        start: ParameterValue::Flag(true),
    };
    made(&mut fixture, held.id, parameter)?;
    fixture.member(
        held.class,
        "armed",
        DataType::Boolean,
        Literal::Boolean(false),
    )?;
    assert!(matches!(
        refused(&fixture)?.reason,
        Reason::Animation { .. }
    ));
    Ok(())
}

#[test]
fn a_number_parameter_may_be_an_integer_variable_of_the_class() -> Outcome {
    let mut fixture = Fixture::new(0xa8)?;
    let held = machine(&mut fixture)?;
    let parameter = AnimationEdit::AddParameter {
        name: "combo".into(),
        start: ParameterValue::Number(Float::ONE),
    };
    let combo = made(&mut fixture, held.id, parameter)?;
    let asks = AnimationCondition::Compare {
        parameter: combo,
        comparison: Comparison::AtLeast,
        against: Float::ONE,
    };
    join(&mut fixture, held.id, (held.walk, held.run), 1, asks)?;
    let member = fixture.member(held.class, "combo", DataType::Integer, Literal::Integer(2))?;
    // The start is said once, whatever kind of number the variable is.
    assert!(matches!(
        refused(&fixture)?.reason,
        Reason::Animation { .. }
    ));
    let value = Literal::Integer(1);
    fixture.commit(&Refactor::SetDefault { id: member, value })?;
    let generated = compiled(&fixture)?;
    let mut files = generated.files.iter();
    let classes = files.find(|file| file.path == "src/classes.rs");
    position(&classes.ok_or("no classes.rs")?.text, " as f64) >= ")?;
    Ok(())
}

#[test]
fn blend_spaces_layers_and_root_motion_are_nodes_of_the_engine_tree() -> Outcome {
    let mut fixture = Fixture::new(0xa7)?;
    let held = machine(&mut fixture)?;
    let id = held.id;
    let speed = AnimationEdit::AddParameter {
        name: "speed".into(),
        start: ParameterValue::Number(Float::ZERO),
    };
    let speed = made(&mut fixture, id, speed)?;
    let point = BlendPoint {
        clip: "walk".into(),
        x: Float::ONE,
        y: Float::ZERO,
        bound: [None; 2],
    };
    // One the instance places by its own variable.
    let own = BlendPoint {
        x: Float::ZERO,
        bound: [Some(speed), None],
        ..point.clone()
    };
    let space = AnimationMotion::Space(BlendSpace::new(
        BlendAxes::One(Some(speed)),
        Vec::from([point, own]),
    ));
    let what = AnimationEdit::SetMotion {
        part: held.walk,
        motion: space,
    };
    edit(&mut fixture, id, what)?;
    let what = AnimationEdit::AddLayer {
        name: "Upper".into(),
    };
    let layer = made(&mut fixture, id, what)?;
    let what = AnimationEdit::SetMotion {
        part: layer,
        motion: AnimationMotion::Clip("aim".into()),
    };
    edit(&mut fixture, id, what)?;
    let what = AnimationEdit::SetLayer {
        layer,
        name: "Upper".into(),
        additive: false,
        weight: LayerWeight::Parameter(speed),
        tracks: Vec::from(["Model:Spine".into()]),
    };
    edit(&mut fixture, id, what)?;
    let root = RootMotion {
        track: "Model:Root".into(),
        position: "moved".into(),
        rotation: "".into(),
    };
    edit(&mut fixture, id, AnimationEdit::SetRootMotion(root))?;

    // The number and the variable of the motion must be of their types.
    let refusal = refused(&fixture)?;
    assert!(
        matches!(refusal.reason, Reason::Animation { part, .. } if part == speed.0),
        "{refusal}"
    );
    let zero = Float::ZERO;
    fixture.member(held.class, "speed", DataType::Float, Literal::Float(zero))?;
    fixture.member(held.class, "moved", DataType::Float, Literal::Float(zero))?;
    let refusal = refused(&fixture)?;
    assert!(
        matches!(refusal.reason, Reason::Animation { part: 0, .. }),
        "{refusal}"
    );
    let root = RootMotion {
        track: "Model:Root".into(),
        ..RootMotion::default()
    };
    edit(&mut fixture, id, AnimationEdit::SetRootMotion(root))?;

    let generated = compiled(&fixture)?;
    let classes = generated.files.iter();
    let classes = { classes }.find(|file| file.path == "src/classes.rs");
    let classes = &classes.ok_or("no classes.rs")?.text;
    let weight = ["parameters/blend", &layer.0.to_string(), "/blend_amount"].concat();
    for wanted in [
        "godot::classes::AnimationNodeBlendSpace1D::new_gd()",
        // Named, so that the engine does not warn of one without.
        "add_blend_point_ex(&point, 1.0_f64 as f32).name(\"",
        "add_blend_point_ex(&point, { let held = this.bind(); ",
        "godot::classes::AnimationNodeBlendTree::new_gd()",
        "godot::classes::AnimationNodeBlend2::new_gd()",
        "set_filter_path(\"Model:Spine\", true)",
        "tree.set_tree_root(&root)",
        "set_root_motion_track(\"Model:Root\")",
        "parameters/states/conditions/moving",
        "parameters/states/Walk/blend_position",
        &weight,
        "has_animation(\"aim\")",
    ] {
        position(classes, wanted)?;
    }
    Ok(())
}

#[test]
fn a_machine_that_cannot_be_built_is_refused() -> Outcome {
    // Without a class or a player there is nothing to build it on.
    for (class, player) in [(false, "Player"), (true, "")] {
        let mut fixture = Fixture::new(0xa3)?;
        let held = machine(&mut fixture)?;
        let bound = AnimationEdit::Bind {
            class: class.then_some(held.class),
            player: player.into(),
        };
        edit(&mut fixture, held.id, bound)?;
        let refusal = refused(&fixture)?;
        assert!(
            matches!(refusal.reason, Reason::Animation { .. }),
            "{refusal}"
        );
    }

    // The engine's machine has states of its own of these names.
    let mut fixture = Fixture::new(0xa4)?;
    let held = machine(&mut fixture)?;
    let rename = AnimationEdit::RenameState {
        state: held.run,
        name: "End".into(),
    };
    edit(&mut fixture, held.id, rename)?;
    let refusal = refused(&fixture)?;
    assert!(
        matches!(refusal.reason, Reason::Animation { part, .. } if part == held.run.0),
        "{refusal}"
    );

    // A state without a clip is told by the findings, before anything is made.
    let mut fixture = Fixture::new(0xa5)?;
    let held = machine(&mut fixture)?;
    clip(&mut fixture, held.id, held.walk, "")?;
    let Err(told) = Input::capture(&fixture.authoring, |_| None) else {
        return Err("it was accepted".into());
    };
    let first = told.all().first().ok_or("nothing was said")?;
    assert!(matches!(first.reason, Reason::Finding(_)), "{first}");

    // A class builds one machine.
    let mut fixture = Fixture::new(0xa6)?;
    let held = machine(&mut fixture)?;
    let second = fixture.declare(&Refactor::CreateAnimation)?;
    let now = fixture.authoring.symbols().content(second);
    let entry = now.and_then(|held| held.animation()).ok_or("none")?.entry;
    clip(&mut fixture, second, entry, "idle")?;
    let bound = AnimationEdit::Bind {
        class: Some(held.class),
        player: "Player".into(),
    };
    edit(&mut fixture, second, bound)?;
    assert!(matches!(
        refused(&fixture)?.reason,
        Reason::Animation { .. }
    ));
    Ok(())
}

#[test]
fn a_notify_is_a_signal_and_a_curve_a_float_variable_of_the_class() -> Outcome {
    let mut fixture = Fixture::new(0xa7)?;
    let held = machine(&mut fixture)?;
    let what = AnimationEdit::AddNotify {
        part: held.walk,
        clip: "walk".into(),
        name: "stepped".into(),
    };
    edit(&mut fixture, held.id, what)?;
    let at = |refusal: &Refusal, part: PartId| matches!(refusal.reason, Reason::Animation { part: found, .. } if found == part.0);
    let refusal = refused(&fixture)?;
    assert!(at(&refusal, held.walk), "{refusal}");
    fixture.signal(held.class, "stepped", Vec::new())?;
    let generated = compiled(&fixture)?;
    let mut files = generated.files.iter();
    let classes = files.find(|file| file.path == "src/classes.rs");
    let classes = &classes.ok_or("no classes.rs")?.text;
    let asks = position(
        classes,
        "let heard = object.has_connections(&support::name(name));",
    )?;
    assert!(asks < position(classes, "emit_signal")?, "{classes}");

    let what = AnimationEdit::AddCurve {
        part: held.run,
        clip: "run".into(),
        name: "glow".into(),
    };
    edit(&mut fixture, held.id, what)?;
    // A boolean of its name is not a float.
    let refusal = refused(&fixture)?;
    assert!(at(&refusal, held.run), "{refusal}");
    fixture.member(
        held.class,
        "glow",
        DataType::Float,
        Literal::default_of(DataType::Float),
    )?;
    let generated = compiled(&fixture)?;
    let mut files = generated.files.iter();
    let classes = files.find(|file| file.path == "src/classes.rs");
    let text = &classes.ok_or("no classes.rs")?.text;
    // Each way out of the set up takes back what it put under the instance.
    let (_, setup) = text.split_once("add_child(&values);").ok_or("no values")?;
    let (setup, _) = setup.split_once("set_active(true)").ok_or("no end")?;
    let (_, shown) = setup.split_once("add_child(&tree);").ok_or("no tree")?;
    for (part, freed) in [(setup, "values.free();"), (shown, "tree.free();")] {
        let ways = part.matches("return;").count();
        assert!(ways > 0 && part.matches(freed).count() == ways, "{part}");
    }
    Ok(())
}

#[test]
fn smoothing_sync_and_branch_filters_are_calls_of_the_engine() -> Outcome {
    let mut fixture = Fixture::new(0xa9)?;
    let held = machine(&mut fixture)?;
    let id = held.id;
    let mut numbers = Vec::new();
    for name in ["speed", "side"] {
        let zero = Literal::Float(Float::ZERO);
        fixture.member(held.class, name, DataType::Float, zero)?;
        let what = AnimationEdit::AddParameter {
            name: name.into(),
            start: ParameterValue::Number(Float::ZERO),
        };
        numbers.push(made(&mut fixture, id, what)?);
    }
    let [speed, side] = numbers[..] else {
        return Err("two numbers".into());
    };
    let point = |clip: &str, x: Float, y: Float| BlendPoint {
        clip: clip.into(),
        x,
        y,
        bound: [None; 2],
    };
    let (zero, one) = (Float::ZERO, Float::ONE);
    let smoothing = Float::new(0.25).ok_or("not finite")?;
    let mut line = BlendSpace::new(
        BlendAxes::One(Some(speed)),
        Vec::from([point("walk", one, zero)]),
    );
    line.axis[0].smoothing = smoothing;
    line.sync = BlendSync::Cyclic;
    let mut plane = BlendSpace::new(
        BlendAxes::Two([Some(speed), Some(side)]),
        Vec::from([
            point("a", zero, zero),
            point("b", one, zero),
            point("c", zero, one),
        ]),
    );
    plane.axis[1].smoothing = smoothing;
    plane.sync = BlendSync::Independent;
    for (part, space) in [(held.walk, line), (held.run, plane)] {
        let motion = AnimationMotion::Space(space);
        edit(&mut fixture, id, AnimationEdit::SetMotion { part, motion })?;
    }
    let what = AnimationEdit::AddLayer {
        name: "Upper".into(),
    };
    let layer = made(&mut fixture, id, what)?;
    let motion = AnimationMotion::Clip("aim".into());
    let what = AnimationEdit::SetMotion {
        part: layer,
        motion,
    };
    edit(&mut fixture, id, what)?;
    let what = AnimationEdit::TuneLayer {
        layer,
        sync: true,
        branches: Vec::from(["Model/Skeleton3D:Spine".into()]),
    };
    edit(&mut fixture, id, what)?;

    let generated = compiled(&fixture)?;
    let mut files = generated.files.iter();
    let classes = files.find(|file| file.path == "src/classes.rs");
    let classes = &classes.ok_or("no classes.rs")?.text;
    for wanted in [
        "animation_node_blend_space_1d::SyncMode::CYCLIC_MUTABLE",
        "animation_node_blend_space_2d::SyncMode::INDEPENDENT",
        ".set_use_sync(true)",
        ".set_filter_enabled(true)",
        "try_get_node_as::<godot::classes::Skeleton3D>(\"Model/Skeleton3D\")",
        "find_bone(\"Spine\")",
        "get_bone_parent(",
        "get_process_delta_time()",
        ").exp_m1()",
    ] {
        position(classes, wanted)?;
    }
    Ok(())
}
