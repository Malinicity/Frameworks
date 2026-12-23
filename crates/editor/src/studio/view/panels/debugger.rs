//! The debugger tab: the state of the running game and where it is stopped.

use crate::storage::preferences::Fade;
use crate::studio::build::Target;
use crate::studio::menu::Command;
use crate::studio::run::Msg;
use crate::studio::view::{action, flat};
use crate::studio::{Message, Studio};
use crate::theme;
use iced::widget::{Column, column, container, row, scrollable, text};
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
        .spacing(6)
        .wrap()
        .vertical_spacing(6);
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
                let one = place.targets.len() == 1;
                for target in &place.targets {
                    let label = match (target, one) {
                        (Target::State { .. }, true) => "Show the state",
                        (Target::State { .. }, false) => "Show state",
                        (Target::Part { .. }, _) => "Show the part",
                        (_, true) => "Show the node",
                        (_, false) => "Show node",
                    };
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
                        "Mark a node with F9, or a state in its tree, then press F5. The game stops before it acts.",
                    )
                    .size(12)
                    .color(theme::colors().muted),
                );
            }
        }
        body = body.push(self.instances_view());
        body = body.push(self.highlight_view());
        let panes = row![
            body.width(Fill),
            self.stack_view().width(Fill),
            self.values_view().width(Fill),
        ]
        .spacing(16);
        scrollable(container(panes).padding(12).width(Fill))
            .height(Fill)
            .into()
    }
}

impl Studio {
    /// How long the wires and nodes execution has just passed through stay
    /// bright. They stay lit until the run ends; "Off" shows none of them.
    fn highlight_view(&self) -> Column<'_, Message> {
        let mut choices = row![text("Execution highlight").size(12)]
            .spacing(6)
            .align_y(iced::alignment::Vertical::Center);
        for fade in Fade::ALL {
            let chosen = fade == self.prefs.fade;
            let choose = Message::Run(Msg::Fade(fade));
            choices = choices.push(flat(fade.label(), Some(choose), chosen));
        }
        let mut body = column![choices].spacing(4);
        let dropped = self.run.lit.dropped;
        if dropped > 0 {
            let lost = [&dropped.to_string(), " arrivals came too fast to be shown"].concat();
            body = body.push(text(lost).size(12).color(theme::colors().muted));
        }
        body
    }

    /// The calls the game is stopped inside of, the innermost first.
    fn stack_view(&self) -> Column<'_, Message> {
        let mut body = column![text("Call Stack").size(13)].spacing(4);
        for (level, call) in self.run.held.levels.iter().enumerate() {
            let held = call.targets.first();
            let node = held.and_then(|held| self.node_title(*held));
            // The graph it is in, or the generated function without one.
            let graph = held.and_then(|held| self.graph_title(*held));
            let generated = call.function.as_deref();
            let mut within = graph.or(generated.and_then(|name| name.rsplit("::").next()));
            let mut said = String::from(node.map_or("Node", |title| title));
            // A state is named with its tree already.
            if let Some(state) = held.and_then(|held| self.state_title(*held)) {
                (said, within) = (state, None);
            }
            // An entry node is titled as its graph is.
            if let Some(within) = within.filter(|within| *within != said) {
                said.push_str(" · ");
                said.push_str(within);
            }
            body = body.push(
                crate::access::button(text(said).size(12))
                    .padding([4, 8])
                    .width(Fill)
                    .style(if level == self.run.held.shown {
                        theme::selected
                    } else {
                        theme::control
                    })
                    .on_press(Message::Run(Msg::Level(level))),
            );
        }
        if self.run.held.levels.is_empty() {
            body = body.push(note("The calls appear here while the game is stopped."));
        }
        body
    }

    /// What the shown call holds, and the values followed from stop to stop.
    fn values_view(&self) -> Column<'_, Message> {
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
            let value = match &reading.value {
                Some(value) => value.as_str(),
                None => "not readable",
            };
            body = body.push(value_row(name, value, label, watched));
        }
        if !any {
            body = body.push(note(
                "Numbers and booleans worked out before the stop appear here and on their pins.",
            ));
        }
        if self.run.watches.is_empty() {
            return body;
        }
        body = body.push(text("Watches").size(13));
        for watched in &self.run.watches {
            let held = shown.into_iter().flat_map(|held| &held.readings);
            let mut held = held.filter(|reading| (reading.target, reading.label) == *watched);
            let found = held.next();
            let value = match found {
                Some(crate::studio::run::Reading {
                    value: Some(value), ..
                }) => value.as_str(),
                _ => "not held here",
            };
            let reading = crate::studio::run::Reading {
                target: watched.0,
                label: watched.1,
                value: None,
            };
            let name = match self.reading_name(&reading) {
                Some(name) => name,
                None => String::from("A node that is gone"),
            };
            body = body.push(value_row(name, value, "Remove", *watched));
        }
        body
    }
}

fn note(said: &str) -> Element<'_, Message> {
    text(said).size(12).color(theme::colors().muted).into()
}

fn value_row<'a>(
    name: String,
    value: &'a str,
    label: &'a str,
    (target, of): (Target, compiler::Label),
) -> Element<'a, Message> {
    row![
        text(name).size(12).width(Fill),
        text(value).size(12),
        flat(label, Some(Message::Run(Msg::Watch(target, of))), false),
    ]
    .spacing(8)
    .align_y(iced::alignment::Vertical::Center)
    .into()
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
