//! The rows of what a tool says about the project; one that is about a file leads to it.

use super::say;
use crate::access::button;
use crate::studio::Message;
use crate::studio::resource_tools::Msg;
use crate::theme;
use builder::ReportRow;
use iced::widget::{column, row, scrollable, text};
use iced::{Element, Fill};
use visual::graph::Severity;

const SHOWN: u32 = 120;
/// The column of the severity, so that the messages start together.
const WORD_WIDTH: u32 = 56;

pub(super) fn report(rows: &[ReportRow]) -> Element<'_, Message> {
    let colors = theme::colors();
    let mut list = column![].spacing(2);
    for (at, held) in rows.iter().enumerate() {
        let (word, color) = match held.severity {
            Severity::Info => ("Info", colors.muted),
            Severity::Warning => ("Warning", colors.warning),
            Severity::Error => ("Error", colors.red),
        };
        let asset = held.asset.as_deref();
        let content = row![
            text(word).size(12).color(color).width(WORD_WIDTH),
            text(held.message.as_str()).size(12).width(Fill),
            text(asset.map_or("", |held| held))
                .size(11)
                .color(colors.muted),
        ]
        .spacing(8);
        let entry = button(content)
            .width(Fill)
            .padding([4, 8])
            .style(theme::flat)
            .on_press_maybe(asset.map(|_| say(Msg::Report(at))));
        list = list.push(entry);
    }
    let title = text("Report").size(12).color(colors.muted);
    column![title, scrollable(list).height(SHOWN).width(Fill)]
        .spacing(2)
        .into()
}
