//! The comparison of two versions: what changed on the left, the graph as the
//! file has it beside the graph as the document has it, and what is said
//! about the chosen change below them.

use super::{Buttons, secondary};
use crate::access::button;
use crate::graph::{CameraRequest, GraphView};
use crate::studio::files::{Action, Control, Diff, DiffMsg};
use crate::studio::view::line;
use crate::studio::{GraphTab, Message};
use crate::theme;
use iced::widget::{Column, column, container, opaque, row, scrollable, space, text};
use iced::{Element, Fill};

const LIST: f32 = 320.0;
const NAME: f32 = 160.0;
const SIDES: [&str; 2] = ["Saved file", "This document"];

fn say(message: DiffMsg) -> Message {
    Message::File(Action::Diff(message))
}

/// The entries of one group under its heading.
fn group<'a>(mut list: Column<'a, Message>, diff: &'a Diff, looks: bool) -> Column<'a, Message> {
    let title = if looks {
        "Only moved, or comments"
    } else {
        "Changes of the program"
    };
    let held = || diff.changes.iter().enumerate();
    let count = held().filter(|(_, change)| change.looks == looks).count();
    let heading = row![
        text(title).size(12).color(theme::colors().muted),
        space::horizontal(),
        text(count).size(12).color(theme::colors().muted),
    ];
    list = list.push(container(heading).padding([6, 6]));
    for (index, change) in held().filter(|(_, change)| change.looks == looks) {
        let style = if index == diff.chosen {
            theme::selected
        } else {
            theme::flat
        };
        list = list.push(
            button(text(&change.label).size(12))
                .padding([4, 6])
                .width(Fill)
                .style(style)
                .on_press(say(DiffMsg::Choose(index))),
        );
    }
    list
}

/// The graph one side has, centered on the chosen change.
fn side(diff: &Diff, index: usize, open: GraphTab) -> Element<'_, Message> {
    let (held, shown) = (&diff.sides[index], &diff.shown[index]);
    let session = shown.graph.and_then(|graph| {
        let session = held.authoring.session(graph)?;
        Some((graph, session))
    });
    let canvas: Element<'_, Message> = match session {
        Some((graph, session)) => GraphView {
            graph: session.graph(),
            tab: open.with_graph(graph),
            zoom: &diff.zoom[index],
            snap: false,
            revision: session.revision(),
            selected: shown.node.as_slice(),
            selected_frame: shown.frame,
            camera: CameraRequest {
                sequence: diff.sequence,
                action: shown.camera,
            },
            symbols: Some(held.authoring.symbols()),
            declared: 0,
            minimap: false,
            popup_open: false,
            pointed: None,
            read_only: true,
            flags: Vec::new(),
            related: None,
            carried: false,
            values: Vec::new(),
            lit: None,
        }
        .into(),
        None => container(
            text("No graph to show")
                .size(12)
                .color(theme::colors().muted),
        )
        .center(Fill)
        .into(),
    };
    column![
        container(text(SIDES[index]).size(12)).padding([4, 8]),
        line(),
        container(canvas).height(Fill).width(Fill).clip(true),
    ]
    .width(Fill)
    .into()
}

fn value(held: Option<&str>, differs: bool) -> Element<'_, Message> {
    let color = if differs {
        theme::colors().accent
    } else {
        theme::colors().text
    };
    let content = held.map_or("—", |held| held);
    container(
        text(content)
            .size(12)
            .color(color)
            .wrapping(text::Wrapping::WordOrGlyph),
    )
    .width(Fill)
    .into()
}

/// What is said about the chosen change, on each side.
fn facts(diff: &Diff) -> Element<'_, Message> {
    let heading =
        |content| container(text(content).size(12).color(theme::colors().muted)).width(Fill);
    let mut table = column![
        row![
            space::horizontal().width(NAME),
            heading(SIDES[0]),
            heading(SIDES[1]),
        ]
        .spacing(8)
    ]
    .spacing(4);
    for fact in &diff.facts {
        let differs = fact.differs();
        let name = text(&fact.name).size(12).color(theme::colors().muted);
        table = table.push(
            row![
                container(name).width(NAME),
                value(fact.before.as_deref(), differs),
                value(fact.after.as_deref(), differs),
            ]
            .spacing(8),
        );
    }
    scrollable(container(table).padding([6, 10]))
        .width(Fill)
        .height(Fill)
        .into()
}

pub(super) fn sides(diff: &Diff, open: GraphTab, buttons: Buttons) -> Element<'_, Message> {
    let go = DiffMsg::Go;
    let go = if diff.there().is_some() {
        buttons.secondary("Go to it", Control::Diff(go))
    } else {
        secondary("Go to it", None)
    };
    let top = row![
        text(&diff.title).size(14).width(Fill),
        buttons.secondary("Previous", Control::Diff(DiffMsg::Previous)),
        buttons.secondary("Next", Control::Diff(DiffMsg::Next)),
        go,
        buttons.primary("Close", Control::Cancel),
    ]
    .spacing(6)
    .padding([8, 12])
    .align_y(iced::alignment::Vertical::Center);
    let list = if diff.changes.is_empty() {
        column![container(text("Nothing is different").size(12)).padding(8)]
    } else {
        group(group(column![], diff, false), diff, true)
    };
    let list = scrollable(list.spacing(1).padding([2, 4]))
        .width(LIST)
        .height(Fill);
    let graphs = row![
        side(diff, 0, open),
        container(space::vertical()).width(5).style(theme::divider),
        side(diff, 1, open),
    ];
    let right = column![
        container(graphs).height(iced::FillPortion(3)),
        line(),
        container(facts(diff)).height(iced::FillPortion(2)),
    ]
    .width(Fill);
    let body = row![
        list,
        container(space::vertical()).width(5).style(theme::divider),
        right,
    ]
    .height(Fill);
    let content = column![top, line(), body];
    crate::access::dialog(
        &diff.title,
        opaque(
            container(
                container(content)
                    .width(Fill)
                    .height(Fill)
                    .style(theme::popup),
            )
            .padding(16)
            .width(Fill)
            .height(Fill)
            .style(theme::scrim),
        ),
    )
}
