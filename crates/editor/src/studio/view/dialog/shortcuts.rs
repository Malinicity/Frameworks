//! The list of the commands with their keys, which are changed here.

use super::{WIDE, card, closes, file, secondary, split};
use crate::access::{button, field};
use crate::studio::bindings::{self, Chord, Form, Msg, ROWS};
use crate::studio::files::Action;
use crate::studio::{Message, menu};
use crate::theme;
use crate::uniform::uniform;
use iced::widget::{column, row, scrollable, space, text, text_input};
use iced::{Element, Fill};

const SLOT_WIDTH: u32 = 116;
const REMOVE_WIDTH: u32 = 23;
const RESET_WIDTH: u32 = 42;

fn ask(message: Msg) -> Message {
    file(Action::Keys(message))
}

/// Every row under the name its menu gives it.
fn titles() -> Vec<String> {
    let listed = menu::listed();
    let title = |row: &bindings::Row| match row.title {
        Some(title) => title.to_owned(),
        None => listed
            .iter()
            .find(|held| bindings::row_of(held.command) == bindings::row_of(row.command))
            .map_or_else(
                || row.name.to_owned(),
                |held| [held.menu, " · ", held.label.trim_end_matches('…')].concat(),
            ),
    };
    ROWS.iter().map(title).collect()
}

fn small<'a>(label: impl Into<String>, message: Message) -> crate::access::Button<'a> {
    button(text(label.into()).size(11).center())
        .padding([4, 6])
        .style(theme::control)
        .on_press(message)
}

fn slot<'a>(form: &Form, at: usize, index: usize, chord: Option<Chord>) -> Element<'a, Message> {
    let label = match chord {
        _ if form.waiting == Some((at, index)) => String::from("Press keys…"),
        Some(chord) => chord.text(),
        None => String::from("—"),
    };
    let change = small(label, ask(Msg::Record(at, index))).width(SLOT_WIDTH);
    let remove: Element<'a, Message> = match chord {
        Some(_) => small("×", ask(Msg::Remove(at, index)))
            .name("Remove shortcut")
            .width(REMOVE_WIDTH)
            .into(),
        None => space().width(REMOVE_WIDTH).into(),
    };
    row![change, remove].spacing(2).into()
}

/// What is being asked of the user, above the list.
fn asked<'a>(form: &Form, titles: &[String]) -> Option<Element<'a, Message>> {
    let title = |at: usize| titles.get(at).map_or("", String::as_str).to_owned();
    if let Some(clash) = &form.clash {
        let told: Vec<_> = clash
            .taken()
            .map(|(chord, holder)| [&chord.text(), " is already used by ", &title(holder)].concat())
            .collect();
        let choices = row![
            text(told.join("\n"))
                .size(12)
                .color(theme::colors().red)
                .width(Fill),
            uniform([
                small("Reassign", ask(Msg::Reassign)),
                small("Keep", ask(Msg::Keep)),
            ]),
        ];
        return Some(choices.spacing(6).into());
    }
    let (at, _) = form.waiting?;
    let told = ["Press the keys for ", &title(at), " · Escape cancels"].concat();
    Some(text(told).size(12).into())
}

pub(super) fn editor(form: &Form) -> Element<'_, Message> {
    let typed = field(
        "Search shortcuts",
        text_input("Search by command or key", &form.query)
            .id(bindings::SEARCH_ID)
            .on_input(|text| ask(Msg::Query(text)))
            .padding([6, 8])
            .size(13),
    );
    let titles = titles();
    let query = form.query.to_lowercase();
    let mut list = column![].spacing(2);
    let map = bindings::with_active(Clone::clone);
    for (at, title) in titles.iter().enumerate() {
        let slots = map.slots(at);
        let keys = slots.iter().flatten().map(|chord| chord.text());
        let found = [title.clone(), keys.collect::<Vec<_>>().join(" ")]
            .join(" ")
            .to_lowercase();
        if !query.split_whitespace().all(|word| found.contains(word)) {
            continue;
        }
        let [first, other] = slots;
        let reset: Element<'_, Message> = match map.changed(at) {
            Some(_) => small("Reset", ask(Msg::Reset(at)))
                .width(RESET_WIDTH)
                .into(),
            None => space().width(RESET_WIDTH).into(),
        };
        list = list.push(
            row![
                text(title.clone()).size(12).width(Fill),
                slot(form, at, 0, first),
                slot(form, at, 1, other),
                reset,
            ]
            .spacing(6)
            .align_y(iced::alignment::Vertical::Center),
        );
    }
    let mut body = column![typed].spacing(8);
    if let Some(problem) = form.problem {
        body = body.push(text(problem).size(12).color(theme::colors().red));
    }
    if let Some(asked) = asked(form, &titles) {
        body = body.push(asked);
    }
    let bar = split(
        secondary("Reset All", Some(ask(Msg::ResetAll))),
        [secondary("Close", closes())],
    );
    // Room for the scroll bar, which is drawn over what it scrolls.
    let body = body
        .push(scrollable(list.padding(iced::Padding::ZERO.right(14))).height(super::LIST_HEIGHT));
    card("Keyboard Shortcuts", closes(), body, bar, WIDE)
}
