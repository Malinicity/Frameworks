//! Running one tool: its label, what it is opened on, and when it starts on its own.

use super::session::ready;
use super::{Desk, Msg, Outcome, assets, change, moved};
use crate::studio::build::tests::gates::tooled;
use crate::studio::build::tools::Kit;
use crate::studio::resource_tools::{Looked, Stage, Ticket, tool_label};
use compiler::{ParamKind, Tool, ToolParam};
use std::sync::Arc;

fn tool(class: &str, function: &str, params: Vec<ToolParam>) -> Tool {
    Tool {
        class: String::from(class),
        function: String::from(function),
        params,
    }
}

/// A trusted project with a current build that offers `offered`.
fn built(offered: Tool) -> Result<Desk, Box<dyn std::error::Error>> {
    let mut desk = ready()?;
    let store = desk.scratch.file("store");
    tooled(&mut desk.studio, desk.scratch.path(), &store)?;
    let product = desk.studio.build.product.as_mut().ok_or("no product")?;
    let Kit::Built(_, generated) = &mut product.tools else {
        return Err("no tools".into());
    };
    Arc::make_mut(generated).offered = Vec::from([offered]);
    Ok(desk)
}

/// Open the run of the only tool on `node` of the scene, and answer with what the folder holds.
fn run_on(desk: &mut Desk, node: &str) -> Outcome {
    let on = Some((String::from("res://top.tscn"), String::from(node)));
    desk.say(Msg::Run { tool: 0, on });
    let form = desk.studio.resource_form().ok_or("no dialog")?;
    let open = form.open;
    assert!(form.run.as_ref().is_some_and(|run| run.waiting()));
    let found = assets::read(desk.scratch.path(), None);
    let project = desk.project()?;
    desk.say(Msg::Read(open, project, found));
    Ok(())
}

#[test]
fn a_tool_is_named_by_its_function_and_by_its_class_only_when_two_read_alike() {
    let tools = [
        tool("Level", "move_all", Vec::new()),
        tool("Level", "rename", Vec::new()),
        tool("Menu", "rename", Vec::new()),
    ];
    assert_eq!(tool_label(&tools, 0), "Move all");
    assert_eq!(tool_label(&tools, 1), "Rename · Level");
    assert_eq!(tool_label(&tools, 2), "Rename · Menu");
    assert_eq!(tool_label(&tools, 3), "");
}

#[test]
fn a_tool_that_takes_nothing_looks_at_once_on_the_node_it_was_asked_from() -> Outcome {
    let mut desk = built(tool("Level", "move_all", Vec::new()))?;
    run_on(&mut desk, "One")?;
    let form = desk.studio.resource_form().ok_or("closed")?;
    assert!(matches!(form.stage, Stage::Running(_)));
    assert_eq!(form.scene_path(), Some("res://top.tscn"));
    let nodes: Vec<String> = form.chosen().into_iter().map(|held| held.node).collect();
    assert_eq!(nodes, ["One"]);
    assert_eq!(form.run.as_ref().map(|run| run.picking), Some(false));
    Ok(())
}

#[test]
fn a_tool_that_takes_something_waits_and_its_choice_can_be_changed() -> Outcome {
    let most = ToolParam {
        name: String::from("most"),
        kind: ParamKind::Int,
        default: String::from("5"),
    };
    let mut desk = built(tool("Level", "move_all", Vec::from([most])))?;
    run_on(&mut desk, ".")?;
    let form = desk.studio.resource_form().ok_or("closed")?;
    assert!(matches!(form.stage, Stage::Idle));
    assert_eq!(
        (form.values.as_slice(), form.chosen().len()),
        (&[String::from("5")][..], 1)
    );
    assert_eq!(form.run.as_ref().map(|run| run.picking), Some(false));
    desk.say(Msg::Change);
    let form = desk.studio.resource_form().ok_or("closed")?;
    assert_eq!(form.run.as_ref().map(|run| run.picking), Some(true));
    assert_eq!(form.chosen().len(), 1);
    Ok(())
}

#[test]
fn a_node_that_is_not_there_is_said_and_left_to_be_chosen() -> Outcome {
    let mut desk = built(tool("Level", "move_all", Vec::new()))?;
    run_on(&mut desk, "Gone")?;
    let form = desk.studio.resource_form().ok_or("closed")?;
    assert!(matches!(form.stage, Stage::Idle));
    assert!(form.note.is_some() && form.chosen().is_empty());
    assert_eq!(form.run.as_ref().map(|run| run.picking), Some(true));
    Ok(())
}

#[test]
fn a_tool_that_is_not_there_opens_nothing() -> Outcome {
    let mut desk = built(tool("Level", "move_all", Vec::new()))?;
    desk.say(Msg::Run { tool: 1, on: None });
    assert!(desk.studio.files.dialog.is_none());
    desk.say(Msg::Open);
    assert!(desk.studio.resource_form().ok_or("closed")?.run.is_none());
    Ok(())
}

