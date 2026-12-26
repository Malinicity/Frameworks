use super::flow::shape;
use super::listen::joined;
use super::{property, section};
use crate::studio::resize::Edge;
use crate::studio::view::{chip, icon_action, line};
use crate::studio::{Message, RightTab, Studio};
use crate::{icons::Icon, theme};
use iced::widget::{checkbox, column, container, row, scrollable, space, text, text_input};
use iced::{Element, Fill};
use visual::graph::{DataType, Kind, ValueType};

const RIGHT_WIDTH: u32 = 310;

pub(super) fn field<'a>(
    name: &'a str,
    content: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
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
        ValueType::FLOAT => theme::colors().data,
        ValueType::INTEGER => theme::colors().green,
        ValueType::BOOLEAN => theme::colors().red,
        ValueType::TEXT => theme::colors().accent,
        ValueType::Data(_) => crate::graph::tint(ty),
        ValueType::Unknown => theme::colors().muted,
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
                section("Comment Frame"),
                field("Name", crate::access::field("Frame name", text_input("Frame name", &self.name).id(crate::studio::keys::NAME_ID).on_input(Message::Name).on_submit(Message::Rename).padding([6,8]).size(12).width(168))),
                self.name_feedback(),
                field("Width", text(frame.rect().width()).size(12)),
                field("Height", text(frame.rect().height()).size(12)),
                field("Members", text(self.session().graph().frame_members(frame.id()).count()).size(12)),
                text("Drag the header to move the frame and its members. Drag the lower right corner to resize.").size(12).color(theme::colors().muted),
            ].spacing(10).into();
        }
        if self.selection.len() > 1 {
            return column![
                section("Selection"),
                field("Nodes", text(self.selection.len()).size(12)),
                text("Group actions are available in Edit and Graph.")
                    .size(12)
                    .color(theme::colors().muted),
            ]
            .spacing(10)
            .into();
        }
        if let Some(form) = self.declaration_form() {
            return form;
        }
        let Some(node) = self
            .selected()
            .and_then(|id| self.session().graph().node(id))
        else {
            return column![
                section("Graph"),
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
                self.document_form(),
                text("Select a node to inspect its typed contract.")
                    .size(12)
                    .color(theme::colors().muted),
            ]
            .spacing(9)
            .into();
        };
        let props = node.properties();
        // Only what execution can pass over can be left out of a run.
        let switch = (node.is_passable() || !props.enabled).then(|| {
            field(
                "Enabled",
                crate::access::check(
                    "Enabled",
                    props.enabled,
                    Some(Message::SetEnabled(!props.enabled)),
                    checkbox(props.enabled)
                        .on_toggle(Message::SetEnabled)
                        .size(14),
                ),
            )
        });
        let development = (node.is_passable() || props.development).then(|| {
            field(
                "Development only",
                crate::access::check(
                    "Development only",
                    props.development,
                    Some(Message::SetDevelopment(!props.development)),
                    checkbox(props.development)
                        .on_toggle(Message::SetDevelopment)
                        .size(14),
                ),
            )
        });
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
                    text(node.kind().category())
                        .size(11)
                        .color(theme::colors().muted)
                ]
                .spacing(3)
                .width(Fill),
                text("↗").size(13).color(theme::colors().muted),
            ]
            .spacing(10)
            .align_y(iced::alignment::Vertical::Center),
            section("General"),
            property("Type", node.kind().category()),
            field(
                "Name",
                crate::access::field(
                    "Node name",
                    text_input("Node name", &self.name)
                        .id(crate::studio::keys::NAME_ID)
                        .on_input(Message::Name)
                        .on_submit(Message::Rename)
                        .padding([6, 8])
                        .size(12)
                        .width(168)
                )
            ),
            self.name_feedback(),
            column(switch.into_iter().chain(development)),
            self.node_declaration(node),
            match (node.kind(), self.workspace.document()) {
                (Kind::Listen(link), Some(held)) if link.takes_method() => {
                    joined(held.authoring(), link)
                }
                (kind, _) => shape(kind),
            },
            section("Inputs"),
        ]
        .spacing(10);
        let promote = |spec: &visual::graph::PinSpec, output| {
            use crate::studio::declare::Act;
            let endpoint = visual::graph::Endpoint {
                node: node.id(),
                pin: spec.pin,
            };
            let promote = Some(Message::Declare(Act::Promote(endpoint, output)));
            let mut actions = row![chip("Promote", promote, false)].spacing(2);
            if let ValueType::Data(DataType::Struct(_)) = spec.ty {
                let split = Some(Message::Declare(Act::Split(endpoint, output)));
                actions = actions.push(chip("Split", split, false));
            }
            Element::from(actions)
        };
        for spec in node.inputs() {
            let (pin, ty) = (&spec.pin, &spec.ty);
            let linked = self
                .session()
                .graph()
                .edges()
                .any(|link| link.to.node == node.id() && link.to.pin == *pin);
            fields = fields.push(
                row![
                    text(spec.label()).size(12).color(theme::colors().muted),
                    space::horizontal(),
                    container(text(ty.label()).size(10).color(theme::colors().data))
                        .padding([2, 4])
                        .style(theme::panel),
                    space::horizontal(),
                    match *ty {
                        ValueType::Execution =>
                            Element::from(text("●").size(11).color(theme::colors().muted)),
                        _ if linked => text("Connected")
                            .size(11)
                            .color(theme::colors().muted)
                            .into(),
                        _ => promote(spec, false),
                    },
                ]
                .spacing(6)
                .align_y(iced::alignment::Vertical::Center),
            );
            if let Some(value) = self.given_row(node, spec).filter(|_| !linked) {
                fields = fields.push(value);
            }
        }
        if node.inputs().is_empty() {
            fields = fields.push(text("No inputs").size(12).color(theme::colors().muted));
        }
        fields = fields.push(section("Outputs"));
        for spec in node.outputs() {
            fields = fields.push(field(
                spec.label(),
                row![
                    text("●").size(10).color(color(spec.ty)),
                    text(spec.ty.label()).size(12).color(color(spec.ty)),
                    if spec.ty == ValueType::Execution {
                        Element::from(space::horizontal().width(0))
                    } else {
                        promote(spec, true)
                    },
                ]
                .spacing(4)
                .align_y(iced::alignment::Vertical::Center),
            ));
        }
        fields = fields.push(section("Documentation"));
        let description = node.kind().description();
        let references = self
            .session()
            .graph()
            .edges()
            .filter(|link| link.from.node == node.id() || link.to.node == node.id())
            .count();
        fields
            .push(text(description).size(12).color(theme::colors().muted))
            .push(section("State"))
            .push(field(
                "Validation",
                text("Editable").size(12).color(theme::colors().green),
            ))
            .push(field("References", text(references).size(12)))
            .push(field(
                "Breakpoint",
                crate::access::check(
                    "Breakpoint",
                    props.breakpoint,
                    Some(Message::SetBreakpoint(!props.breakpoint)),
                    checkbox(props.breakpoint)
                        .size(14)
                        .on_toggle(Message::SetBreakpoint),
                ),
            ))
            .push(section("Metadata"))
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
            .width(Fill)
            .style(theme::tab(self.right == RightTab::Inspector)),
            icon_action(
                Icon::Grid,
                "Palette",
                Some(Message::Right(RightTab::Palette)),
                self.right == RightTab::Palette,
                false
            )
            .width(Fill)
            .style(theme::tab(self.right == RightTab::Palette)),
            icon_action(
                Icon::Book,
                "Library",
                Some(Message::Right(RightTab::Library)),
                self.right == RightTab::Library,
                false
            )
            .width(Fill)
            .style(theme::tab(self.right == RightTab::Library)),
        ]
        .spacing(2);
        let content = match self.right {
            RightTab::Inspector => self.inspector_content(),
            RightTab::Palette | RightTab::Library => column![
                crate::access::field(
                    "Search nodes",
                    text_input("Search nodes…", &self.search)
                        .id(crate::studio::keys::PALETTE_ID)
                        .on_input(Message::Search)
                        .on_submit(Message::AddFirst)
                        .padding(6)
                ),
                self.catalog(true),
            ]
            .spacing(8)
            .into(),
        };
        // Palette and Library keep the place of the line and say nothing in it.
        let refusal = match self.right {
            RightTab::Inspector => self.refusal_line(),
            RightTab::Palette | RightTab::Library => container(column![]).into(),
        };
        container(column![
            container(tabs).padding([3, 5]),
            line(),
            refusal,
            scrollable(container(content).padding([8, 10]))
                .id(crate::studio::SIDE_SCROLL_ID)
                .height(Fill),
        ])
        .width(self.sizes.of(Edge::Right, RIGHT_WIDTH))
        .height(Fill)
        .style(|_| theme::surface(theme::colors().panel))
        .into()
    }
}
