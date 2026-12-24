//! The form of what a tool takes, and going from a row of its report to what it is about.

use super::{Desk, Msg, Outcome, assets};
use crate::studio::files::Dialog;
use builder::{Argument, ReportRow};
use compiler::{ParamKind, Tool, ToolParam};
use visual::graph::Severity;

fn param(name: &str, kind: ParamKind, default: &str) -> ToolParam {
    ToolParam {
        name: String::from(name),
        kind,
        default: String::from(default),
    }
}

#[test]
fn what_a_tool_takes_is_read_as_its_type_and_a_change_drops_the_proposal() -> Outcome {
    let mut desk = Desk::new()?;
    let open = desk.open()?;
    desk.read(open)?;
    let form = desk.studio.resource_form().ok_or("closed")?;
    let theme = ParamKind::Asset {
        class: String::from("Theme"),
        stored: false,
    };
    form.tools = Vec::from([Tool {
        class: String::from("Check"),
        function: String::from("validate"),
        params: Vec::from([
            param("most", ParamKind::Int, "5"),
            param("strict", ParamKind::Bool, ""),
            param("look", theme, ""),
        ]),
    }]);
    desk.say(Msg::Tool(0));
    let form = desk.studio.resource_form().ok_or("closed")?;
    assert_eq!(form.values, ["5", "false", ""]);
    let revision = form.revision;
    desk.say(Msg::Argument(0, String::from("many")));
    let form = desk.studio.resource_form().ok_or("closed")?;
    assert_ne!(form.revision, revision);
    assert_eq!(
        form.arguments().err().as_deref(),
        Some("most takes a whole number")
    );
    desk.say(Msg::Argument(0, String::from("7")));
    desk.say(Msg::Argument(2, String::from("res://look.tres")));
    let form = desk.studio.resource_form().ok_or("closed")?;
    let given = form.arguments()?;
    assert!(matches!(
        given.as_slice(),
        [Argument::Int(7), Argument::Bool(false), Argument::Asset { path, class, .. }]
            if path == "res://look.tres" && class == "Theme"
    ));
    // A file of the project is offered where the engine's classes cannot narrow it.
    let offered = form.candidates("Resource", None);
    assert!(offered.iter().any(|path| path == "res://top.tscn"));
    Ok(())
}

fn row(asset: &str) -> ReportRow {
    ReportRow {
        severity: Severity::Error,
        asset: Some(String::from(asset)),
        message: String::from("broken"),
    }
}

#[test]
fn a_row_of_the_report_opens_its_scene_or_shows_its_file() -> Outcome {
    let mut desk = Desk::new()?;
    desk.open()?;
    desk.studio.resources.report = Vec::from([row("res://top.tscn"), row("res://look.tres")]);
    desk.say(Msg::Report(0));
    assert!(desk.studio.files.dialog.is_none());
    let composed = desk
        .studio
        .composition()
        .and_then(|held| held.scene.clone());
    assert_eq!(composed.as_deref(), Some("res://top.tscn"));
    // The report is kept, so that the next opening shows it and its rows still lead.
    desk.open()?;
    assert_eq!(desk.studio.resources.report.len(), 2);
    desk.say(Msg::Report(1));
    let Some(Dialog::Assets(form)) = &desk.studio.files.dialog else {
        return Err("the files are not shown".into());
    };
    assert_eq!(form.filter, "res://look.tres");
    assert!(form.sort == assets::Sort::Resources);
    Ok(())
}
