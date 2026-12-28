//! A state machine of animations authored from its panel.

use super::super::{
    MachineChosen, MachineMsg, MachinePick, MachineTry, MachineTyped, Msg, machine_issues,
};
use crate::studio::declare::{Act, NewSymbol};
use crate::studio::{DockTab, Message, Studio};
use visual::graph::{Float, GraphError, SymbolId};
use visual::semantic::{
    Animation, AnimationCondition, AnimationMotion, BlendAxes, BlendSync, Clock, Comparison,
    LayerWeight, ParameterValue, PartId, StateAlias,
};

pub(super) fn say(studio: &mut Studio, message: MachineMsg) {
    drop(studio.update(Message::Content(Msg::Machine(message))));
}

pub(super) fn write(studio: &mut Studio, part: MachineTyped, text: &str) {
    say(studio, MachineMsg::Type(part, String::from(text)));
    say(studio, MachineMsg::Commit(part));
}

pub(super) fn held(studio: &Studio) -> Result<&Animation, GraphError> {
    let held = studio.content().and_then(|held| held.animation());
    held.ok_or(GraphError::Unresolved)
}

pub(super) fn chosen(studio: &Studio) -> Result<PartId, GraphError> {
    let chosen = studio.contents.animation.chosen(held(studio)?);
    chosen.id().ok_or(GraphError::Unresolved)
}

/// What is said at `part` in the panel.
pub(super) fn said(studio: &Studio, part: Option<PartId>) -> Result<Vec<&'static str>, GraphError> {
    let document = studio.workspace.document();
    let document = document.ok_or(GraphError::Unresolved)?;
    let issues = machine_issues(document.authoring().symbols(), held(studio)?);
    let here = issues.into_iter().filter(|issue| issue.part == part);
    Ok(here.map(|issue| issue.why).collect())
}

pub(super) fn created(studio: &mut Studio, kind: NewSymbol) -> Result<SymbolId, GraphError> {
    drop(studio.update(Message::Declare(Act::Create(kind))));
    let made = studio.declarations.selected();
    made.ok_or(GraphError::Unresolved)
}

pub(super) fn made() -> Result<Studio, GraphError> {
    let mut studio = Studio::new()?;
    studio.workspace.create()?;
    created(&mut studio, NewSymbol::Animation)?;
    // The panel opens with what is chosen.
    drop(studio.update(Message::Search(String::new())));
    Ok(studio)
}

