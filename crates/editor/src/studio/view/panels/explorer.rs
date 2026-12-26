//! Explorer rows of open documents and their graphs.

use super::{chip, glyph, tree_item};
use crate::storage;
use crate::studio::files::{Action, GraphCommand};
use crate::studio::symbols::Group;
use crate::studio::workspace::Document;
use crate::studio::{GraphTab, Message, Studio};
use crate::theme;
use iced::widget::{column, container, mouse_area, row, stack, text, tooltip};
use iced::{Element, Fill, Padding};

const GRAPH_INDENT: f32 = 34.0;
/// What the label of a row leaves free for the actions that lie over it.
const ACTIONS_ROOM: f32 = 36.0;

/// Heading of one open document: name, unsaved marker and, on hover, its file.
pub(super) fn document_row(document: &Document) -> Element<'_, Message> {
    let mut content = row![text(document.name()).size(11).color(theme::colors().muted)].spacing(6);
    if document.is_dirty() {
        content = content.push(text("●").size(9).color(theme::colors().accent));
        content = content.push(text("Modified").size(10).color(theme::colors().muted));
    }
    let heading = container(content).padding(Padding {
        left: 20.0,
        top: 3.0,
        ..Padding::default()
    });
    let location = match document.path() {
        Some(path) => storage::display(path),
        None => String::from("Not saved to a file yet"),
    };
    tooltip(
        heading,
        container(text(location).size(11))
            .padding(6)
            .max_width(360)
            .style(theme::popup),
        tooltip::Position::Bottom,
    )
    .into()
}

fn command(label: &'static str, command: GraphCommand) -> Element<'static, Message> {
    let message = Some(Message::File(Action::Graph(command)));
    chip(label, message, false).width(Fill).into()
}

impl Studio {
    /// One graph of the tree. Its actions unfold from the row in front or
    /// from a right click on any row.
    pub(super) fn graph_row<'a>(&'a self, tab: GraphTab, name: &'a str) -> Element<'a, Message> {
        let active = tab == self.workspace.active;
        let unfolded = self.graph_menu == Some(tab);
        let shown = active || unfolded;
        let entry = tree_item(
            name,
            glyph(Group::Graphs),
            theme::colors().accent,
            Message::OpenGraph(tab),
            active,
        )
        .padding(Padding {
            top: 5.0,
            bottom: 5.0,
            left: GRAPH_INDENT + 8.0,
            right: if shown { ACTIONS_ROOM } else { 8.0 },
        });
        // The actions lie over the row, so that it ends where its neighbors do.
        let mut line = stack![entry];
        if shown {
            let toggle = chip("⋯", Some(Message::GraphMenu(Some(tab))), unfolded)
                .padding([3, 8])
                .name("Graph actions");
            let toggle = container(toggle).padding([0, 3]);
            line = line.push(toggle.align_right(Fill).center_y(Fill));
        }
        let area = mouse_area(line).on_right_press(Message::GraphMenu(Some(tab)));
        let mut content = column![area].width(Fill);
        if unfolded {
            let actions = column![
                command("Rename…", GraphCommand::Rename(Some(tab))),
                command("Duplicate", GraphCommand::Duplicate(Some(tab))),
                command("Delete…", GraphCommand::Delete(Some(tab))),
            ]
            .spacing(1);
            content =
                content.push(container(actions).style(|_| theme::surface(theme::colors().dock)));
        }
        content.into()
    }
}
