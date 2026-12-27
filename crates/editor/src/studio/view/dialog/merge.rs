//! The review of changes another program wrote to the open document's file.

use super::documents::location;
use super::{Buttons, WIDE, answers, card, closes, message_text, split};
use crate::studio::Message;
use crate::studio::files::{Control, Review};
use crate::theme;
use crate::uniform::uniform;
use iced::widget::{column, container, row, scrollable, text};
use iced::{Element, Fill};
use visual::document::Side;

/// What each column of buttons takes, so that the rows line up.
const SHOW_WIDTH: u32 = 70;
const SIDE_WIDTH: u32 = 130;

/// The place of a button in a row; an empty one keeps the column.
fn slot<'a>(button: Option<Element<'a, Message>>, width: u32) -> Element<'a, Message> {
    container(uniform(button).fill()).width(width).into()
}

pub(super) fn review(review: &Review, buttons: Buttons) -> Element<'_, Message> {
    let mut list = column![].spacing(6);
    if !review.clashes.is_empty() {
        list = list.push(
            text("Changed here and in the file. Choose what each one keeps.")
                .size(12)
                .color(theme::colors().red),
        );
    }
    for (index, clash) in review.clashes.iter().enumerate() {
        let choice = match clash.side {
            Side::Local => "Keep mine",
            Side::External => "Take the file's",
        };
        let mut line = row![
            column![
                text(&clash.subject).size(13),
                text(clash.reason).size(11).color(theme::colors().muted),
            ]
            .spacing(2)
            .width(Fill)
        ]
        .spacing(10)
        .align_y(iced::alignment::Vertical::Center);
        let show = review
            .place(index)
            .is_some()
            .then(|| buttons.secondary("Show", Control::MergeShow(index)));
        let side = buttons.secondary(choice, Control::MergeSide(index));
        line = line.push(slot(show, SHOW_WIDTH));
        list = list.push(line.push(slot(Some(side), SIDE_WIDTH)));
    }
    list = list.push(
        text(if review.incoming.is_empty() {
            "The file has no other changes."
        } else {
            "Taken from the file"
        })
        .size(12)
        .color(theme::colors().muted),
    );
    for (index, change) in (review.clashes.len()..).zip(&review.incoming) {
        let mut line = row![text(change).size(12).width(Fill)]
            .spacing(10)
            .align_y(iced::alignment::Vertical::Center);
        let show = review
            .place(index)
            .is_some()
            .then(|| buttons.secondary("Show", Control::MergeShow(index)));
        line = line.push(slot(show, SHOW_WIDTH));
        if !review.clashes.is_empty() {
            line = line.push(slot(None, SIDE_WIDTH));
        }
        list = list.push(line);
    }
    if !review.losses.is_empty() {
        list = list.push(
            text("Also lost, because of what this merge deletes")
                .size(12)
                .color(theme::colors().red),
        );
        for loss in &review.losses {
            list = list.push(text(loss).size(12));
        }
    }
    // Once the merge is said to remove things, applying it stands apart.
    let bar = if review.acknowledged {
        split(
            buttons.secondary("Remove these and merge", Control::Confirm),
            [buttons.primary("Cancel", Control::Cancel)],
        )
    } else {
        answers([
            buttons.primary("Apply merge", Control::Confirm),
            buttons.secondary("Cancel", Control::Cancel),
        ])
    };
    card(
        "Merge changes from the file",
        closes(),
        column![
            location(review.path()),
            message_text(
                "The result is one step in history and is not saved until you save it. The file is not modified now."
            ),
            container(scrollable(list).width(Fill)).max_height(360),
        ]
        .spacing(12),
        bar,
        WIDE,
    )
}
