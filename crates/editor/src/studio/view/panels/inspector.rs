use super::flow::shape;
use super::listen::joined;
use super::section;
use crate::access::button;
use crate::studio::resize::Edge;
use crate::studio::view::{chip, icon_action, line};
use crate::studio::{Message, RightTab, Studio};
use crate::uniform::uniform;
use crate::{icons::Icon, theme};
use iced::widget::{checkbox, column, container, row, scrollable, space, text, text_input};
use iced::{Element, Fill};
use visual::graph::{DataType, Kind, ValueType};

const RIGHT_WIDTH: u32 = 310;
/// The width of every label, so that all controls start at one x.
const LABEL: u32 = 104;
/// The width of the type of a pin, so that what follows it starts at one x.
const PIN_TYPE: u32 = 72;

/// A label and its control, which starts and ends where all the others do.
pub(super) fn field<'a>(
    name: &'a str,
    content: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    row![
        text(name)
            .size(12)
            .color(theme::colors().muted)
            .width(LABEL)
            .wrapping(text::Wrapping::WordOrGlyph),
        container(content).width(Fill)
    ]
    .spacing(10)
    .align_y(iced::alignment::Vertical::Center)
    .into()
}

/// A button alone on its line fills it and centres its words, as the cells of a
/// block do.
pub(super) fn wide(button: crate::access::Button<'_>) -> Element<'_, Message> {
    uniform([button]).fill().into()
}

/// A pin: its name, its type and what stands for its value, each in a column.
fn pin_row<'a>(
    name: &'a str,
    ty: impl Into<Element<'a, Message>>,
    value: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    let held = row![container(ty).width(PIN_TYPE), container(value).width(Fill)];
    field(
        name,
        held.spacing(6).align_y(iced::alignment::Vertical::Center),
    )
}

fn color(ty: ValueType) -> iced::Color {
    match ty {
        ValueType::Execution => theme::colors().text,
        ValueType::FLOAT => theme::colors().data,
        ValueType::INTEGER => theme::colors().green,
        ValueType::BOOLEAN => theme::colors().red,
        ValueType::TEXT => theme::colors().string,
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
                field("Name", crate::access::field("Frame name", text_input("Frame name", &self.name).id(crate::studio::keys::NAME_ID).on_input(Message::Name).on_submit(Message::Rename).padding([6,8]).size(12).width(Fill))),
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
                field(
                    "Name",
                    text(self.workspace.label(self.workspace.active)).size(12)
                ),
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
                button(text("↗").size(13))
                    .padding([3, 8])
                    .style(theme::control)
                    .name("Go to definition")
                    .on_press(Message::Declare(crate::studio::declare::Act::Definition)),
            ]
            .spacing(10)
            .align_y(iced::alignment::Vertical::Center),
            section("General"),
            field("Type", text(node.kind().category()).size(12)),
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
                        .width(Fill)
                )
            ),
            self.name_feedback(),
            column(switch.into_iter().chain(development)).spacing(10),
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
            let mut actions = uniform([chip("Promote", promote, false)]).spacing(2.0);
            if let ValueType::Data(DataType::Struct(_)) = spec.ty {
                let split = Some(Message::Declare(Act::Split(endpoint, output)));
                actions = actions.push(chip("Split", split, false));
            }
            Element::from(actions.fill())
        };
        for spec in node.inputs() {
            let (pin, ty) = (&spec.pin, &spec.ty);
            let linked = self
                .session()
                .graph()
                .edges()
                .any(|link| link.to.node == node.id() && link.to.pin == *pin);
            let shown = text(ty.label())
                .size(10)
                .color(theme::colors().data)
                .wrapping(text::Wrapping::WordOrGlyph);
            fields = fields.push(pin_row(
                spec.label(),
                container(shown)
                    .padding([2, 4])
                    .width(Fill)
                    .align_x(iced::alignment::Horizontal::Center)
                    .style(theme::panel),
                match *ty {
                    ValueType::Execution => {
                        Element::from(text("●").size(11).color(theme::colors().muted))
                    }
                    _ if linked => text("Connected")
                        .size(11)
                        .color(theme::colors().muted)
                        .into(),
                    _ => promote(spec, false),
                },
            ));
            if let Some(value) = self.given_row(node, spec).filter(|_| !linked) {
                fields = fields.push(field("", value));
            }
        }
        if node.inputs().is_empty() {
            fields = fields.push(text("No inputs").size(12).color(theme::colors().muted));
        }
        fields = fields.push(section("Outputs"));
        for spec in node.outputs() {
            fields = fields.push(pin_row(
                spec.label(),
                row![
                    text("●").size(10).color(color(spec.ty)),
                    text(spec.ty.label())
                        .size(12)
                        .color(color(spec.ty))
                        .wrapping(text::Wrapping::WordOrGlyph),
                ]
                .spacing(4)
                .align_y(iced::alignment::Vertical::Center),
                if spec.ty == ValueType::Execution {
                    Element::from(space::horizontal().width(0))
                } else {
                    promote(spec, true)
                },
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
        let graph = self.workspace.active.graph();
        let findings = self.declarations.findings();
        let reported = findings
            .iter()
            .any(|finding| finding.graph == graph && finding.node == Some(node.id()));
        let (validation, color) = if reported {
            ("Review", theme::colors().red)
        } else {
            ("Editable", theme::colors().green)
        };
        fields
            .push(text(description).size(12).color(theme::colors().muted))
            .push(section("State"))
            .push(field("Validation", text(validation).size(12).color(color)))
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
        // Each tab takes a third and centres its icon and word there.
        let tab = |icon: Icon, label: &'static str, shown: RightTab| {
            let active = self.right == shown;
            let button = icon_action(icon, label, Some(Message::Right(shown)), active, false);
            wide(button.style(theme::tab(active)))
        };
        let tabs = row![
            tab(Icon::Layers, "Inspector", RightTab::Inspector),
            tab(Icon::Grid, "Palette", RightTab::Palette),
            tab(Icon::Book, "Library", RightTab::Library),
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