#[test]
fn states_and_transitions_are_made_in_the_panel_and_each_gesture_is_one_step()
-> Result<(), GraphError> {
    let mut studio = made()?;
    assert_eq!(studio.dock, DockTab::Animation);
    let idle = held(&studio)?.entry;
    let chosen_now = studio.contents.animation.chosen(held(&studio)?);
    assert!(matches!(chosen_now, MachineChosen::Machine));

    // Working in the panel, the Delete key is no longer about the whole machine.
    let id = studio.declarations.selected();
    let id = id.ok_or(GraphError::Unresolved)?;
    drop(studio.update(Message::Declare(Act::Select(id))));
    say(&mut studio, MachineMsg::Open(Some(idle)));
    drop(studio.update(Message::Declare(Act::DeletePicked)));
    assert!(held(&studio).is_ok());
    assert_eq!(said(&studio, Some(idle))?, ["This state has no clip."]);
    write(&mut studio, MachineTyped::Clip, "idle_loop");
    assert!(said(&studio, Some(idle))?.is_empty());

    say(&mut studio, MachineMsg::AddState);
    let run = chosen(&studio)?;
    write(&mut studio, MachineTyped::StateName, "Run");
    write(&mut studio, MachineTyped::Clip, "run");
    say(&mut studio, MachineMsg::Open(Some(idle)));
    say(&mut studio, MachineMsg::AddTransition);
    let go = chosen(&studio)?;
    let first = held(&studio)?.transition(go).cloned();
    let first = first.ok_or(GraphError::Unresolved)?;
    assert_eq!((first.from, first.to), (idle, run));
    assert_eq!(first.when, [AnimationCondition::AtEnd]);
    write(&mut studio, MachineTyped::Fade, "0.5");
    write(&mut studio, MachineTyped::Priority, "3");
    say(&mut studio, MachineMsg::From(run));
    say(&mut studio, MachineMsg::To(idle));
    // The two ends cannot be the same state.
    assert!(studio.declarations.error.is_some());
    let now = held(&studio)?.transition(go).cloned();
    let now = now.ok_or(GraphError::Unresolved)?;
    assert_eq!((now.from, now.to), (idle, run));
    assert_eq!((now.fade.get(), now.priority), (0.5, 3));

    // What is not a priority stays typed, with why, and nothing changes.
    write(&mut studio, MachineTyped::Priority, "-1");
    assert!(studio.declarations.error.is_some());
    let typed = Some((MachineTyped::Priority, String::from("-1")));
    assert_eq!(studio.contents.animation.typed, typed);

    say(&mut studio, MachineMsg::Open(Some(run)));
    say(&mut studio, MachineMsg::Entry);
    assert_eq!(held(&studio)?.entry, run);
    say(&mut studio, MachineMsg::Open(Some(idle)));
    say(&mut studio, MachineMsg::Delete);
    assert!(held(&studio)?.state(idle).is_none());
    assert_eq!(chosen(&studio)?, run);
    assert_eq!(
        said(&studio, Some(go))?,
        ["It leads from a state that is gone."]
    );
    drop(studio.update(Message::Undo));
    assert!(held(&studio)?.state(idle).is_some());
    drop(studio.update(Message::Redo));
    assert!(held(&studio)?.state(idle).is_none());

    say(&mut studio, MachineMsg::Open(Some(go)));
    say(&mut studio, MachineMsg::Delete);
    assert!(held(&studio)?.transitions.is_empty());
    drop(studio.update(Message::Undo));
    assert_eq!(held(&studio)?.transitions.len(), 1);
    Ok(())
}

#[test]
fn the_step_that_moves_a_machine_is_chosen_in_the_panel() -> Result<(), GraphError> {
    let mut studio = made()?;
    assert_eq!(held(&studio)?.clock, Clock::Idle);
    say(&mut studio, MachineMsg::Clock(Clock::Physics));
    assert_eq!(held(&studio)?.clock, Clock::Physics);
    drop(studio.update(Message::Undo));
    assert_eq!(held(&studio)?.clock, Clock::Idle);
    Ok(())
}