#[test]
fn what_the_look_said_stays_over_the_choice_and_the_preview() -> Outcome {
    let mut desk = built(tool("Level", "move_all", Vec::new()))?;
    let on = Some((String::from("res://top.tscn"), String::from("One")));
    desk.say(Msg::Run { tool: 0, on });
    let open = desk.studio.resource_form().ok_or("no dialog")?.open;
    let project = desk.project()?;
    let looked = Looked {
        interrupted: true,
        blocked: Some(String::from("cut off")),
        ..Looked::default()
    };
    desk.say(Msg::Looked(open, project, Box::new(looked)));
    desk.read(open)?;
    let form = desk.studio.resource_form().ok_or("closed")?;
    assert!(matches!(form.stage, Stage::Running(_)));
    assert_eq!(form.trouble.as_deref(), Some("cut off"));
    Ok(())
}

#[test]
fn importing_again_leaves_what_was_applied_to_be_undone() -> Outcome {
    let mut desk = built(tool("Level", "move_all", Vec::new()))?;
    desk.open()?;
    desk.studio.resource_form().ok_or("closed")?.stage = Stage::Applying;
    desk.writing(1, Some(moved()))?;
    desk.say(Msg::Applied(1, Ok(()), Err(String::from("no engine"))));
    desk.say(Msg::Import);
    let again = desk.studio.pending_batch.as_ref().ok_or("no import")?;
    let again = again.operation;
    desk.say(Msg::Applied(again, Ok(()), Ok(())));
    let form = desk.studio.resource_form().ok_or("closed")?;
    assert!(matches!(form.stage, Stage::Applied));
    Ok(())
}

#[test]
fn the_history_names_the_tool_it_would_undo_and_redo() -> Outcome {
    let mut desk = built(tool("Level", "move_all", Vec::new()))?;
    let product = desk.studio.build.product.as_ref().ok_or("no product")?;
    let Kit::Built(generation, _) = &product.tools else {
        return Err("no tools".into());
    };
    let generation = generation.number();
    desk.say(Msg::Run { tool: 0, on: None });
    let project = desk.project()?;
    let epoch = desk.studio.build.epoch;
    let form = desk.studio.resource_form().ok_or("no dialog")?;
    let asked = Ticket {
        operation: 90,
        open: form.open,
        revision: form.revision,
        generation,
        epoch,
        project,
    };
    form.stage = Stage::Proposed(Arc::default(), asked);

    desk.say(Msg::Apply);
    let applied = desk.studio.pending_batch.as_ref().ok_or("no apply")?;
    let applied = applied.operation;
    desk.say(Msg::Applied(applied, Ok(()), Ok(())));
    let history = &desk.studio.resources;
    assert_eq!(
        (history.undoing(), history.redoing()),
        (Some("Move all"), None)
    );

    desk.say(Msg::Undo);
    let undone = desk.studio.pending_batch.as_ref().ok_or("no undo")?;
    let undone = undone.operation;
    desk.say(Msg::Applied(undone, Ok(()), Ok(())));
    let history = &desk.studio.resources;
    assert_eq!(
        (history.undoing(), history.redoing()),
        (None, Some("Move all"))
    );
    Ok(())
}

#[test]
fn what_was_undone_is_not_said_to_be_applied() -> Outcome {
    let mut desk = built(tool("Level", "move_all", Vec::new()))?;
    desk.open()?;
    desk.studio.resources.done.push(change(moved()));
    desk.studio.resources.at = 1;
    desk.studio.resource_form().ok_or("closed")?.stage = Stage::Applied;
    desk.say(Msg::Undo);
    let undo = desk.studio.pending_batch.as_ref().ok_or("no undo")?;
    let undo = undo.operation;
    desk.say(Msg::Applied(undo, Ok(()), Ok(())));
    let form = desk.studio.resource_form().ok_or("closed")?;
    assert!(matches!(form.stage, Stage::Idle));
    let said = form.note.as_deref().ok_or("nothing said")?;
    assert!(said.starts_with("Undone"), "{said}");
    Ok(())
}

#[test]
fn a_project_that_cannot_be_read_takes_no_node_for_gone() -> Outcome {
    let mut desk = built(tool("Level", "move_all", Vec::new()))?;
    let on = Some((String::from("res://top.tscn"), String::from("One")));
    desk.say(Msg::Run { tool: 0, on });
    let open = desk.studio.resource_form().ok_or("no dialog")?.open;
    let project = desk.project()?;
    desk.say(Msg::Read(open, project, Err(String::from("unreadable"))));
    let form = desk.studio.resource_form().ok_or("closed")?;
    assert_eq!(form.note, None);
    assert_eq!(form.run.as_ref().map(|run| run.picking), Some(true));
    Ok(())
}
