//! Choosing a scene, a node of it or a resource of the project.

mod removing;

use super::{LIST_HEIGHT, NARROW, answers, card, closes, message_text, primary, secondary};
use crate::access::button;
use crate::studio::Message;
use crate::studio::assets::removing::Step;
use crate::studio::assets::{Form, Msg, Sort};
use crate::theme;
use builder::{Asset, SceneNode};
use iced::widget::{Column, column, row, scrollable, space, text, text_input};
use iced::{Element, Fill};

/// How far a node is drawn from its parent.
const STEP: f32 = 14.0;

const fn say(msg: Msg) -> Message {
    Message::Assets(msg)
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
    let held = button(content).width(Fill).padding([4, 8]).style(look);
    held.on_press(say(message)).into()
}

fn node_row(scene: usize, at: usize, node: &SceneNode) -> Element<'_, Message> {
    let depth = match node.path.as_str() {
        "." => 0,
        path => path.split('/').count(),
    };
    let depth = u16::try_from(depth).map_or(f32::from(u16::MAX), f32::from);
    let name = node.path.rsplit('/').next();
    let name = match name {
        Some(".") | None => "The scene itself",
        Some(name) => name,
    };
    let class = node.held.as_ref().map_or("cannot be read", |held| {
        held.script
            .as_deref()
            .map_or(held.class.as_str(), |_| &held.class)
    });
    row![
        space::horizontal().width(STEP * depth),
        choice((name, class), false, Msg::Node(scene, at)),
    ]
    .into()
}

/// What can be done with the scene at `at`, and the nodes it holds.
fn opened(at: usize, asset: &Asset) -> Column<'_, Message> {
    let mut shown = column![
        text("Choose a node to reach it from a class the scene is used with")
            .size(11)
            .color(theme::colors().muted),
    ]
    .spacing(4)
    // Indented on the left only: its rows end where the others do.
    .padding(iced::Padding::ZERO.top(4).bottom(4).left(12));
    for (place, node) in asset.nodes.iter().enumerate() {
        shown = shown.push(node_row(at, place, node));
    }
    shown
}

fn listed(form: &Form) -> Element<'_, Message> {
    let found = match &form.found {
        None => return message_text("Reading the project…"),
        Some(Err(error)) => return message_text(error),
        Some(Ok(found)) => found,
    };
    let rows = form.rows();
    let mut list = column![].spacing(2);
    if rows.is_empty() {
        list = list.push(message_text("The project has none."));
    }
    for (at, asset) in rows {
        let root = asset.nodes.first();
        let class = match (root, root.and_then(|root| root.held.as_ref())) {
            (_, Some(held)) => held.class.as_str(),
            (Some(_), None) => "cannot be read",
            (None, _) => asset.class.as_str(),
        };
        let is_chosen = form.chosen == Some(at);
        let message = match root {
            Some(_) => Msg::Show(at),
            None => Msg::Take(at),
        };
        list = list.push(choice((&asset.path, class), is_chosen, message));
        if let Some(count) = form.count(&asset.path) {
            let count = [&count.to_string(), " of it"].concat();
            list = list.push(text(count).size(11).color(theme::colors().muted));
        }
        if is_chosen {
            list = list.push(opened(at, asset));
        }
    }
    for (path, why) in &found.broken {
        let line = [path, ": ", why].concat();
        list = list.push(text(line).size(11).color(theme::colors().red));
    }
    list.into()
}

pub(super) fn assets(form: &Form) -> Element<'_, Message> {
    if let Some(held) = &form.removing {
        return removing::removing(form, held);
    }
    let filter = text_input("Filter by name or class", &form.filter)
        .size(13)
        .padding(8)
        .on_input(|text| say(Msg::Filter(text)));
    let mut body = column![].spacing(8);
    if let Some(class) = &form.class {
        let files = form.found.as_ref().and_then(|found| found.as_ref().ok());
        let files = files.map(|found| ["  · ", &found.using.len().to_string(), " files"].concat());
        body = body.push(row![
            text(class.as_str()).size(13).color(theme::colors().accent),
            text(files.into_iter().collect::<String>()).size(12),
        ]);
    }
    body = body
        .push(crate::access::field("Filter", filter))
        .push(scrollable(listed(form)).height(LIST_HEIGHT).width(Fill));
    if let Some(error) = form.error {
        body = body.push(text(error).size(12).color(theme::colors().red));
    }
    let title = match (&form.class, form.sort) {
        (Some(_), _) => "Scenes that use the class",
        (None, Sort::Scenes) => "Scenes of the project",
        (None, Sort::Resources) => "Resources of the project",
    };
    // What can be done with the opened scene answers the picker.
    let chosen = form
        .rows()
        .into_iter()
        .find(|(at, asset)| form.chosen == Some(*at) && !asset.nodes.is_empty());
    let mut bar = answers([]);
    if let Some((at, _)) = chosen {
        bar.answers.extend([
            primary("Use the scene", Some(say(Msg::Take(at)))),
            secondary("New class for its root", Some(say(Msg::Derive(at)))),
        ]);
    }
    let delete = Some(say(Msg::Removing(Step::Open)));
    bar.answers.push(secondary("Delete files…", delete));
    bar.answers.push(secondary("Close", closes()));
    card(title, closes(), body, bar, NARROW)
}
