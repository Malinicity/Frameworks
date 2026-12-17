use super::{flat, icon_action, line};
mod dock;
mod inspector;

use crate::studio::symbols::{Group, Symbol};
use crate::studio::{Message, RightTab, Studio};
use crate::{icons::Icon, theme};
use iced::widget::{button, column, container, row, scrollable, space, text, text_input};
use iced::{Element, Fill};
use visual::graph::Kind;

const LEFT_WIDTH: u32 = 258;

fn contains_ascii(text: &str, query: &str) -> bool {
    query.is_empty()
        || text
            .as_bytes()
            .windows(query.len())
            .any(|word| word.eq_ignore_ascii_case(query.as_bytes()))
}

pub(super) fn section(title: &str) -> Element<'_, Message> {
    container(text(title).size(12))
        .padding([5, 7])
        .width(Fill)
        .style(theme::panel)
        .into()
}

pub(super) fn property<'a>(name: &'a str, value: &'a str) -> Element<'a, Message> {
    row![
        text(name).size(12).color(theme::MUTED),
        space::horizontal(),
        text(value).size(12),
    ]
    .spacing(10)
    .align_y(iced::alignment::Vertical::Center)
    .into()
}

pub(super) fn kind_label(kind: Kind) -> &'static str {
    match kind {
        Kind::Damage => "Event",
        Kind::Health => "Variable",
        Kind::Subtract | Kind::Add | Kind::Multiply | Kind::Constant => "Math",
        Kind::SetHealth | Kind::Death | Kind::Function => "Function",
        Kind::Compare | Kind::Boolean => "Logic",
        Kind::Branch => "Flow",
        Kind::Print => "Debug",
        Kind::Delay => "Async",
        Kind::Reroute => "Layout",
        Kind::Macro => "Macro",
    }
}

fn glyph(group: Group) -> Icon {
    match group {
        Group::Graphs => Icon::Graph,
        Group::Functions => Icon::Code,
        Group::Variables => Icon::Cube,
        Group::Signals => Icon::Graph,
        Group::Types => Icon::Layers,
        Group::Modules => Icon::Code,
    }
}

fn tree_item(
    label: &str,
    icon: Icon,
    color: iced::Color,
    message: Message,
    selected: bool,
) -> Element<'_, Message> {
    button(
        row![icon.view(color), text(label).size(12)]
            .spacing(7)
            .align_y(iced::alignment::Vertical::Center),
    )
    .padding([5, 8])
    .width(Fill)
    .height(29)
    .style(if selected {
        theme::selected
    } else {
        theme::flat
    })
    .on_press(message)
    .into()
}

fn catalog_item(
    label: &'static str,
    category: &'static str,
    message: Option<Message>,
) -> Element<'static, Message> {
    button(
        row![
            Icon::Graph.view(theme::ACCENT),
            text(label).size(12),
            space::horizontal(),
            text(category).size(11).color(theme::MUTED),
        ]
        .spacing(7)
        .align_y(iced::alignment::Vertical::Center),
    )
    .padding(8)
    .width(Fill)
    .style(theme::control)
    .on_press_maybe(message)
    .into()
}

