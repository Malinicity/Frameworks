//! A state machine of animations authored from its panel.

use super::super::{MachineChosen, MachineMsg, MachinePick, MachineTyped, Msg, machine_issues};
use crate::studio::build::{Msg as Build, Target};
use crate::studio::declare::{Act, NewSymbol};
use crate::studio::{DockTab, Message, Studio};
use visual::graph::{DataType, GraphError, SymbolId};
use visual::semantic::{
    Animation, AnimationCondition, AnimationMotion, BlendAxes, LayerWeight, ParameterValue, PartId,
};

fn say(studio: &mut Studio, message: MachineMsg) {
    drop(studio.update(Message::Content(Msg::Machine(message))));
}

fn write(studio: &mut Studio, part: MachineTyped, text: &str) {
    say(studio, MachineMsg::Type(part, String::from(text)));
    say(studio, MachineMsg::Commit(part));
}

fn held(studio: &Studio) -> Result<&Animation, GraphError> {
    let held = studio.content().and_then(|held| held.animation());
    held.ok_or(GraphError::Unresolved)
}

fn chosen(studio: &Studio) -> Result<PartId, GraphError> {
    let chosen = studio.contents.animation.chosen(held(studio)?);
    chosen.id().ok_or(GraphError::Unresolved)
}

/// What is said at `part` in the panel.
fn said(studio: &Studio, part: Option<PartId>) -> Result<Vec<&'static str>, GraphError> {
    let document = studio.workspace.document();
    let document = document.ok_or(GraphError::Unresolved)?;
    let issues = machine_issues(document.authoring().symbols(), held(studio)?);
    let here = issues.into_iter().filter(|issue| issue.part == part);
    Ok(here.map(|issue| issue.why).collect())
}

fn created(studio: &mut Studio, kind: NewSymbol) -> Result<SymbolId, GraphError> {
    drop(studio.update(Message::Declare(Act::Create(kind))));
    let made = studio.declarations.selected();
    made.ok_or(GraphError::Unresolved)
}

fn made() -> Result<Studio, GraphError> {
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
    let first = held(&studio)?.transition(go).copied();
    let first = first.ok_or(GraphError::Unresolved)?;
    assert_eq!((first.from, first.to), (idle, run));
    assert_eq!(first.condition, AnimationCondition::AtEnd);
    write(&mut studio, MachineTyped::Fade, "0.5");
    write(&mut studio, MachineTyped::Priority, "3");
    say(&mut studio, MachineMsg::From(run));
    say(&mut studio, MachineMsg::To(idle));
    // The two ends cannot be the same state.
    assert!(studio.declarations.error.is_some());
    let now = held(&studio)?.transition(go).copied();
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

    // The panel is built for every new part, with each of its lists open.
    let lists = [
        (Some(idle), MachinePick::Plays),
        (Some(idle), MachinePick::Axis(1)),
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
fn the_parameters_are_the_boolean_variables_of_the_class_that_builds_it() -> Result<(), GraphError>
{
    let mut studio = Studio::new()?;
    studio.workspace.create()?;
    let class = created(&mut studio, NewSymbol::Class)?;
    let member = created(&mut studio, NewSymbol::ClassMember(class))?;
    drop(studio.update(Message::Declare(Act::Retype(DataType::Boolean))));
    drop(studio.update(Message::Declare(Act::Flag(true))));
    let name = studio.workspace.document();
    let name = name.and_then(|held| held.authoring().symbols().variable(member));
    let name = name.ok_or(GraphError::Unresolved)?.name.clone();

    let machine = created(&mut studio, NewSymbol::Animation)?;
    assert!(said(&studio, None)?.contains(&"Choose the class that builds the machine."),);
    say(&mut studio, MachineMsg::Pick(MachinePick::Class));
    say(&mut studio, MachineMsg::Class(Some(class)));
    assert_eq!(studio.contents.animation.picking, None);
    write(&mut studio, MachineTyped::Player, "Model/Player");
    assert!(said(&studio, None)?.is_empty());
    assert_eq!(held(&studio)?.class, Some(class));
    assert_eq!(&*held(&studio)?.player, "Model/Player");

    let flags = studio.workspace.document();
    let flags = flags.map(|held| super::super::machine_flags(held.authoring().symbols(), class));
    let flags = flags.ok_or(GraphError::Unresolved)?;
    let flag = flags.first().cloned().ok_or(GraphError::Unresolved)?;
    assert_eq!(
        (&flag.name, flag.start),
        (&name, ParameterValue::Flag(true))
    );
    say(&mut studio, MachineMsg::AddParameter(Some(flag.clone())));
    let parameter = chosen(&studio)?;
    assert!(said(&studio, Some(parameter))?.is_empty());

    say(&mut studio, MachineMsg::Starts(false));
    assert_eq!(said(&studio, Some(parameter))?.len(), 1);
    write(&mut studio, MachineTyped::ParameterName, "moving");
    assert_eq!(
        said(&studio, Some(parameter))?,
        ["The class has no boolean variable with the name of this parameter."]
    );
    say(&mut studio, MachineMsg::Variable(flag));
    assert!(said(&studio, Some(parameter))?.is_empty());

    say(&mut studio, MachineMsg::AddState);
    say(&mut studio, MachineMsg::AddTransition);
    let transition = chosen(&studio)?;
    let waits = AnimationCondition::Parameter(parameter);
    say(&mut studio, MachineMsg::Condition(waits));
    let condition = held(&studio)?.transition(transition);
    assert_eq!(condition.map(|held| held.condition), Some(waits));
    say(&mut studio, MachineMsg::Open(Some(parameter)));
    say(&mut studio, MachineMsg::Delete);
    assert_eq!(
        said(&studio, Some(transition))?,
        ["It waits for a parameter that is gone."]
    );
    say(&mut studio, MachineMsg::AddParameter(None));
    let new = held(&studio)?.parameters.last();
    assert_eq!(new.map(|held| &*held.name), Some("parameter"));

    // A line of the compiler about a part leads to it in the panel.
    let document = studio.workspace.document();
    let document = document.map(|held| held.authoring().id().number());
    let document = document.ok_or(GraphError::Unresolved)?;
    created(&mut studio, NewSymbol::Function)?;
    let target = Target::Machine {
        document,
        symbol: machine,
        part: transition.0,
    };
    drop(studio.update(Message::Build(Build::Goto(target))));
    assert_eq!(studio.declarations.selected(), Some(machine));
    assert_eq!(studio.dock, DockTab::Animation);
    assert_eq!(chosen(&studio)?, transition);

    // The panel is built for every kind of part, with each of its lists open.
    let state = held(&studio)?.entry;
    let parameter = held(&studio)?.parameters.first().map(|held| held.id);
    let lists = [
        (None, MachinePick::Class),
        (Some(state), MachinePick::NewParameter),
        (Some(transition), MachinePick::From),
        (Some(transition), MachinePick::To),
        (Some(transition), MachinePick::Condition),
        (parameter, MachinePick::Variable),
    ];
    for (part, list) in lists {
        say(&mut studio, MachineMsg::Open(part));
        say(&mut studio, MachineMsg::Pick(list));
        assert_eq!(studio.contents.animation.picking, Some(list));
        drop(studio.view());
    }
    Ok(())
}
