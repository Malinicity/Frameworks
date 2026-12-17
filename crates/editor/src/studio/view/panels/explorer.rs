//! Explorer rows of open documents and their graphs.

use super::{flat, glyph, tree_item};
use crate::storage;
use crate::studio::files::{Action, GraphCommand};
use crate::studio::symbols::Group;
use crate::studio::workspace::Document;
use crate::studio::{GraphTab, Message, Studio};
use crate::theme;
use iced::widget::{column, container, mouse_area, row, text, tooltip};
use iced::{Element, Fill, Padding};

const GRAPH_INDENT: f32 = 34.0;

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
    flat(label, Some(Message::File(Action::Graph(command))), false).into()
}

impl Studio {
    /// One graph of the tree. Its actions unfold from the row in front or
    /// from a right click on any row.
    pub(super) fn graph_row<'a>(&'a self, tab: GraphTab, name: &'a str) -> Element<'a, Message> {
        let active = tab == self.workspace.active;
        let unfolded = self.graph_menu == Some(tab);
        let mut line = row![tree_item(
            name,
            glyph(Group::Graphs),
            theme::colors().accent,
            Message::OpenGraph(tab),
            active,
        )]
        .align_y(iced::alignment::Vertical::Center);
        if active || unfolded {
            let toggle =
                flat("⋯", Some(Message::GraphMenu(Some(tab))), unfolded).name("Graph actions");
            line = line.push(toggle);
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
            content = content.push(
                container(actions)
                    .padding(Padding {
                        left: 26.0,
                        ..Padding::default()
                    })
                    .style(|_| theme::surface(theme::colors().dock)),
            );
        }
        container(content)
            .padding(Padding {
                left: GRAPH_INDENT,
                ..Padding::default()
            })
            .into()
    }
}