#[test]
fn blend_spaces_layers_and_root_motion_are_authored_in_the_panel() -> Result<(), GraphError> {
    let mut studio = made()?;
    let idle = held(&studio)?.entry;
    say(&mut studio, MachineMsg::AddNumber);
    let speed = chosen(&studio)?;
    write(&mut studio, MachineTyped::ParameterName, "speed");
    write(&mut studio, MachineTyped::ParameterStart, "2");
    let start = held(&studio)?.parameter(speed).map(|held| held.start);
    let two = visual::graph::Float::new(2.0).map(ParameterValue::Number);
    assert_eq!(start, two);

    // A clip becomes the first point of a blend space over the number.
    say(&mut studio, MachineMsg::Open(Some(idle)));
    write(&mut studio, MachineTyped::Clip, "idle");
    say(&mut studio, MachineMsg::Plays(1));
    say(&mut studio, MachineMsg::AddPoint);
    write(&mut studio, MachineTyped::PointClip(1), "run");
    write(&mut studio, MachineTyped::PointX(1), "6");
    let space = |studio: &Studio, part| -> Result<_, GraphError> {
        let motion = held(studio)?.motion(part).and_then(AnimationMotion::space);
        motion.cloned().ok_or(GraphError::Unresolved)
    };
    let line = space(&studio, idle)?;
    assert_eq!(line.axes, BlendAxes::One(Some(speed)));
    let places: Vec<_> = line
        .points
        .iter()
        .map(|point| (&*point.clip, point.x.get()))
        .collect();
    assert_eq!(places, [("idle", 0.0), ("run", 6.0)]);
    assert!(said(&studio, Some(idle))?.is_empty());

    // Two axes need a second number and three points not in a line.
    say(&mut studio, MachineMsg::Plays(2));
    assert_eq!(said(&studio, Some(idle))?.len(), 2);
    say(&mut studio, MachineMsg::AddNumber);
    let side = chosen(&studio)?;
    say(&mut studio, MachineMsg::Open(Some(idle)));
    say(&mut studio, MachineMsg::Axis(1, side));
    say(&mut studio, MachineMsg::AddPoint);
    write(&mut studio, MachineTyped::PointClip(2), "walk");
    assert!(said(&studio, Some(idle))?.is_empty());
    say(&mut studio, MachineMsg::RemovePoint(2));
    assert_eq!(space(&studio, idle)?.points.len(), 2);
    drop(studio.update(Message::Undo));
    assert_eq!(space(&studio, idle)?.points.len(), 3);

    say(&mut studio, MachineMsg::AddLayer);
    let layer = chosen(&studio)?;
    assert_eq!(said(&studio, Some(layer))?, ["This layer has no clip."]);
    write(&mut studio, MachineTyped::Clip, "aim");
    write(&mut studio, MachineTyped::LayerName, "Upper");
    write(
        &mut studio,
        MachineTyped::Tracks,
        "Skeleton3D:Spine, Arm:position",
    );
    say(&mut studio, MachineMsg::Additive(true));
    write(&mut studio, MachineTyped::Weight, "2");
    assert!(studio.declarations.error.is_some());
    write(&mut studio, MachineTyped::Weight, "0.25");
    say(&mut studio, MachineMsg::Weighed(Some(side)));
    let now = held(&studio)?.layer(layer).cloned();
    let now = now.ok_or(GraphError::Unresolved)?;
    assert_eq!((&*now.name, now.additive), ("Upper", true));
    assert_eq!(now.weight, LayerWeight::Parameter(side));
    let tracks: Vec<&str> = now.tracks.iter().map(|track| &**track).collect();
    assert_eq!(tracks, ["Skeleton3D:Spine", "Arm:position"]);

    say(&mut studio, MachineMsg::Open(None));
    write(&mut studio, MachineTyped::RootPosition, "moved");
    assert!(
        said(&studio, None)?
            .contains(&"Say which track is the root motion before giving it to a variable.")
    );
    write(&mut studio, MachineTyped::RootTrack, "Skeleton3D:Root");
    assert_eq!(&*held(&studio)?.root.track, "Skeleton3D:Root");

    // A grid that snaps puts what is written on its lines, and a new point too.
    say(&mut studio, MachineMsg::Open(Some(idle)));
    write(&mut studio, MachineTyped::AxisHigh(0), "10");
    write(&mut studio, MachineTyped::AxisDivisions(0), "5");
    write(&mut studio, MachineTyped::AxisSmoothing(0), "0.2");
    say(&mut studio, MachineMsg::Snap(0, true));
    say(&mut studio, MachineMsg::Sync(BlendSync::Cyclic));
    write(&mut studio, MachineTyped::PointX(1), "7.4");
    say(&mut studio, MachineMsg::AddPoint);
    let tuned = space(&studio, idle)?;
    assert_eq!(tuned.points.get(1).map(|point| point.x.get()), Some(8.0));
    let on_line = |x: f64| (x / 2.0).fract() == 0.0;
    assert!(tuned.points.iter().all(|point| on_line(point.x.get())));
    assert_eq!(tuned.points.len(), 4);
    let axis = tuned.axis[0];
    assert_eq!((axis.divisions, axis.smoothing.get()), (5, 0.2));
    assert_eq!(tuned.sync, BlendSync::Cyclic);
    write(&mut studio, MachineTyped::AxisDivisions(0), "several");
    assert!(studio.declarations.error.is_some());
    // Another form of the same space keeps what its axes and clips were told.
    say(&mut studio, MachineMsg::Plays(1));
    let line = space(&studio, idle)?;
    assert_eq!((line.axis[0], line.sync), (axis, BlendSync::Cyclic));

    say(&mut studio, MachineMsg::Open(Some(layer)));
    say(&mut studio, MachineMsg::LayerSynced(true));
    write(&mut studio, MachineTyped::Branches, "Skeleton3D:Spine");
    let now = held(&studio)?.layer(layer).cloned();
    let now = now.ok_or(GraphError::Unresolved)?;
    let branches: Vec<&str> = now.branches.iter().map(|held| &**held).collect();
    assert_eq!((now.sync, branches), (true, vec!["Skeleton3D:Spine"]));

    // The panel is built for every new part, with each of its lists open.
    let lists = [
        (Some(idle), MachinePick::Plays),
        (Some(idle), MachinePick::Axis(1)),
        (Some(idle), MachinePick::Sync),
        (Some(layer), MachinePick::Weighed),
        (Some(side), MachinePick::NewParameter),
    ];
    for (part, list) in lists {
        say(&mut studio, MachineMsg::Open(part));
        say(&mut studio, MachineMsg::Pick(list));
        drop(studio.view());
    }
    say(&mut studio, MachineMsg::Open(Some(layer)));
    say(&mut studio, MachineMsg::Delete);
    assert!(held(&studio)?.layers.is_empty());
    Ok(())
}

