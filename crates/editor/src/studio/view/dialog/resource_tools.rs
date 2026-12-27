//! The run of one tool (what it takes, what it works on, what it would change, applying it) and
//! the history of what was applied.

use super::{
    Bar, LIST_HEIGHT, NARROW, answers, card, closes, message_text, primary, secondary, split,
};
use crate::access::button;
use crate::storage::resource_tools::Aside;
use crate::studio::Message;
use crate::studio::resource_tools::{Form, History, Msg, Run, Stage};
use crate::studio::trust::SAFE_MODE;
use crate::theme;
use crate::uniform::uniform;
use builder::{Proposal, SceneNode};
use iced::widget::{Column, column, container, row, scrollable, space, text};
use iced::{Element, Fill};
use visual::catalog::Catalog;

mod arguments;
mod report;

/// The height of the list of what an unrecognised folder holds.
const SHOWN: f32 = 96.0;
/// How far a node is drawn from its parent.
const STEP: f32 = 14.0;

const fn say(msg: Msg) -> Message {
    Message::ResourceTools(msg)
}

fn choice<'a>(
    (name, class): (&'a str, &'a str),
    chosen: bool,
    message: Msg,
) -> Element<'a, Message> {
    let colors = theme::colors();
    let content = row![
        text(name).size(12),
        space::horizontal(),
        text(class).size(11).color(colors.muted),
    ];
    let look = if chosen {
        theme::selected
    } else {
        theme::control
    };
    button(content)
        .width(Fill)
        .padding([4, 8])
        .style(look)
        .on_press(say(message))
        .into()
}

fn node_row(at: usize, node: &SceneNode, order: Option<usize>) -> Element<'_, Message> {
    let depth = match node.path.as_str() {
        "." => 0,
        path => path.split('/').count(),
    };
    let depth = u16::try_from(depth).map_or(f32::from(u16::MAX), f32::from);
    let name = match node.path.rsplit('/').next() {
        Some(".") | None => "The scene itself",
        Some(name) => name,
    };
    let class = node
        .held
        .as_ref()
        .map_or("cannot be read", |held| held.class.as_str());
    let mark = order.map_or_else(String::new, |place| {
        ["#", &(place + 1).to_string(), " "].concat()
    });
    let label = [&mark, name].concat();
    let held = button(row![
        text(label).size(12),
        space::horizontal(),
        text(class).size(11).color(theme::colors().muted),
    ])
    .width(Fill)
    .padding([4, 8])
    .style(if order.is_some() {
        theme::selected
    } else {
        theme::control
    })
    .on_press(say(Msg::Node(at)));
    row![space::horizontal().width(STEP * depth), held].into()
}

fn muted<'a>(content: impl iced::widget::text::IntoFragment<'a>) -> Element<'a, Message> {
    text(content).size(12).color(theme::colors().muted).into()
}

/// The functions of the build that are no tools, with why.
fn left_out(form: &Form) -> Column<'_, Message> {
    let mut list = column![].spacing(2);
    for held in &form.left_out {
        let line = [
            &held.class,
            " · ",
            &held.function,
            " is not a tool: ",
            &held.why,
        ]
        .concat();
        let line = text(line).size(11).color(theme::colors().muted);
        list = list.push(container(line).padding([0, 8]));
    }
    list
}

fn scenes(form: &Form) -> Element<'_, Message> {
    let found = match &form.found {
        None => return message_text("Reading the project…"),
        Some(Err(error)) => return message_text(error),
        Some(Ok(found)) => found,
    };
    let mut list = column![].spacing(2);
    for (at, asset) in found
        .assets
        .iter()
        .enumerate()
        .filter(|(_, held)| !held.nodes.is_empty())
    {
        let root = asset.nodes.first().and_then(|root| root.held.as_ref());
        let class = root.map_or("cannot be read", |held| held.class.as_str());
        list = list.push(choice(
            (&asset.path, class),
            form.is_picked(asset),
            Msg::Scene(at),
        ));
        if form.is_picked(asset) {
            for (place, node) in asset.nodes.iter().enumerate() {
                let order = form.order(node);
                list = list.push(node_row(place, node, order));
            }
        }
    }
    list.into()
}

