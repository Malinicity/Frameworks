use super::property;
use crate::studio::view::{action, flat, icon_action, line};
use crate::studio::{DockTab, Message, Studio};
use crate::{icons::Icon, theme};
use iced::widget::{column, container, row, scrollable, space, text};
use iced::{Element, Fill};

const BOTTOM_HEIGHT: u32 = 250;

impl Studio {
    fn source_preview(&self) -> Element<'_, Message> {
        let mut lines = column![].spacing(3);
        let mono = iced::Font::with_name("Consolas");
        let initial =
            self.workspace.active == crate::studio::GraphTab::Event && self.workspace.is_initial();
        let mut index = 1_u32;
        let line = |number: u32, content: &'static str, color: iced::Color| {
            row![
                container(text(number).size(12).font(mono).color(theme::MUTED))
                    .width(38)
                    .align_x(iced::alignment::Horizontal::Right)
                    .padding([0, 12]),
                text(content).size(12).font(mono).color(color)
            ]
            .spacing(0)
        };
        let comment = iced::Color::from_rgb8(143, 155, 139);
        for content in [
            "// Frameworks · Rust source preview",
            "// Not compiled — native design reference",
        ] {
            lines = lines.push(line(index, content, comment));
            index += 1;
        }
        lines = lines.push(row![
            container(text(index).font(mono).size(12).color(theme::MUTED))
                .width(38)
                .align_x(iced::alignment::Horizontal::Right)
                .padding([0, 12]),
            text("// ").font(mono).size(12).color(comment),
            text(self.workspace.active.label())
                .font(mono)
                .size(12)
                .color(comment),
            text(" · revision ").font(mono).size(12).color(comment),
            text(self.workspace.revision())
                .font(mono)
                .size(12)
                .color(comment)
        ]);
        index += 1;
        if initial {
            for content in [
                "",
                "pub fn on_damage_received(&mut self, amount: f32) {",
                "    let current = self.health;",
                "    let new_health = (current - amount);",
                "    self.set_health(new_health);",
                "    if new_health <= 0.0 {",
                "        self.handle_death();",
                "    }",
                "}",
            ] {
                lines = lines.push(line(index, content, theme::TEXT));
                index += 1;
            }
        } else {
            lines = lines.push(line(
                index,
                "// Native lowering pending; current graph topology:",
                comment,
            ));
            index += 1;
            for node in self.session().graph().nodes() {
                lines = lines.push(row![
                    container(text(index).font(mono).size(12).color(theme::MUTED))
                        .width(38)
                        .align_x(iced::alignment::Horizontal::Right)
                        .padding([0, 12]),
                    text("// ").font(mono).size(12).color(comment),
                    text(node.title()).font(mono).size(12).color(comment)
                ]);
                index += 1;
            }
        }
        row![
            scrollable(container(lines).padding([10, 0]))
                .height(Fill)
                .width(Fill),
            container(space::vertical()).width(1).style(theme::divider),
            container(
                column![
                    text("Generated Rust").size(13),
                    property("Language", "Rust (GDExtension)"),
                    property("Target", "Godot 4.8"),
                    property("Mode", "AOT · design preview"),
                    row![
                        text("Revision").size(12).color(theme::MUTED),
                        space::horizontal(),
                        text(self.workspace.revision()).size(12)
                    ],
                    row![
                        text("State").size(12).color(theme::MUTED),
                        space::horizontal(),
                        text("Not compiled").size(12).color(theme::ACCENT)
                    ],
                    icon_action(Icon::Save, "Download preview", None, false, false),
                ]
                .spacing(8)
            )
            .width(239)
            .padding(12),
        ]
        .height(Fill)
        .into()
    }

    pub(in crate::studio) fn bottom(&self) -> Element<'_, Message> {
        let mut tabs = row![].spacing(3);
        for (tab, title, icon) in [
            (DockTab::Diagnostics, "Diagnostics (0)", Icon::Check),
            (DockTab::References, "Find References", Icon::Search),
            (DockTab::Source, "Generated Rust", Icon::Code),
            (DockTab::Debugger, "Debugger", Icon::Bug),
            (DockTab::Output, "Output", Icon::File),
        ] {
            tabs = tabs.push(icon_action(
                icon,
                title,
                Some(Message::Dock(tab)),
                self.dock == tab,
                false,
            ));
        }
        tabs = tabs.push(space::horizontal()).push(icon_action(
            Icon::Down,
            "",
            Some(Message::Diagnostics),
            false,
            false,
        ));
        let content: Element<'_, Message> = match self.dock {
            DockTab::Diagnostics => column![
                text(self.status).size(13),
                text("Structural validation is separate from language compilation.")
                    .size(12)
                    .color(theme::MUTED),
                action("Validate graph", Some(Message::Validate)),
            ]
            .spacing(9)
            .into(),
            DockTab::References => {
                let mut entries = column![text("Connected references").size(13)].spacing(7);
                for link in self.session().graph().edges().filter(|link| {
                    self.selection.binary_search(&link.from.node).is_ok()
                        || self.selection.binary_search(&link.to.node).is_ok()
                }) {
                    if let (Some(from), Some(to)) = (
                        self.session().graph().node(link.from.node),
                        self.session().graph().node(link.to.node),
                    ) {
                        entries = entries.push(
                            row![
                                flat(from.title(), Some(Message::Select(Some(from.id()))), false),
                                text("→").color(theme::MUTED),
                                flat(to.title(), Some(Message::Select(Some(to.id()))), false),
                            ]
                            .spacing(5),
                        );
                    }
                }
                scrollable(entries).height(Fill).width(Fill).into()
            }
            DockTab::Source => self.source_preview(),
            DockTab::Debugger => column![
                text("Debugger").size(14),
                text("No attached native debugger or running game.")
                    .size(12)
                    .color(theme::MUTED),
            ]
            .spacing(8)
            .into(),
            DockTab::Output => text(self.status).size(12).into(),
        };
        container(column![
            container(tabs)
                .padding([3, 7])
                .height(34)
                .align_y(iced::alignment::Vertical::Center),
            line(),
            container(content).height(Fill).width(Fill),
        ])
        .width(Fill)
        .height(BOTTOM_HEIGHT)
        .style(|_| theme::surface(theme::DOCK))
        .into()
    }
}