#[test]
fn notifies_and_curves_are_keyed_in_the_panel() -> Result<(), GraphError> {
    let mut studio = made()?;
    let idle = held(&studio)?.entry;
    say(&mut studio, MachineMsg::Open(Some(idle)));
    write(&mut studio, MachineTyped::Clip, "idle");
    say(&mut studio, MachineMsg::AddNotify);
    say(&mut studio, MachineMsg::AddCurve);
    let now = held(&studio)?;
    let notify = now.notifies.first().ok_or(GraphError::Unresolved)?.id;
    let curve = now.curves.first().ok_or(GraphError::Unresolved)?.id;
    write(&mut studio, MachineTyped::MarkName(notify), "step");
    write(&mut studio, MachineTyped::NotifyTime(notify), "0.5");
    write(&mut studio, MachineTyped::MarkName(curve), "glow");
    write(&mut studio, MachineTyped::CurveKeys(curve), "0.5");
    assert!(studio.declarations.error.is_some());
    write(&mut studio, MachineTyped::CurveKeys(curve), "0:1, 0.5:-2");
    let shown = |studio: &Studio, part| -> Result<String, GraphError> {
        Ok(studio.contents.animation.text(part, held(studio)?))
    };
    assert_eq!(shown(&studio, MachineTyped::MarkName(notify))?, "step");
    assert_eq!(shown(&studio, MachineTyped::NotifyTime(notify))?, "0.5");
    assert_eq!(
        shown(&studio, MachineTyped::CurveKeys(curve))?,
        "0:1, 0.5:-2"
    );
    say(&mut studio, MachineMsg::Pick(MachinePick::MarkClip(notify)));
    drop(studio.view());

    // Renaming the clip takes them along.
    write(&mut studio, MachineTyped::Clip, "stride");
    let clips = held(&studio)?.notifies.first().map(|held| &*held.clip);
    assert_eq!(clips, Some("stride"));
    assert!(said(&studio, Some(idle))?.is_empty());
    say(&mut studio, MachineMsg::RemoveMark(notify));
    say(&mut studio, MachineMsg::RemoveMark(curve));
    let now = held(&studio)?;
    assert!(now.notifies.is_empty() && now.curves.is_empty());
    drop(studio.update(Message::Undo));
    assert_eq!(held(&studio)?.curves.len(), 1);
    Ok(())
}

