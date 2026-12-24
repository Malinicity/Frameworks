//! What the debugger tab says of an instance, of a value and of a call of the
//! stack that goes on after a wait.

use super::super::sites::Sites;
use super::super::values::{freed_since, short};
use super::super::{Msg, Standing};
use crate::studio::build::Target;
use crate::studio::draft::{Draft, Outcome};
use crate::studio::{Message, Studio};
use compiler::{Input, Instanced, compile};
use debugger::Lived;
use std::path::Path;
use visual::authoring::Refactor;
use visual::graph::{Kind, Pin};

fn lived(instance: u64, alive: bool) -> Lived {
    Lived {
        instance,
        class: 0,
        alive,
    }
}

#[test]
fn an_instance_is_named_by_class_document_identity_and_run_and_says_when_freed() -> Outcome {
    let mut studio = Studio::new().map_err(|error| error.message())?;
    studio.run.runs = 2;
    let classes = [Instanced {
        document: 7,
        name: "Shell".into(),
    }];
    studio
        .run
        .lived(&classes, &[lived(41, false), lived(42, true)]);
    studio.run.saw(43);
    assert_eq!(
        studio.instance_name(41),
        "Shell · unopened document · #41 · run 2 · freed"
    );
    assert_eq!(
        studio.instance_name(42),
        "Shell · unopened document · #42 · run 2"
    );
    assert_eq!(studio.instance_name(43), "Class not told · #43 · run 2");
    let listed = |studio: &Studio| -> Vec<(u32, u64)> {
        let rows = studio.listed_instances().into_iter();
        rows.map(|row| (row.game, row.instance)).collect()
    };
    assert_eq!(listed(&studio), [(1, 41), (1, 42), (1, 43)]);
    drop(studio.update(Message::Run(Msg::InstanceFilter("FREED".into()))));
    assert_eq!(listed(&studio), [(1, 41)]);
    drop(studio.update(Message::Run(Msg::InstanceFilter("shell".into()))));
    assert_eq!(listed(&studio), [(1, 41), (1, 42)]);
    // An identity is asked for whole.
    drop(studio.update(Message::Run(Msg::InstanceFilter("#4".into()))));
    assert_eq!(listed(&studio), []);
    drop(studio.update(Message::Run(Msg::InstanceFilter(" #42".into()))));
    assert_eq!(listed(&studio), [(1, 42)]);
    // What was known goes with the run.
    studio.run.end();
    assert_eq!(studio.instance_name(41), "Class not told · #41 · run 2");
    studio.run.saw(42);

    // The instances of every game are listed, each saying which game it is
    // of and what that game was started with.
    studio.run.standing = Standing::Running;
    studio.run.add_game(2);
    studio.run.arguments = String::from("--client");
    studio.run.saw(42);
    assert!(studio.run.choose(1));
    drop(studio.update(Message::Run(Msg::InstanceFilter("--client".into()))));
    assert_eq!(listed(&studio), [(2, 42)]);
    drop(studio.update(Message::Run(Msg::InstanceFilter("#42".into()))));
    assert_eq!(listed(&studio), [(1, 42), (2, 42)]);
    assert!(
        studio
            .instance_name(42)
            .ends_with(" · #42 · run 2 · game 1"),
        "{}",
        studio.instance_name(42)
    );
    // Choosing one of another game selects that game for it.
    drop(studio.update(Message::Run(Msg::InstanceOf(2, 42))));
    assert_eq!((studio.run.number, studio.run.only), (2, Some(42)));
    let chosen: Vec<bool> = studio
        .listed_instances()
        .iter()
        .map(|row| row.chosen)
        .collect();
    assert_eq!(chosen, [false, true]);
    Ok(())
}

#[test]
fn a_reference_freed_after_it_was_written_is_told_and_a_long_value_is_cut() {
    let gone = [lived(41, false), lived(42, true)];
    assert!(freed_since("Shell #41", &gone));
    assert!(!freed_since("Shell #42", &gone));
    assert!(!freed_since("Shell #141", &gone));
    // A text that looks like a reference is a text.
    assert!(!freed_since("\"Shell #41\"", &gone));
    assert_eq!(short("[1, 2]"), "[1, 2]");
    let long = "é".repeat(80);
    assert_eq!(short(&long), ["é".repeat(47), "…".into()].concat());
}

#[test]
fn a_line_after_a_wait_is_the_continuation_of_the_node_that_armed_it() -> Outcome {
    let mut draft = Draft::new(6)?;
    let class = draft.commit(&Refactor::CreateClass)?;
    let owner = Some(class.symbol.ok_or("no class")?);
    let signal = draft.commit(&Refactor::CreateSignal { owner })?;
    let signal = signal.symbol.ok_or("no signal")?;
    let (id, graph, _) = draft.function("later")?;
    draft.commit(&Refactor::SetOwner { id, owner })?;
    let handler = draft.place(graph, Kind::Handler(signal))?;
    let pause = draft.place(graph, Kind::Delay)?;
    let after = draft.place(graph, Kind::Print)?;
    draft.connect(graph, (handler, Pin::Next), (pause, Pin::Enter))?;
    draft.connect(graph, (pause, Pin::Completed), (after, Pin::Enter))?;
    let generated = compile(&Input::capture(&draft.authoring, |_| None)?)?;
    let sites = Sites::new(&generated, Path::new(r"C:\Work\crate"));
    let target = |node| Target::Node {
        document: 6,
        graph,
        node,
    };
    let line = |node| {
        let group = sites.groups(|held| held == target(node));
        let mut points = group.iter().flat_map(|(_, held)| held).flatten();
        points.next().map(|point| (point.file.clone(), point.line))
    };
    let (file, number) = line(after).ok_or("no line after the wait")?;
    assert_eq!(sites.continues(&file, number), Some(target(pause)));
    let (file, number) = line(pause).ok_or("no line of the wait")?;
    assert_eq!(sites.continues(&file, number), None);
    Ok(())
}
