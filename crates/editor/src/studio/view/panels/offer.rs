//! The choices a wire operation waits for, shown where it was asked for.

use super::palette::explained;
use crate::access::button;
use crate::studio::reference::Msg;
use crate::studio::{Message, Studio, WireAct};
use crate::theme;
use iced::widget::{column, container, opaque, row, scrollable, space, text, text_input};
use iced::{Element, Fill, Length};

const WIDTH: f32 = 258.0;
const ROW_HEIGHT: f32 = 29.0;
/// The room the bar of the list takes.
const SCROLL: f32 = 12.0;
const LIST_LIMIT: f32 = 290.0;

impl Studio {
    pub(in crate::studio) fn offer_panel(&self, title_height: f32) -> Element<'_, Message> {
        let Some(offer) = &self.offer else {
            return space::horizontal().height(0).into();
        };
        let mut items = column![].spacing(1);
        for (index, choice) in offer.choices.iter().enumerate() {
            let label = row![
                text(choice.label.as_str()).size(12),
                space::horizontal(),
                text(choice.note.as_str())
                    .size(11)
                    .color(theme::colors().muted),
            ];
            let item = button(label.spacing(8))
                .width(Fill)
                .height(Length::Shrink)
                .padding([7, 8])
                .style(theme::flat)
                .on_press(Message::Wire(WireAct::Choose(index)));
            items = items.push(explained(item, choice.help()));
        }
        let rows = offer.choices.len() as f32;
        let list = scrollable(container(items).padding(iced::Padding::ZERO.right(SCROLL)))
            .height((rows * (ROW_HEIGHT + 1.0)).min(LIST_LIMIT));
        let title = text(offer.title).size(11).color(theme::colors().muted);
        let mut content = column![title].spacing(6);
        if offer.narrows() {
            let seek = |text| Message::Reference(Msg::Seek(text));
            let first = offer.choices.first();
            let first = first.map(|_| Message::Wire(WireAct::Choose(0)));
            let field = text_input("Search nodes…", &offer.search)
                .id(crate::studio::keys::OFFER_ID)
                .on_input(seek)
                .on_submit_maybe(first)
                .padding([6, 8])
                .size(12);
            content = content.push(crate::access::field("Search nodes", field));
        }
        if offer.choices.is_empty() {
            content = content.push(
                text("No node here takes that connection")
                    .size(12)
                    .color(theme::colors().muted),
            );
        }
        let content = content.push(list);
        let screen = offer.place.screen;
        container(opaque(
            container(content)
                .padding(7)
                .width(WIDTH)
                .style(theme::popup),
        ))
        .padding(iced::Padding {
            left: screen.x.max(0.0),
            top: (screen.y - title_height).max(0.0),
            ..Default::default()
        })
        .into()
    }
}