#[test]
fn an_alias_and_a_comparison_are_authored_and_the_preview_steps_by_them() -> Result<(), GraphError>
{
    let mut studio = made()?;
    let idle = held(&studio)?.entry;
    write(&mut studio, MachineTyped::Player, "Player");
    say(&mut studio, MachineMsg::Open(Some(idle)));
    write(&mut studio, MachineTyped::Clip, "idle");
    say(&mut studio, MachineMsg::AddState);
    let run = chosen(&studio)?;
    write(&mut studio, MachineTyped::Clip, "run");
    say(&mut studio, MachineMsg::AddAlias);
    let alias = chosen(&studio)?;
    say(&mut studio, MachineMsg::Stands(Some(run)));
    let stood = |studio: &Studio| -> Result<Option<StateAlias>, GraphError> {
        let state = held(studio)?.state(alias);
        Ok(state.and_then(|held| held.motion.alias()).cloned())
    };
    assert_eq!(stood(&studio)?, Some(StateAlias::Of(vec![run])));
    say(&mut studio, MachineMsg::Stands(None));
    assert_eq!(stood(&studio)?, Some(StateAlias::Every));
    say(&mut studio, MachineMsg::Stands(Some(idle)));
    assert_eq!(stood(&studio)?, Some(StateAlias::Of(vec![run])));

    say(&mut studio, MachineMsg::AddNumber);
    let speed = chosen(&studio)?;
    say(&mut studio, MachineMsg::Open(Some(idle)));
    say(&mut studio, MachineMsg::AddTransition);
    let go = chosen(&studio)?;
    let compare = |comparison| AnimationCondition::Compare {
        parameter: speed,
        comparison,
        against: Float::ZERO,
    };
    say(
        &mut studio,
        MachineMsg::Condition(0, compare(Comparison::Less)),
    );
    say(&mut studio, MachineMsg::Comparison(0, Comparison::Greater));
    write(&mut studio, MachineTyped::Against(0), "0.5");
    let machine = held(&studio)?;
    let waits = machine.transition(go).map(|held| held.when.as_slice());
    let said_of = waits.map(|held| super::super::machine_when(machine, held));
    assert_eq!(said_of, Some(String::from("number > 0.5")));
    say(&mut studio, MachineMsg::Open(Some(alias)));
    say(&mut studio, MachineMsg::AddTransition);
    let back = chosen(&studio)?;
    let ends = held(&studio)?
        .transition(back)
        .map(|held| (held.from, held.to));
    assert_eq!(ends, Some((alias, idle)), "the state it does not stand for");
    say(
        &mut studio,
        MachineMsg::Condition(0, compare(Comparison::AtMost)),
    );
    assert!(said(&studio, Some(back))?.is_empty());

    let active = |studio: &Studio| -> Result<PartId, GraphError> {
        let preview = studio.machine_preview().ok_or(GraphError::Unresolved)?;
        Ok(preview.active(held(studio)?))
    };
    let taken = |studio: &Studio| studio.machine_preview().and_then(|held| held.taken);
    let step = MachineMsg::Try(MachineTry::Step);
    say(&mut studio, MachineMsg::Try(MachineTry::Toggle));
    assert_eq!(active(&studio)?, idle);
    say(&mut studio, step.clone());
    assert_eq!((active(&studio)?, taken(&studio)), (idle, Some(None)));
    write(&mut studio, MachineTyped::TryValue(speed), "1");
    say(&mut studio, step.clone());
    assert_eq!((active(&studio)?, taken(&studio)), (run, Some(Some(go))));
    write(&mut studio, MachineTyped::TryValue(speed), "0");
    say(&mut studio, step.clone());
    assert_eq!((active(&studio)?, taken(&studio)), (idle, Some(Some(back))));
    // The panel is built with the preview open over each kind of part.
    for (part, list) in [
        (alias, MachinePick::From),
        (go, MachinePick::Condition(0)),
        (back, MachinePick::Comparison(0)),
    ] {
        say(&mut studio, MachineMsg::Open(Some(part)));
        say(&mut studio, MachineMsg::Pick(list));
        drop(studio.view());
    }
    say(&mut studio, MachineMsg::Try(MachineTry::Toggle));
    assert!(studio.machine_preview().is_none());
    Ok(())
}
