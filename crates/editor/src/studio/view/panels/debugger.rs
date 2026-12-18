//! The debugger tab: the state of the running game and where it is stopped.

use crate::studio::menu::Command;
use crate::studio::view::{action, flat};
use crate::studio::{Message, Studio};
use crate::theme;
use iced::widget::{column, container, row, text};
use iced::{Element, Fill};

impl Studio {
    pub(in crate::studio) fn debugger_view(&self) -> Element<'_, Message> {
        let controls = row![
            action(
                "Run",
                Command::Run.message(self).filter(|_| !self.run.running())
            ),
            action("Pause", Command::PauseRun.message(self)),
            action("Continue", Command::ContinueRun.message(self)),
            action("Step over", Command::StepOver.message(self)),
            action("Stop", Command::StopRun.message(self)),
        ]
        .spacing(6);
        let mut body = column![
            text("Debugger").size(14),
            controls,
            fact("State", self.run.label()),
        ]
        .spacing(8);
        if self.run.stale(self.workspace.build_stamp()) {
            body = body.push(
                text("The running game was built from an earlier revision of the document.")
                    .size(12)
                    .color(theme::colors().accent),
            );
        }
        match &self.run.stopped {
            Some(place) => {
                body = body.push(fact("Stopped by", place.reason));
                if let Some(function) = &place.function {
                    body = body.push(fact("Function", function));
                }
                if let Some(position) = &place.position {
                    body = body.push(fact("Generated source", position));
                }
                if let Some(instance) = place.instance {
                    body = body.push(fact_owned("Instance", instance.to_string()));
                }
                match place.target {
                    Some(target) => {
                        body = body.push(flat("Show the node", Some(target.message()), false));
                    }
                    None => {
                        body = body.push(
                            text("The stop is not inside code that a node produced.")
                                .size(12)
                                .color(theme::colors().muted),
                        );
                    }
                }
            }
            None if self.run.active() => {}
            None => {
                body = body.push(
                    text(
                        "Mark a node with F9, then press F5. The game stops before the node acts.",
                    )
                    .size(12)
                    .color(theme::colors().muted),
                );
            }
        }
        container(body).padding(12).width(Fill).into()
    }
}

const LABEL: u32 = 130;

fn fact<'a>(name: &'a str, value: &'a str) -> Element<'a, Message> {
    row![
        text(name)
            .size(12)
            .color(theme::colors().muted)
            .width(LABEL),
        text(value).size(12),
    ]
    .into()
}

fn fact_owned(name: &str, value: String) -> Element<'_, Message> {
    row![
        text(name)
            .size(12)
            .color(theme::colors().muted)
            .width(LABEL),
        text(value).size(12),
    ]
    .into()
}
