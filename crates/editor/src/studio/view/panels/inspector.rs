use super::{kind_label, property, section};
use crate::studio::view::{icon_action, line};
use crate::studio::{Message, RightTab, Studio};
use crate::{icons::Icon, theme};
use iced::widget::{
    checkbox, column, container, pick_list, row, scrollable, space, text, text_input,
};
use iced::{Element, Fill};
use visual::graph::{Kind, Target, ValueType};

const RIGHT_WIDTH: u32 = 310;

fn field<'a>(name: &'a str, content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    row![
        text(name).size(12).color(theme::colors().muted),
        space::horizontal(),
        content.into()
    ]
    .spacing(10)
    .align_y(iced::alignment::Vertical::Center)
    .into()
}

fn color(ty: ValueType) -> iced::Color {
    match ty {
        ValueType::Execution => theme::colors().text,
        ValueType::Float => theme::colors().data,
        ValueType::Boolean => theme::colors().red,
        ValueType::Text => theme::colors().accent,
    }
}

impl Studio {
    fn name_feedback(&self) -> Element<'_, Message> {
        match self.name_error {
            Some(error) => text(error.message())
                .size(12)
                .color(theme::colors().red)
                .into(),
            None => space::vertical().height(0).into(),
        }
    }

    fn inspector_content(&self) -> Element<'_, Message> {
        if let Some(frame) = self
            .selected_frame
            .and_then(|id| self.session().graph().frame(id))
        {
            return column![
                text(frame.title()).size(16).wrapping(text::Wrapping::WordOrGlyph),
                section("⌄  Comment Frame"),
                field("Name", text_input("Frame name", &self.name).id(crate::studio::keys::NAME_ID).on_input(Message::Name).on_submit(Message::Rename).padding([6,8]).size(12).width(168)),
                self.name_feedback(),
                field("Width", text(frame.rect().width()).size(12)),
                field("Height", text(frame.rect().height()).size(12)),
                field("Members", text(self.session().graph().frame_members(frame.id()).count()).size(12)),
                text("Drag the header to move the frame and its members. Drag the lower right corner to resize.").size(12).color(theme::colors().muted),
            ].spacing(10).into();
        }
        if self.selection.len() > 1 {
            return column![
                section("⌄  Selection"),
                field("Nodes", text(self.selection.len()).size(12)),
                text("Group actions are available in Edit and Graph.")
                    .size(12)
                    .color(theme::colors().muted),
            ]
            .spacing(10)
            .into();
        }
        if let Some(symbol) = self.symbol {
            return column![
                section(symbol.group.label()),
                text(symbol.label().map_or("Unknown symbol", |name| name)).size(14),
                text("Sample project descriptor · native binding unavailable.")
                    .size(12)
                    .color(theme::colors().muted),
            ]
            .spacing(10)
            .into();
        }
        let Some(node) = self
            .selected()
            .and_then(|id| self.session().graph().node(id))
        else {
            return column![
                section("⌄  Graph"),
                property("Name", self.workspace.label(self.workspace.active)),
                field(
                    "Nodes",
                    text(self.session().graph().nodes().count()).size(12)
                ),
                field(
                    "Connections",
                    text(self.session().graph().edges().count()).size(12)
                ),
                field("Revision", text(self.workspace.revision()).size(12)),
                text("Select a node to inspect its typed contract.")
                    .size(12)
                    .color(theme::colors().muted),
            ]
            .spacing(9)
            .into();
        };
        let props = node.properties();
        let mut fields = column![
            row![
                container(Icon::Layers.view(theme::colors().accent))
                    .width(32)
                    .height(32)
                    .align_x(iced::alignment::Horizontal::Center)
                    .align_y(iced::alignment::Vertical::Center)
                    .style(theme::panel),
                column![
                    text(node.title())
                        .size(16)
                        .wrapping(text::Wrapping::WordOrGlyph),
                    text(kind_label(node.kind()))
                        .size(11)
                        .color(theme::colors().muted)
                ]
                .spacing(3)
                .width(Fill),
                text("↗").size(13).color(theme::colors().muted),
            ]
            .spacing(10)
            .align_y(iced::alignment::Vertical::Center),
            section("⌄  General"),
            property("Type", kind_label(node.kind())),
            field(
                "Name",
                text_input("Node name", &self.name)
                    .id(crate::studio::keys::NAME_ID)
                    .on_input(Message::Name)
                    .on_submit(Message::Rename)
                    .padding([6, 8])
                    .size(12)
                    .width(168)
            ),
            self.name_feedback(),
            field(
                "Target",
                pick_list(Target::ALL, Some(props.target), Message::SetTarget)
                    .text_size(12)
                    .width(168)
            ),
            field(
                "Enabled",
                checkbox(props.enabled)
                    .on_toggle(Message::SetEnabled)
                    .size(14)
            ),
            section("⌄  Inputs"),
        ]
        .spacing(10);
        for (pin, ty) in node.kind().inputs() {
            let linked = self
                .session()
                .graph()
                .edges()
                .any(|link| link.to.node == node.id() && link.to.pin == *pin);
            fields = fields.push(
                row![
                    text(pin.label()).size(12).color(theme::colors().muted),
                    space::horizontal(),
                    container(text(ty.label()).size(10).color(theme::colors().data))
                        .padding([2, 4])
                        .style(theme::panel),
                    space::horizontal(),
                    text(if *ty == ValueType::Execution {
                        "●"
                    } else if linked {
                        "Connected"
                    } else {
                        "Default not editable"
                    })
                    .size(11)
                    .color(theme::colors().muted),
                ]
                .spacing(6)
                .align_y(iced::alignment::Vertical::Center),
            );
        }
        if node.kind().inputs().is_empty() {
            fields = fields.push(text("No inputs").size(12).color(theme::colors().muted));
        }
        fields = fields.push(section("⌄  Outputs"));
        for (pin, ty) in node.kind().outputs() {
            fields = fields.push(field(
                pin.label(),
                row![
                    text("●").size(10).color(color(*ty)),
                    text(ty.label()).size(12).color(color(*ty))
                ]
                .spacing(4),
            ));
        }
        fields = fields.push(section("⌄  Documentation"));
        let description = match node.kind() {
            Kind::Damage => "Entry point for the damage-received event.",
            Kind::Health => "Reads the current character health as an f32 value.",
            Kind::Subtract => "Subtracts B from A. Evaluated on demand through its data output.",
            Kind::SetHealth => {
                "Sets the current health value of the character. Value is a typed f32 input."
            }
            Kind::Compare => "Compares A with B and returns a Boolean.",
            Kind::Branch => "Executes the True or False output according to the Boolean condition.",
            Kind::Death => "Invokes the character death handler.",
            Kind::Constant => "Provides a typed floating-point literal.",
            Kind::Boolean => "Provides a Boolean literal.",
            _ => "Typed graph operation exposed to the Rust authoring model.",
        };
        let references = self
            .session()
            .graph()
            .edges()
            .filter(|link| link.from.node == node.id() || link.to.node == node.id())
            .count();
        fields
            .push(text(description).size(12).color(theme::colors().muted))
            .push(
                text("Preview contract. Native lowering is not implemented.")
                    .size(11)
                    .color(theme::colors().muted),
            )
            .push(section("⌄  State"))
            .push(field(
                "Validation",
                text("Editable").size(12).color(theme::colors().green),
            ))
            .push(field("References", text(references).size(12)))
            .push(field(
                "Breakpoint",
                checkbox(props.breakpoint)
                    .size(14)
                    .on_toggle(Message::SetBreakpoint),
            ))
            .push(section("⌄  Metadata"))
            .push(field(
                "Stable ID",
                row![text("n").size(12), text(node.id().number() + 1).size(12)],
            ))
            .push(field(
                "Position",
                row![
                    text(node.position().x()).size(12),
                    text(", ").size(12),
                    text(node.position().y()).size(12)
                ],
            ))
            .push(field("Revision", text(self.workspace.revision()).size(12)))
            .into()
    }

    pub(in crate::studio) fn details(&self) -> Element<'_, Message> {
        let tabs = row![
            icon_action(
                Icon::Layers,
                "Inspector",
                Some(Message::Right(RightTab::Inspector)),
                self.right == RightTab::Inspector,
                false
            )
            .width(Fill),
            icon_action(
                Icon::Grid,
                "Palette",
                Some(Message::Right(RightTab::Palette)),
                self.right == RightTab::Palette,
                false
            )
            .width(Fill),
            icon_action(
                Icon::Book,
                "Library",
                Some(Message::Right(RightTab::Library)),
                self.right == RightTab::Library,
                false
            )
            .width(Fill),
        ]
        .spacing(2);
        let content = match self.right {
            RightTab::Inspector => self.inspector_content(),
            RightTab::Palette | RightTab::Library => column![
                text_input("Search nodes…", &self.search)
                    .id(crate::studio::keys::PALETTE_ID)
                    .on_input(Message::Search)
                    .padding(6),
                self.catalog(true),
            ]
            .spacing(8)
            .into(),
        };
        container(column![
            container(tabs).padding([3, 5]),
            line(),
            scrollable(container(content).padding([8, 10])).height(Fill),
        ])
        .width(RIGHT_WIDTH)
        .height(Fill)
        .style(|_| theme::surface(theme::colors().panel))
        .into()
    }
}
