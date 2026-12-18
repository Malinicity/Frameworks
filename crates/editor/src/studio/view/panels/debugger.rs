//! The debugger tab: the state of the running game and where it is stopped.

use crate::studio::menu::Command;
use crate::studio::run::Msg;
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
            action("Step into", Command::StepInto.message(self)),
            action("Step over", Command::StepOver.message(self)),
            action("Step out", Command::StepOut.message(self)),
            action("Stop", Command::StopRun.message(self)),
        ]
        .spacing(6);
        let mut body = column![
            text("Debugger").size(14),
            controls,
            fact("State", self.run.label()),
        ]
        .spacing(8);
        if self.run.stale(&self.workspace) {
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
                // A line written for two nodes offers both.
                let label = match place.targets.len() {
                    1 => "Show the node",
                    _ => "Show node",
                };
                for target in &place.targets {
                    body = body.push(flat(label, Some(target.message()), false));
                }
                if place.targets.is_empty() {
                    body = body.push(
                        text("The stop is not inside code that a node produced.")
                            .size(12)
                            .color(theme::colors().muted),
                    );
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
        body = body.push(self.instances_view());
        body = body.push(
            text("Watches need typed values read from the stopped frame; the debugger reads word-sized locals only, so none is offered yet (DBG-05).")
                .size(12)
                .color(theme::colors().muted),
        );
        container(body).padding(12).width(Fill).into()
    }
}

impl Studio {
    /// The instances that reached a breakpoint, and the choice of the one the
    /// breakpoints stop for.
    fn instances_view(&self) -> Element<'_, Message> {
        let mut body = column![text("Instances").size(13)].spacing(6);
        if self.run.instances.is_empty() {
            return body
                .push(
                    text("An instance appears here when it reaches a breakpoint.")
                        .size(12)
                        .color(theme::colors().muted),
                )
                .into();
        }
        let mut choices = row![flat(
            "All",
            Some(Message::Run(Msg::Instance(None))),
            self.run.only.is_none()
        )]
        .spacing(6);
        for instance in &self.run.instances {
            let chosen = self.run.only == Some(*instance);
            choices = choices.push(
                crate::access::button(text(instance.to_string()).size(13))
                    .padding([5, 8])
                    .style(if chosen {
                        theme::selected
                    } else {
                        theme::control
                    })
                    .on_press(Message::Run(Msg::Instance(Some(*instance)))),
            );
        }
        body = body.push(choices);
        body.push(
            text("A breakpoint stops the game only for the selected instance; the others run on.")
                .size(12)
                .color(theme::colors().muted),
        )
        .into()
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
