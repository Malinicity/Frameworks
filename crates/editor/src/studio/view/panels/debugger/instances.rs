//! The instances of the run and the choice of the one the breakpoints stop
//! for.

use crate::studio::run::Msg;
use crate::studio::view::flat;
use crate::studio::{Message, Studio};
use crate::theme;
use iced::widget::{Column, column, row, text, text_input};
use iced::{Element, Fill};

impl Studio {
    pub(super) fn instances_view(&self) -> Element<'_, Message> {
        let mut body = column![text("Instances").size(13)].spacing(6);
        if self.run.instances.is_empty() {
            return body
                .push(muted(
                    "An instance appears here once it runs, seen at the next stop.",
                ))
                .into();
        }
        let filter = text_input("Class, document, id or freed", &self.run.filter)
            .on_input(|wanted| Message::Run(Msg::InstanceFilter(wanted)))
            .padding([4, 8])
            .size(12);
        let head = row![
            flat(
                "All",
                Some(Message::Run(Msg::Instance(None))),
                self.run.only.is_none()
            ),
            crate::access::field("Filter instances", filter),
        ]
        .spacing(6);
        body = body.push(head).push(self.instance_rows());
        if self.run.only.is_some_and(|only| self.run.freed(only)) {
            body = body.push(
                text("The selected instance is freed: no breakpoint stops for it again.")
                    .size(12)
                    .color(theme::colors().accent),
            );
        }
        body.push(muted(
            "A breakpoint stops the game only for the selected instance; the others run on.",
        ))
        .into()
    }

    fn instance_rows(&self) -> Column<'_, Message> {
        let mut rows = column![].spacing(2);
        let listed = self.listed_instances();
        for instance in &listed {
            let chosen = self.run.only == Some(*instance);
            rows = rows.push(
                crate::access::button(text(self.instance_name(*instance)).size(12))
                    .padding([4, 8])
                    .width(Fill)
                    .style(if chosen {
                        theme::selected
                    } else {
                        theme::control
                    })
                    .on_press(Message::Run(Msg::Instance(Some(*instance)))),
            );
        }
        if listed.is_empty() {
            rows = rows.push(muted("No instance matches the filter."));
        }
        rows
    }
}

fn muted(said: &str) -> Element<'_, Message> {
    text(said).size(12).color(theme::colors().muted).into()
}