impl Studio {
    pub(in crate::studio) fn catalog(&self, add: bool) -> Element<'_, Message> {
        let mut items = column![].spacing(4);
        for kind in Kind::ALL {
            if kind == Kind::Function
                && (contains_ascii("Comment", &self.search)
                    || contains_ascii("Layout", &self.search))
            {
                items = items.push(catalog_item(
                    "Comment",
                    "Layout",
                    add.then_some(Message::AddFrame),
                ));
            }
            if contains_ascii(kind.title(), &self.search)
                || contains_ascii(kind_label(kind), &self.search)
            {
                items = items.push(catalog_item(
                    kind.title(),
                    kind_label(kind),
                    add.then_some(Message::Add(kind)),
                ));
            }
        }
        items.into()
    }

    /// Graphs are real content, so their count follows the open documents.
    fn group_count(&self, group: Group) -> Element<'_, Message> {
        if group != Group::Graphs {
            return space::horizontal().width(0).into();
        }
        let count: usize = self
            .workspace
            .documents()
            .iter()
            .map(|document| document.graphs().count())
            .sum();
        row![text("(").size(12), text(count).size(12), text(")").size(12)].into()
    }

    pub(in crate::studio) fn project(&self) -> Element<'_, Message> {
        let mut tree = column![].spacing(9);
        for group in Group::ALL {
            let expanded = self.collapsed & group.bit() == 0;
            let mut entries = column![
                button(
                    row![
                        text(if expanded { "⌄" } else { "›" }).size(13),
                        glyph(group).view(theme::MUTED),
                        text(group.label()).size(12),
                        self.group_count(group),
                        space::horizontal(),
                    ]
                    .spacing(7)
                    .align_y(iced::alignment::Vertical::Center)
                )
                .padding([5, 6])
                .width(Fill)
                .style(theme::flat)
                .on_press(Message::ToggleGroup(group)),
            ];
            if expanded {
                if group == Group::Graphs {
                    for document in self.workspace.documents() {
                        entries = entries.push(document_row(document));
                        for (tab, name) in document.graphs() {
                            if contains_ascii(name, &self.search) {
                                entries = entries.push(
                                    container(tree_item(
                                        name,
                                        glyph(group),
                                        theme::ACCENT,
                                        Message::OpenGraph(tab),
                                        tab == self.workspace.active,
                                    ))
                                    .padding(iced::Padding {
                                        left: 34.0,
                                        ..Default::default()
                                    }),
                                );
                            }
                        }
                    }
                } else {
                    for (index, label) in group.symbols().iter().enumerate() {
                        if contains_ascii(label, &self.search) {
                            entries = entries.push(
                                container(tree_item(
                                    label,
                                    glyph(group),
                                    if group == Group::Variables {
                                        theme::GREEN
                                    } else {
                                        theme::ACCENT
                                    },
                                    Message::InspectSymbol(Symbol { group, index }),
                                    false,
                                ))
                                .padding(iced::Padding {
                                    left: 20.0,
                                    ..Default::default()
                                }),
                            );
                        }
                    }
                }
            }
            tree = tree.push(entries);
        }
        let search = container(
            row![
                Icon::Search.view(theme::MUTED),
                text_input("Search symbols…", &self.search)
                    .id(crate::studio::keys::SEARCH_ID)
                    .on_input(Message::Search)
                    .padding([6, 0])
                    .size(12),
                text("Ctrl+K").size(10).color(theme::MUTED),
            ]
            .spacing(6)
            .align_y(iced::alignment::Vertical::Center),
        )
        .padding([9, 10]);
        container(column![
            container(
                row![
                    Icon::Layers.view(theme::TEXT),
                    text("Project: Arhalies").size(13),
                    space::horizontal(),
                    flat("···", None, false),
                ]
                .spacing(8)
                .align_y(iced::alignment::Vertical::Center)
            )
            .height(35)
            .padding([0, 10])
            .align_y(iced::alignment::Vertical::Center),
            line(),
            search,
            scrollable(container(tree).padding([9, 6])).height(Fill),
            line(),
            container(
                row![
                    icon_action(Icon::Gear, "", None, false, false),
                    icon_action(Icon::Plus, "", None, false, false),
                    icon_action(
                        Icon::Layers,
                        "",
                        Some(Message::Right(RightTab::Palette)),
                        false,
                        false
                    ),
                    space::horizontal(),
                    flat("‹", Some(Message::Explorer), false),
                ]
                .spacing(5)
            )
            .padding(6),
        ])
        .width(LEFT_WIDTH)
        .height(Fill)
        .style(|_| theme::surface(theme::PANEL))
        .into()
    }
}

/// Explorer heading of one open document: name and unsaved marker.
fn document_row(document: &crate::studio::workspace::Document) -> Element<'_, Message> {
    let mut content = row![text(document.name()).size(11).color(theme::MUTED)].spacing(6);
    if document.is_dirty() {
        content = content.push(text("●").size(9).color(theme::ACCENT));
    }
    container(content)
        .padding(iced::Padding {
            left: 20.0,
            top: 3.0,
            ..Default::default()
        })
        .into()
}