/// The node the tool was asked from, or every scene and node to choose among.
fn works_on<'a>(form: &'a Form, run: &'a Run) -> Element<'a, Message> {
    if let Some((scene, node)) = run.on.as_ref().filter(|_| !run.picking) {
        let node = match node.as_str() {
            "." => "the scene itself",
            path => path,
        };
        let line = ["Works on: ", scene, " · ", node].concat();
        return row![
            text(line).size(12).width(Fill),
            secondary("Change…", Some(say(Msg::Change))),
        ]
        .spacing(8)
        .align_y(iced::alignment::Vertical::Center)
        .into();
    }
    column![
        muted("Pick the nodes it works on · a tool that only moves files needs none"),
        scrollable(scenes(form)).height(LIST_HEIGHT).width(Fill),
    ]
    .spacing(4)
    .into()
}

/// What a proposal would change, row by row.
pub(in crate::studio) fn proposed(proposal: &Proposal) -> Column<'_, Message> {
    let colors = theme::colors();
    let mut shown = column![text(&proposal.title).size(13).color(colors.accent)].spacing(2);
    for held in &proposal.sets {
        let place = if held.node.is_empty() {
            held.file.as_str()
        } else {
            held.node.as_str()
        };
        let line = [
            place,
            " · ",
            &held.property,
            ": ",
            &held.before,
            " → ",
            &held.after,
        ]
        .concat();
        shown = shown.push(text(line).size(12));
    }
    for held in &proposal.moves {
        shown = shown.push(text(["res://", &held.from, " → res://", &held.to].concat()).size(12));
    }
    let files: Vec<&str> = proposal
        .files
        .iter()
        .map(|held| held.path.as_str())
        .collect();
    if !files.is_empty() {
        let line = ["Files that change: ", &files.join(", ")].concat();
        shown = shown.push(text(line).size(11).color(colors.muted));
    }
    shown
}

fn legacy(found: &builder::Legacy, busy: bool) -> Column<'_, Message> {
    let mut items: Vec<String> = found
        .files
        .iter()
        .map(|name| ["addons/frameworks_bridge/", name].concat())
        .collect();
    if found.enabled {
        items.push(String::from("the plugin enabled in project.godot"));
    }
    if found.tools {
        items.push(String::from("frameworks_tools"));
    }
    items.extend(
        found
            .cache
            .iter()
            .map(|entry| [entry, " in .godot/extension_list.cfg"].concat()),
    );
    let mut shown = column![
        text("An earlier version left this in the project. It is not used any more; a copy is kept outside the project.")
            .size(12)
            .color(theme::colors().muted),
        text(items.join(", ")).size(12),
    ]
    .spacing(4);
    if !found.others.is_empty() {
        let line = [
            "Not written by Frameworks, left as it is: ",
            &found.others.join(", "),
        ]
        .concat();
        shown = shown.push(text(line).size(12).color(theme::colors().red));
    }
    let can = found.others.is_empty() && !busy;
    shown.push(secondary(
        "Remove legacy Frameworks integration",
        can.then_some(say(Msg::RemoveLegacy)),
    ))
}

/// Everything an unrecognised folder holds, above the button that moves all of it.
fn unrecognised(at: usize, held: &Aside, busy: bool) -> Column<'_, Message> {
    let colors = theme::colors();
    let title = [
        held.folder,
        " is not recognised. It can only be moved whole to a copy outside the project:",
    ]
    .concat();
    let mut files = column![].spacing(2);
    for (path, content) in &held.files {
        let line = [path, " · ", &content.length.to_string(), " bytes"].concat();
        files = files.push(text(line).size(11).color(colors.muted));
    }
    column![
        text(title).size(12).color(colors.muted),
        scrollable(files).height(SHOWN).width(Fill),
        secondary(
            "Move this folder to a backup",
            (!busy).then_some(say(Msg::SetAside(at))),
        ),
    ]
    .spacing(4)
}

