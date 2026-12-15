use super::{flat, icon_action, line};
mod dock;
mod inspector;

use crate::studio::{Message, RightTab, Studio};
use crate::{icons::Icon, theme};
use iced::widget::{column, container, row, scrollable, space, text, text_input};
use iced::{Element, Fill};
use visual::graph::Kind;

const LEFT_WIDTH: u32 = 258;

fn contains_ascii(text: &str, query: &str) -> bool {
    query.is_empty() || text.as_bytes().windows(query.len()).any(|word| word.eq_ignore_ascii_case(query.as_bytes()))
}

fn heading(title: &str) -> Element<'_, Message> {
    container(text(title).size(13))
        .padding([0, 10])
        .height(36)
        .align_y(iced::alignment::Vertical::Center)
        .width(Fill)
        .into()
}

pub(super) fn section(title: &str) -> Element<'_, Message> {
    container(text(title).size(12))
        .padding([5, 7])
        .width(Fill)
        .style(|_| theme::surface(theme::RAISED))
        .into()
}

pub(super) fn property<'a>(name: &'a str, value: &'a str) -> Element<'a, Message> {
    row![
        text(name).size(12).color(theme::MUTED),
        space::horizontal(),
        text(value).size(12),
    ].spacing(8).align_y(iced::alignment::Vertical::Center).into()
}

pub(super) fn kind_label(kind: Kind) -> &'static str {
    match kind {
        Kind::Damage => "Event",
        Kind::Health => "Variable",
        Kind::Subtract => "Math",
        Kind::SetHealth => "Function",
        Kind::Compare => "Logic",
        Kind::Branch => "Flow",
    }
}

impl Studio {
    pub(in crate::studio) fn catalog(&self, add: bool) -> Element<'_, Message> {
        let mut items = column![].spacing(5);
        for kind in Kind::ALL {
            if contains_ascii(kind.title(), &self.search) {
                let content = column![
                    text(kind.title()).size(13),
                    text(kind_label(kind)).size(11).color(theme::MUTED),
                ].spacing(2);
                items = items.push(
                    container(row![
                        Icon::Graph.view(theme::ACCENT),
                        content,
                        space::horizontal(),
                        icon_action(Icon::Plus, "", add.then_some(Message::Add(kind)), false, false),
                    ].spacing(7).align_y(iced::alignment::Vertical::Center))
                    .padding(6)
                    .style(theme::panel),
                );
            }
        }
        items.into()
    }

    pub(in crate::studio) fn project(&self) -> Element<'_, Message> {
        let mut tree = column![
            text("⌄  Graphs").size(12),
            container(icon_action(Icon::Graph, "Event Graph", Some(Message::Camera(crate::graph::CameraAction::FrameAll)), true, false)).padding([0, 10]),
            text("⌄  Nodes").size(12),
        ].spacing(5);
        for node in self.session.graph().nodes() {
            if contains_ascii(node.title(), &self.search) {
                tree = tree.push(
                    container(
                        flat(node.title(), Some(Message::Select(Some(node.id()))), self.selected == Some(node.id()))
                            .width(Fill),
                    ).padding([0, 10]),
                );
            }
        }
        for title in ["Functions", "Variables", "Signals", "Types", "Rust Modules"] {
            tree = tree.push(text(title).size(12).color(theme::MUTED));
        }
        tree = tree.push(line()).push(text("Node Catalog").size(12));
        tree = tree.push(self.catalog(true));
        let search = container(
            text_input("Search symbols…", &self.search)
                .on_input(Message::Search)
                .padding(7),
        ).padding([9, 10]);
        container(column![
            heading("◇  Project: Arhalies"),
            line(),
            search,
            scrollable(container(tree).padding([0, 8])).height(Fill),
            line(),
            container(row![
                icon_action(Icon::Gear, "", None, false, false),
                icon_action(Icon::Plus, "", None, false, false),
                icon_action(Icon::Layers, "", Some(Message::Right(RightTab::Palette)), false, false),
                space::horizontal(),
                flat("‹", Some(Message::Explorer), false),
            ].spacing(3)).padding(5),
        ]).width(LEFT_WIDTH).height(Fill).style(|_| theme::surface(theme::PANEL)).into()
    }

}
