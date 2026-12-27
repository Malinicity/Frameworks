//! What the shown call holds, each value with its type and the point in the
//! run it was read at, and the values followed from stop to stop.

use super::note;
use crate::studio::run::{Msg, Reading};
use crate::studio::view::chip;
use crate::studio::{Message, Studio};
use crate::theme;
use iced::widget::{Column, column, row, text};
use iced::{Element, Fill};

/// One width for "Watch", "Unwatch" and "Remove".
const SWITCH: u32 = 80;

impl Studio {
    pub(super) fn values_view(&self) -> Column<'_, Message> {
        let shown = self.run.held.levels.get(self.run.held.shown);
        let readings = shown.into_iter().flat_map(|held| &held.readings);
        let mut body = column![text("Values").size(13)].spacing(4);
        let mut any = false;
        for reading in readings {
            let Some(name) = self.reading_name(reading) else {
                continue;
            };
            any = true;
            let watched = (reading.target, reading.label);
            let label = match self.run.watches.contains(&watched) {
                true => "Unwatch",
                false => "Watch",
            };
            let held = (value_of(reading), self.read_at(reading));
            body = body.push(value_row(name, held, label, watched));
        }
        if !any {
            body = body.push(note(
                "Values worked out before the stop appear here and on their pins.",
            ));
        }
        if self.run.watches.is_empty() {
            return body;
        }
        body = body.push(text("Watches").size(13));
        for watched in &self.run.watches {
            let mut held = shown.into_iter().flat_map(|held| &held.readings);
            let found = held.find(|reading| (reading.target, reading.label) == *watched);
            let held = match found {
                Some(reading) => (value_of(reading), self.read_at(reading)),
                None => {
                    let why = match self.run.stopped {
                        Some(_) => "out of scope here",
                        None => "not stopped",
                    };
                    (String::from(why), String::new())
                }
            };
            let reading = Reading {
                target: watched.0,
                label: watched.1,
                ty: String::new(),
                value: None,
                step: None,
            };
            let name = match self.reading_name(&reading) {
                Some(name) => name,
                None => String::from("A node that is gone"),
            };
            body = body.push(value_row(name, held, "Remove", *watched));
        }
        body
    }

    /// The type of a reading and the point in the run it was read at.
    fn read_at(&self, reading: &Reading) -> String {
        let mut said = reading.ty.clone();
        if let Some(step) = reading.step {
            let run = self.run.runs.to_string();
            for part in [" · run ", &run, " · step ", &step.to_string()] {
                said.push_str(part);
            }
        }
        said
    }
}

fn value_of(reading: &Reading) -> String {
    match &reading.value {
        Some(value) => value.clone(),
        None => String::from("unavailable"),
    }
}

fn value_row<'a>(
    name: String,
    (value, read_at): (String, String),
    label: &'a str,
    (target, of): (crate::studio::build::Target, compiler::Label),
) -> Element<'a, Message> {
    let head = row![
        text(name).size(12).width(Fill),
        chip(label, Some(Message::Run(Msg::Watch(target, of))), false).width(SWITCH),
    ]
    .spacing(8)
    .align_y(iced::alignment::Vertical::Center);
    let mut body = column![head, text(value).size(12)].spacing(2);
    if !read_at.is_empty() {
        body = body.push(text(read_at).size(11).color(theme::colors().muted));
    }
    body.into()
}
