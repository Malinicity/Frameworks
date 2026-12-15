use super::{Menu, Message, Studio};
use crate::{graph::GraphView, theme};
use iced::widget::{button, column, container, row, scrollable, space, text, text_input};
use iced::{Element, Fill};
use visual::graph::{Edit, Kind};

fn action<'a>(title: &'a str, message: Option<Message>) -> iced::widget::Button<'a, Message> {
    button(text(title).size(13))
        .padding([5, 9])
        .style(theme::control)
        .on_press_maybe(message)
}

impl Studio {
    fn menu_items(&self, menu: Menu) -> Element<'_, Message> {
        let selection = self.selected;
        let mut items = column![text(menu.label()).size(12).color(theme::ACCENT)].spacing(5);
        let commands: Vec<(&str, Option<Message>)> = match menu {
            Menu::File => vec![("Open · unavailable", None), ("Save · unavailable", None)],
            Menu::Edit => vec![
                ("Undo", self.session.can_undo().then_some(Message::Undo)),
                ("Redo", self.session.can_redo().then_some(Message::Redo)),
                ("Duplicate", selection.map(|_| Message::Duplicate)),
                ("Delete", selection.map(|_| Message::Delete)),
            ],
            Menu::Graph => Kind::ALL
                .iter()
                .map(|kind| (kind.title(), Some(Message::Add(*kind))))
                .collect(),
            Menu::Refactor => vec![
                ("Rename", selection.map(|_| Message::Rename)),
                ("Extract · unavailable", None),
            ],
            Menu::Build => vec![
                ("Validate structure", Some(Message::Validate)),
                ("Compile · unavailable", None),
            ],
            Menu::Debug => vec![
                ("Run · unavailable", None),
                ("Breakpoint · unavailable", None),
            ],
            Menu::View => vec![
                ("Project explorer", Some(Message::Explorer)),
                ("Inspector", Some(Message::Inspector)),
                ("Diagnostics", Some(Message::Diagnostics)),
            ],
            Menu::Tools => vec![
                ("Godot connection · unavailable", None),
                ("GAS_Core · unavailable", None),
            ],
            Menu::Help => vec![("About Frameworks", Some(Message::About))],
        };
        for (label, command) in commands {
            items = items.push(action(label, command).width(Fill));
        }
        container(items)
            .padding(8)
            .width(235)
            .style(theme::panel)
            .into()
    }

    fn project(&self) -> Element<'_, Message> {
        let mut nodes = column![text("EVENT GRAPH").size(11).color(theme::MUTED)].spacing(5);
        for node in self.session.graph().nodes() {
            nodes = nodes
                .push(action(node.title(), Some(Message::Select(Some(node.id())))).width(Fill));
        }
        let query = self.search.to_lowercase();
        let mut catalog = column![text("NODE CATALOG").size(11).color(theme::MUTED)].spacing(5);
        for kind in Kind::ALL {
            if kind.title().to_lowercase().contains(&query) {
                catalog = catalog.push(action(kind.title(), Some(Message::Add(kind))).width(Fill));
            }
        }
        container(
            column![
                text("Project: Arhalies").size(15),
                text_input("Search nodes", &self.search)
                    .on_input(Message::Search)
                    .padding(7),
                scrollable(column![nodes, catalog].spacing(18)).height(Fill),
            ]
            .spacing(12),
        )
        .padding(12)
        .width(245)
        .height(Fill)
        .style(theme::panel)
        .into()
    }

    fn details(&self) -> Element<'_, Message> {
        let mut fields = column![text("Inspector").size(15)].spacing(10);
        if let Some(node) = self.selected.and_then(|id| self.session.graph().node(id)) {
            fields = fields
                .push(text(node.kind().title()).size(13).color(theme::ACCENT))
                .push(text("Display name").size(12).color(theme::MUTED))
                .push(
                    text_input("Node name", &self.name)
                        .on_input(Message::Name)
                        .on_submit(Message::Rename)
                        .padding(7),
                )
                .push(action("Apply name", Some(Message::Rename)))
                .push(text(node.id().number().to_string()).size(12))
                .push(text("INPUTS").size(11).color(theme::MUTED));
            for (pin, ty) in node.kind().inputs() {
                fields = fields.push(
                    row![
                        text(pin.label()),
                        space::horizontal(),
                        text(ty.label()).color(theme::MUTED)
                    ]
                    .spacing(6),
                );
            }
            fields = fields.push(text("OUTPUTS").size(11).color(theme::MUTED));
            for (pin, ty) in node.kind().outputs() {
                fields = fields.push(
                    row![
                        text(pin.label()),
                        space::horizontal(),
                        text(ty.label()).color(theme::MUTED)
                    ]
                    .spacing(6),
                );
            }
            fields = fields
                .push(action("Duplicate node", Some(Message::Duplicate)))
                .push(action("Delete node", Some(Message::Delete)));
            for link in self
                .session
                .graph()
                .edges()
                .filter(|link| link.from.node == node.id() || link.to.node == node.id())
            {
                fields = fields.push(action(
                    "Disconnect link",
                    Some(Message::Commit(
                        self.session.revision(),
                        Edit::Disconnect(link.to),
                    )),
                ));
            }
        } else {
            fields = fields.push(
                text("Select a node to inspect its contract.")
                    .size(13)
                    .color(theme::MUTED),
            );
        }
        container(scrollable(fields))
            .padding(12)
            .width(280)
            .height(Fill)
            .style(theme::panel)
            .into()
    }

    pub(super) fn view(&self) -> Element<'_, Message> {
        let mut menu_bar =
            row![text("Frameworks | Arhalies").size(15).color(theme::ACCENT)].spacing(6);
        for menu in Menu::ALL {
            menu_bar = menu_bar.push(action(menu.label(), Some(Message::Menu(menu))));
        }
        let toolbar = row![
            action("Save", None),
            action("Undo", self.session.can_undo().then_some(Message::Undo)),
            action("Redo", self.session.can_redo().then_some(Message::Redo)),
            action("Validate", Some(Message::Validate)),
            action("Run", None),
            space::horizontal(),
            text("Godot 4.8 · disconnected")
                .size(12)
                .color(theme::MUTED),
        ]
        .spacing(8);
        let graph: Element<'_, Message> = GraphView {
            graph: self.session.graph(),
            revision: self.session.revision(),
            selected: self.selected,
        }
        .into();
        let mut central = column![
            row![
                text("Event Graph").size(14).color(theme::ACCENT),
                space::horizontal(),
                text("Wheel: zoom · Middle: pan · Esc: cancel")
                    .size(11)
                    .color(theme::MUTED)
            ],
            graph,
        ]
        .spacing(8)
        .width(Fill)
        .height(Fill);
        if self.diagnostics {
            central = central.push(
                container(
                    column![
                        text("Diagnostics").size(13).color(theme::ACCENT),
                        text(self.status).size(13),
                        text("Native compilation and live debugging are not available yet.")
                            .size(12)
                            .color(theme::MUTED),
                    ]
                    .spacing(6),
                )
                .padding(12)
                .height(100)
                .width(Fill)
                .style(theme::panel),
            );
        }
        let mut workspace = row![].spacing(7).height(Fill);
        if self.explorer {
            workspace = workspace.push(self.project());
        }
        workspace = workspace.push(central);
        if self.inspector {
            workspace = workspace.push(self.details());
        }
        let workspace: Element<'_, Message> = if let Some(menu) = self.menu {
            // Menus use real command admission; overlay, not a second view model.
            iced::widget::stack![
                workspace,
                container(self.menu_items(menu))
                    .padding(8)
                    .align_x(iced::alignment::Horizontal::Left),
            ]
            .into()
        } else {
            workspace.into()
        };
        container(
            column![
                menu_bar,
                toolbar,
                workspace,
                row![
                    text("Arhalies · Debug · Rust").size(12).color(theme::MUTED),
                    space::horizontal(),
                    text(self.status).size(12)
                ],
            ]
            .spacing(8),
        )
        .padding(8)
        .width(Fill)
        .height(Fill)
        .into()
    }
}
