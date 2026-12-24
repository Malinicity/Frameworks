//! Choosing a tool of the project and the nodes it works on, seeing what it would change, and
//! applying it.

use super::{LIST_HEIGHT, card, file, message_text, primary, secondary};
use crate::access::button;
use crate::storage::resource_tools::Aside;
use crate::studio::Message;
use crate::studio::files::Action;
use crate::studio::resource_tools::{Form, History, Msg, Stage};
use crate::studio::trust::SAFE_MODE;
use crate::theme;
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
    let look = if chosen { theme::selected } else { theme::flat };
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
        theme::flat
    })
    .on_press(say(Msg::Node(at)));
    row![space::horizontal().width(STEP * depth), held].into()
}

fn tools(form: &Form) -> Column<'_, Message> {
    let mut list = column![text("Tool").size(12).color(theme::colors().muted)].spacing(2);
    for (at, tool) in form.tools.iter().enumerate() {
        let name = [tool.class.as_str(), " · ", &tool.function].concat();
        let look = if form.tool == Some(at) {
            theme::selected
        } else {
            theme::flat
        };
        let held = button(text(name).size(12))
            .width(Fill)
            .padding([4, 8])
            .style(look);
        list = list.push(held.on_press(say(Msg::Tool(at))));
    }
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
    let mut list = column![
        text("Scene · a tool that only moves files needs none")
            .size(12)
            .color(theme::colors().muted)
    ]
    .spacing(2);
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

pub(super) fn resource_tools<'a>(
    form: &'a Form,
    history: &'a History,
    blocked: Option<&'static str>,
    catalog: Option<&Catalog>,
) -> Element<'a, Message> {
    let busy = history.busy();
    // In Safe Mode the dialog shows; nothing that runs the engine is offered.
    let safe = blocked == Some(SAFE_MODE);
    let mut body = column![tools(form)].spacing(8);
    if let Some(taken) = arguments::arguments(form, catalog) {
        body = body.push(taken);
    }
    body = body.push(scrollable(scenes(form)).height(LIST_HEIGHT).width(Fill));
    if let Some(why) = blocked {
        body = body.push(text(why).size(12).color(theme::colors().red));
    }
    match &form.stage {
        Stage::Running(_) => body = body.push(message_text("Running the tool…")),
        Stage::Applying => body = body.push(message_text("Applying…")),
        Stage::Proposed(proposal, _) => {
            body = body.push(scrollable(proposed(proposal)).height(120).width(Fill))
        }
        Stage::Idle => {}
    }
    if !history.report.is_empty() {
        body = body.push(report::report(&history.report));
    }
    if history.needs_import() {
        body = body.push(secondary(
            "Import again",
            (!busy && !safe).then_some(say(Msg::Import)),
        ));
    }
    if form.interrupted {
        body = body.push(secondary("Recover", (!busy).then_some(say(Msg::Recover))));
    }
    if let Some(found) = &form.legacy {
        body = body.push(legacy(found, busy));
    }
    for (at, held) in form.aside.iter().enumerate() {
        body = body.push(unrecognised(at, held, busy));
    }
    if let Some(note) = &form.note {
        body = body.push(text(note.as_str()).size(12).color(theme::colors().muted));
    }
    let idle = matches!(form.stage, Stage::Idle | Stage::Proposed(..));
    let preview = (blocked.is_none() && idle && form.tool.is_some()).then_some(say(Msg::Preview));
    let can_apply = matches!(&form.stage, Stage::Proposed(held, _) if !held.is_empty());
    card(
        "Resource Tools",
        body.push(
            row![
                secondary(
                    "Undo",
                    (!safe && history.can_undo()).then_some(say(Msg::Undo))
                ),
                secondary(
                    "Redo",
                    (!safe && history.can_redo()).then_some(say(Msg::Redo))
                ),
                space::horizontal(),
                secondary("Preview", preview),
                primary("Apply", can_apply.then_some(say(Msg::Apply))),
                secondary("Close", Some(file(Action::Cancel))),
            ]
            .spacing(8),
        ),
    )
}
