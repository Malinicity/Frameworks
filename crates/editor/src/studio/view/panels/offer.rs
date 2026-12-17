//! The choices a wire operation waits for, shown where it was asked for.

use crate::access::button;
use crate::studio::{Message, Studio, WireAct};
use crate::theme;
use iced::widget::{column, container, opaque, scrollable, space, text};
use iced::{Element, Fill, Length};

const WIDTH: f32 = 258.0;
const ROW_HEIGHT: f32 = 29.0;
const LIST_LIMIT: f32 = 290.0;

impl Studio {
    pub(in crate::studio) fn offer_panel(&self, title_height: f32) -> Element<'_, Message> {
        let Some(offer) = &self.offer else {
            return space::horizontal().height(0).into();
        };
        let mut items = column![].spacing(1);
        for (index, choice) in offer.choices.iter().enumerate() {
            items = items.push(
                button(text(choice.label.as_str()).size(12))
                    .width(Fill)
                    .height(Length::Shrink)
                    .padding([7, 8])
                    .style(theme::flat)
                    .on_press(Message::Wire(WireAct::Choose(index))),
            );
        }
        let rows = offer.choices.len() as f32;
        let list = scrollable(items).height((rows * (ROW_HEIGHT + 1.0)).min(LIST_LIMIT));
        let content = column![
            text(offer.title).size(11).color(theme::colors().muted),
            list,
        ]
        .spacing(6);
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
