use super::property;
use crate::studio::view::{action, flat, icon_action, line};
use crate::studio::{DockTab, Message, Studio};
use crate::{icons::Icon, theme};
use iced::widget::{column, container, row, scrollable, space, text};
use iced::{Element, Fill};

const BOTTOM_HEIGHT: u32 = 250;

impl Studio {
    pub(in crate::studio) fn bottom(&self) -> Element<'_, Message> {
        let mut tabs = row![].spacing(3);
        for (tab, title, icon) in [
            (DockTab::Diagnostics, "Diagnostics", Icon::Check),
            (DockTab::References, "Find References", Icon::Search),
            (DockTab::Source, "Generated Rust", Icon::Code),
            (DockTab::Debugger, "Debugger", Icon::Bug),
            (DockTab::Output, "Output", Icon::File),
        ] {
            tabs = tabs.push(icon_action(icon, title, Some(Message::Dock(tab)), self.dock == tab, false));
        }
        tabs = tabs.push(space::horizontal()).push(icon_action(Icon::Down, "", Some(Message::Diagnostics), false, false));
        let content: Element<'_, Message> = match self.dock {
            DockTab::Diagnostics => column![
                text(self.status).size(13),
                text("Structural validation is separate from language compilation.").size(12).color(theme::MUTED),
                action("Validate graph", Some(Message::Validate)),
            ].spacing(9).into(),
            DockTab::References => {
                let mut entries = column![text("Connected references").size(13)].spacing(7);
                for link in self.session.graph().edges().filter(|link| self.selected.is_some_and(|id| id == link.from.node || id == link.to.node)) {
                    if let (Some(from), Some(to)) = (self.session.graph().node(link.from.node), self.session.graph().node(link.to.node)) {
                        entries = entries.push(row![
                            flat(from.title(), Some(Message::Select(Some(from.id()))), false),
                            text("→").color(theme::MUTED),
                            flat(to.title(), Some(Message::Select(Some(to.id()))), false),
                        ].spacing(5));
                    }
                }
                entries.into()
            }
            DockTab::Source => row![
                column![
                    text("Generated Rust").size(14),
                    text("No native graph compiler is attached.").size(12).color(theme::MUTED),
                    text("No source artifact exists for this document.").size(12).color(theme::MUTED),
                    space::vertical(),
                ].spacing(8).width(Fill),
                container(column![
                    text("Generated Code").size(13),
                    property("Language", "Rust"),
                    property("Target", "Godot 4.8"),
                    property("State", "Not compiled"),
                ].spacing(8)).width(240).padding(10).style(theme::panel),
            ].spacing(10).into(),
            DockTab::Debugger => column![
                text("Debugger").size(14),
                text("No attached native debugger or running game.").size(12).color(theme::MUTED),
            ].spacing(8).into(),
            DockTab::Output => text(self.status).size(12).into(),
        };
        container(column![
            container(tabs).padding([3, 7]).height(34).align_y(iced::alignment::Vertical::Center),
            line(),
            scrollable(container(content).padding(12)).height(Fill),
        ]).width(Fill).height(BOTTOM_HEIGHT).style(|_| theme::surface(theme::DOCK)).into()
    }
}
