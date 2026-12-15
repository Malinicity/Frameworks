use super::{kind_label, property, section};
use crate::studio::view::{action, icon_action, line};
use crate::studio::{Message, RightTab, Studio};
use crate::{icons::Icon, theme};
use iced::widget::{column, container, row, scrollable, space, text, text_input};
use iced::{Element, Fill};
use visual::graph::{Edit, Kind, ValueType};

const RIGHT_WIDTH: u32 = 310;

impl Studio {
    fn inspector_content(&self) -> Element<'_, Message> {
        let Some(node) = self.selected.and_then(|id| self.session.graph().node(id)) else {
            return column![
                section("Graph"),
                property("Name", "Event Graph"),
                text("Select a node to inspect its typed contract.").size(12).color(theme::MUTED),
            ].spacing(9).into();
        };
        let mut fields = column![
            row![
                container(Icon::Layers.view(theme::ACCENT)).padding(7).style(theme::panel),
                column![
                    text(node.title()).size(16),
                    text(kind_label(node.kind())).size(11).color(theme::MUTED),
                ].spacing(3),
            ].spacing(9).align_y(iced::alignment::Vertical::Center),
            section("⌄  General"),
            property("Type", kind_label(node.kind())),
            property("Target", "Sample graph"),
            text("Name").size(12).color(theme::MUTED),
            text_input("Node name", &self.name).on_input(Message::Name).on_submit(Message::Rename).padding(6),
            action("Apply name", Some(Message::Rename)),
            section("⌄  Inputs"),
        ].spacing(8);
        for (pin, ty) in node.kind().inputs() {
            let linked = self.session.graph().edges().any(|link| link.to.node == node.id() && link.to.pin == *pin);
            let color = match ty {
                ValueType::Execution => theme::TEXT,
                ValueType::Float => theme::DATA,
                ValueType::Boolean => theme::RED,
            };
            fields = fields.push(row![
                text("●").size(11).color(color),
                text(pin.label()).size(12),
                text(ty.label()).size(10).color(color),
                space::horizontal(),
                text(if linked { "Connected" } else { "Unconnected" }).size(11).color(theme::MUTED),
            ].spacing(6));
        }
        fields = fields.push(section("⌄  Outputs"));
        for (pin, ty) in node.kind().outputs() {
            fields = fields.push(property(pin.label(), ty.label()));
        }
        fields = fields.push(section("⌄  Documentation"));
        let description = match node.kind() {
            Kind::Damage => "Entry point for the damage event contract.",
            Kind::Health => "Reads the character health value.",
            Kind::Subtract => "Subtracts the second f32 operand from the first.",
            Kind::SetHealth => "Accepts a typed f32 health value and execution flow.",
            Kind::Compare => "Compares two f32 operands.",
            Kind::Branch => "Selects an execution output from a boolean condition.",
        };
        fields = fields.push(text(description).size(12)).push(
            text("Runtime lowering is not implemented.").size(11).color(theme::MUTED),
        ).push(section("⌄  State")).push(property("Compilation", "Not compiled"));
        fields = fields.push(section("⌄  Connections"));
        for link in self.session.graph().edges().filter(|link| link.from.node == node.id() || link.to.node == node.id()) {
            fields = fields.push(
                action("Disconnect link", Some(Message::Commit(self.session.revision(), Edit::Disconnect(link.to)))),
            );
        }
        fields.push(section("⌄  Metadata"))
            .push(action("Duplicate node", Some(Message::Duplicate)))
            .push(action("Delete node", Some(Message::Delete)))
            .into()
    }

    pub(in crate::studio) fn details(&self) -> Element<'_, Message> {
        let tabs = row![
            icon_action(Icon::Layers, "Inspector", Some(Message::Right(RightTab::Inspector)), self.right == RightTab::Inspector, false).width(Fill),
            icon_action(Icon::Grid, "Palette", Some(Message::Right(RightTab::Palette)), self.right == RightTab::Palette, false).width(Fill),
            icon_action(Icon::Book, "Library", Some(Message::Right(RightTab::Library)), self.right == RightTab::Library, false).width(Fill),
        ].spacing(2);
        let content = match self.right {
            RightTab::Inspector => self.inspector_content(),
            RightTab::Palette | RightTab::Library => self.catalog(self.right == RightTab::Palette),
        };
        container(column![
            container(tabs).padding(4),
            line(),
            scrollable(container(content).padding(10)).height(Fill),
        ]).width(RIGHT_WIDTH).height(Fill).style(|_| theme::surface(theme::PANEL)).into()
    }

}