/// A run of the tool offers what moves it forward from its stage; the history, what was applied.
fn buttons<'a>(form: &Form, history: &History, blocked: Option<&'static str>) -> Bar<'a> {
    let safe = blocked == Some(SAFE_MODE);
    let undo = secondary(
        "Undo",
        (!safe && history.can_undo()).then_some(say(Msg::Undo)),
    );
    let close = secondary("Close", closes());
    let cancel = secondary("Cancel", closes());
    let Some(run) = &form.run else {
        let redo = secondary(
            "Redo",
            (!safe && history.can_redo()).then_some(say(Msg::Redo)),
        );
        return Bar {
            left: Vec::from([undo, redo]),
            answers: Vec::from([close]),
        };
    };
    match &form.stage {
        Stage::Idle => {
            let ready = blocked.is_none() && !run.waiting();
            let start = primary("Run", ready.then_some(say(Msg::Preview)));
            answers([start, cancel])
        }
        Stage::Running(_) => answers([cancel]),
        Stage::Proposed(held, _) if !held.is_empty() => {
            answers([primary("Apply", Some(say(Msg::Apply))), cancel])
        }
        Stage::Proposed(..) | Stage::Applying => answers([close]),
        Stage::Applied => split(undo, [close]),
    }
}

pub(super) fn resource_tools<'a>(
    form: &'a Form,
    history: &'a History,
    blocked: Option<&'static str>,
    catalog: Option<&Catalog>,
) -> Element<'a, Message> {
    let busy = history.busy();
    // In Safe Mode the dialog shows; nothing that runs the engine is offered.
    let safe = blocked == Some(SAFE_MODE);
    let run = form.run.as_ref();
    let mut body = column![].spacing(8);
    if let (Some(run), Some(tool)) = (run, form.chosen_tool()) {
        body = body.push(muted([&tool.class, " · ", &tool.function].concat()));
        if !matches!(form.stage, Stage::Applied) {
            if let Some(taken) = arguments::arguments(form, catalog) {
                body = body.push(taken);
            }
            body = body.push(works_on(form, run));
        }
    }
    // The history says only why it cannot undo.
    if let Some(why) = blocked.filter(|_| run.is_some() || safe) {
        body = body.push(text(why).size(12).color(theme::colors().red));
    }
    match &form.stage {
        Stage::Running(_) => body = body.push(message_text("Running the tool…")),
        Stage::Applying => body = body.push(message_text("Applying…")),
        Stage::Proposed(proposal, _) if !proposal.is_empty() => {
            body = body
                .push(message_text("What it would change"))
                .push(scrollable(proposed(proposal)).height(120).width(Fill));
        }
        Stage::Idle | Stage::Proposed(..) | Stage::Applied => {}
    }
    // In a run, only the report of what it ran: an earlier one is in the history.
    let ran = !matches!(form.stage, Stage::Idle | Stage::Running(_));
    if (run.is_none() || ran) && !history.report.is_empty() {
        body = body.push(report::report(&history.report));
    }
    if let Some(trouble) = &form.trouble {
        body = body.push(muted(trouble.as_str()));
    }
    let mut mends = Vec::new();
    if history.needs_import() {
        mends.push(secondary(
            "Import again",
            (!busy && !safe).then_some(say(Msg::Import)),
        ));
    }
    if form.interrupted {
        mends.push(secondary("Recover", (!busy).then_some(say(Msg::Recover))));
    }
    if !mends.is_empty() {
        body = body.push(uniform(mends));
    }
    if let Some(found) = &form.legacy {
        body = body.push(legacy(found, busy));
    }
    for (at, held) in form.aside.iter().enumerate() {
        body = body.push(unrecognised(at, held, busy));
    }
    if run.is_none() && !form.left_out.is_empty() {
        body = body.push(left_out(form));
    }
    if let Some(note) = &form.note {
        body = body.push(muted(note.as_str()));
    }
    if run.is_none() {
        let held = [("Undo: ", history.undoing()), ("Redo: ", history.redoing())];
        for (verb, name) in held {
            if let Some(name) = name {
                body = body.push(muted([verb, name].concat()));
            }
        }
    }
    let title = run.map_or("Tool History", |run| &run.label);
    let bar = buttons(form, history, blocked);
    card(title, closes(), body, bar, NARROW)
}
