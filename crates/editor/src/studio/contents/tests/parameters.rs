//! The parameters of a machine and the class that builds it.

use super::super::{MachineMsg, MachinePick, MachineTyped};
use super::animations::{chosen, created, held, made, said, say, write};
use crate::studio::build::{Msg as Build, Target};
use crate::studio::declare::{Act, NewSymbol};
use crate::studio::{DockTab, Message, Studio};
use visual::graph::{DataType, GraphError};
use visual::semantic::{AnimationCondition, ParameterValue};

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
    say(&mut studio, MachineMsg::Condition(0, waits));
    let condition = held(&studio)?.transition(transition);
    assert_eq!(condition.map(|held| held.when.clone()), Some(vec![waits]));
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
        (Some(transition), MachinePick::Condition(0)),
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

#[test]
fn speeds_and_several_conditions_are_set_in_the_panel() -> Result<(), GraphError> {
    let mut studio = made()?;
    let idle = held(&studio)?.entry;
    say(&mut studio, MachineMsg::AddState);
    say(&mut studio, MachineMsg::AddNumber);
    let rate = chosen(&studio)?;
    say(&mut studio, MachineMsg::AddParameter(None));
    let flag = chosen(&studio)?;

    say(&mut studio, MachineMsg::Open(Some(idle)));
    write(&mut studio, MachineTyped::Speed, "0.5");
    say(&mut studio, MachineMsg::SpeedBy(Some(rate)));
    say(&mut studio, MachineMsg::Pick(MachinePick::SpeedBy));
    drop(studio.view());
    let speed = held(&studio)?.state(idle);
    let speed = speed.map(|held| (held.speed.get(), held.speed_parameter));
    assert_eq!(speed, Some((0.5, Some(rate))));
    // What is no number stays typed, with why.
    write(&mut studio, MachineTyped::Speed, "inf");
    assert!(studio.declarations.error.is_some());
    assert_eq!(
        held(&studio)?.state(idle).map(|held| held.speed.get()),
        Some(0.5)
    );
    // A speed below zero plays backwards.
    write(&mut studio, MachineTyped::Speed, "-1");
    assert!(studio.declarations.error.is_none());
    assert_eq!(
        held(&studio)?.state(idle).map(|held| held.speed.get()),
        Some(-1.0)
    );

    say(&mut studio, MachineMsg::Open(None));
    say(&mut studio, MachineMsg::Pace(Some(rate)));
    say(&mut studio, MachineMsg::Pick(MachinePick::Pace));
    drop(studio.view());
    assert_eq!(held(&studio)?.speed_parameter, Some(rate));

    say(&mut studio, MachineMsg::Open(Some(idle)));
    say(&mut studio, MachineMsg::AddTransition);
    let go = chosen(&studio)?;
    say(&mut studio, MachineMsg::AddCondition);
    say(&mut studio, MachineMsg::AddCondition);
    say(&mut studio, MachineMsg::RemoveCondition(0));
    say(
        &mut studio,
        MachineMsg::Condition(1, AnimationCondition::Not(flag)),
    );
    let machine = held(&studio)?;
    let when = machine.transition(go).map(|held| held.when.as_slice());
    let said_of = when.map(|held| super::super::machine_when(machine, held));
    assert_eq!(said_of, Some(String::from("number > 0 and not parameter")));
    say(&mut studio, MachineMsg::Pick(MachinePick::Condition(1)));
    drop(studio.view());
    // What is gone is said at the machine, the state and the transition.
    say(&mut studio, MachineMsg::Open(Some(rate)));
    say(&mut studio, MachineMsg::Delete);
    let gone = "The speed parameter of the machine is gone or is a flag.";
    assert!(said(&studio, None)?.contains(&gone));
    assert!(!said(&studio, Some(idle))?.is_empty());
    assert!(!said(&studio, Some(go))?.is_empty());
    Ok(())
}

#[test]
fn a_condition_there_is_nothing_left_to_wait_for_is_said() -> Result<(), GraphError> {
    let mut studio = made()?;
    say(&mut studio, MachineMsg::AddState);
    say(&mut studio, MachineMsg::AddTransition);
    let go = chosen(&studio)?;
    let waited = |studio: &Studio| -> Result<_, GraphError> {
        Ok(held(studio)?.transition(go).map(|held| held.when.clone()))
    };
    let before = waited(&studio)?;
    assert_eq!(before, Some(vec![AnimationCondition::AtEnd]));
    assert!(studio.declarations.error.is_none());
    say(&mut studio, MachineMsg::AddCondition);
    assert!(studio.declarations.error.is_some());
    assert_eq!(waited(&studio)?, before);
    Ok(())
}
