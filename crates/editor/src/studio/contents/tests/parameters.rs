//! The parameters of a machine and the class that builds it.

use super::super::{MachineMsg, MachinePick, MachineTyped};
use super::animations::{chosen, created, held, said, say, write};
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
