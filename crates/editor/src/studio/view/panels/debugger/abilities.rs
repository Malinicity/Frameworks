//! The ability systems of the running game: what one of them holds and what
//! its world answered it of late. It is read and nothing more.

use super::recorded::{cell, said};
use crate::studio::run::Msg;
use crate::studio::view::flat;
use crate::studio::{Message, Studio};
use debugger::{Inspection, Part};
use iced::Element;
use iced::widget::{column, row, text};

/// The names of the columns of a list and how wide each is.
type Columns = &'static [(&'static str, u32)];

const fn list_of(part: Part) -> (&'static str, Columns) {
    match part {
        Part::Attributes => (
            "Attributes",
            &[("Attribute", 220), ("Base", 120), ("Current", 120)],
        ),
        Part::Effects => (
            "Active effects",
            &[
                ("Effect", 220),
                ("Stacks", 60),
                ("Time left", 90),
                ("Turns left", 90),
                ("State", 110),
            ],
        ),
        Part::Grants => (
            "Granted abilities",
            &[
                ("Ability", 220),
                ("Level", 60),
                ("State", 110),
                ("Cooldown", 130),
                ("Last answer", 220),
            ],
        ),
        Part::Cooldowns => (
            "Cooldowns",
            &[("Ability", 220), ("Left", 130), ("Tags", 360)],
        ),
        Part::Tags => (
            "Tags",
            &[
                ("Tag", 280),
                ("Count", 60),
                ("With children", 110),
                ("Held", 140),
            ],
        ),
        Part::Scopes => (
            "Ability scopes",
            &[("Ability", 220), ("Run", 90), ("Cost", 130), ("Tasks", 110)],
        ),
        Part::Receipts => (
            "Recent receipts, newest first",
            &[("Receipt", 180), ("Of", 220), ("Detail", 260)],
        ),
    }
}

enum Line<'a> {
    Title(&'static str),
    Head(Columns),
    Row(Columns, &'a [String]),
    Note(String),
}

fn lines(found: &Inspection) -> Vec<Line<'_>> {
    let mut lines = Vec::new();
    for part in Part::ALL {
        let Some(listing) = found.listing(part) else {
            continue;
        };
        let (title, columns) = list_of(part);
        lines.push(Line::Title(title));
        if !listing.rows.is_empty() {
            lines.push(Line::Head(columns));
            let rows = listing.rows.iter();
            lines.extend(rows.map(|row| Line::Row(columns, row)));
        } else if listing.left_out == 0 {
            lines.push(Line::Note(String::from("None")));
        }
        if listing.left_out > 0 {
            let count = listing.left_out.to_string();
            let left = [&count, " more are left out of the reading"].concat();
            lines.push(Line::Note(left));
        }
    }
    lines
}

fn drawn<'a>(line: &Line<'a>) -> Element<'a, Message> {
    match line {
        Line::Title(title) => text(*title).size(13).into(),
        Line::Head(columns) => {
            let names = columns.iter().map(|(name, width)| {
                let name = text(*name).size(12).font(crate::theme::strong());
                let muted = name.color(crate::theme::colors().muted);
                muted.width(*width).into()
            });
            row(names).spacing(8).into()
        }
        Line::Row(columns, cells) => {
            let held = columns.iter().zip(*cells);
            row(held.map(|((_, width), words)| cell(words.as_str(), *width)))
                .spacing(8)
                .into()
        }
        Line::Note(note) => said(note.clone()),
    }
}

impl Studio {
    pub(super) fn abilities_view(&self) -> Element<'_, Message> {
        let mut heading = column![said(
            "What one ability system of the running game holds, read while it runs. Nothing here changes the game."
        )]
        .spacing(6);
        let Some(found) = &self.run.traced.inspection else {
            let yet = "No reading yet. A running game says what its ability systems hold once one of them has had a step.";
            heading = heading.push(self.nothing_recorded(yet));
            return self.recorded_list(heading.into(), 0, |_| None);
        };
        heading = heading.push(self.system_choice(found));
        if self.run.stopped.is_some() {
            heading = heading.push(said(
                "The game is held: this is what it last said while it ran.",
            ));
        }
        if found.shown == 0 {
            heading = heading.push(said(if found.systems.is_empty() {
                "The game has no ability system."
            } else {
                "The selected instance has no ability system. Choose one above."
            }));
            return self.recorded_list(heading.into(), 0, |_| None);
        }
        let lines = lines(found);
        let count = lines.len();
        self.recorded_list(heading.into(), count, move |at| lines.get(at).map(drawn))
    }

    /// The ability systems to read: that of the selected instance, or one.
    fn system_choice<'a>(&'a self, found: &'a Inspection) -> Element<'a, Message> {
        let choice = self.run.traced.choice;
        let follow = Message::Run(Msg::Inspect(None));
        let mut choices = row![flat("Selected instance", Some(follow), choice.is_none())]
            .spacing(6)
            .align_y(iced::alignment::Vertical::Center);
        for system in &found.systems {
            let choose = Message::Run(Msg::Inspect(Some(system.node)));
            let name = system.name.as_str();
            choices = choices.push(flat(name, Some(choose), system.node == found.shown));
        }
        if found.systems_left_out > 0 {
            let count = found.systems_left_out.to_string();
            choices = choices.push(said([&count, " more are not listed"].concat()));
        }
        choices.wrap().vertical_spacing(6).into()
    }
}
