//! The debugger tab: the state of the running game and where it is stopped,
//! what its waits did and what its nodes cost.

mod abilities;
mod breakpoints;
mod games;
mod instances;
mod profiler;
mod recorded;
mod trace;
mod values;

use crate::storage::preferences::Fade;
use crate::studio::build::Target;
use crate::studio::menu::Command;
use crate::studio::run::{DebugView, Msg};
use crate::studio::view::{action, chip};
use crate::studio::{Message, Studio};
use crate::theme;
use crate::uniform::uniform;
use iced::widget::{Column, column, container, row, scrollable, text};
use iced::{Element, Fill};
use visual::graph::Kind;

impl Studio {
    pub(in crate::studio) fn debugger_view(&self) -> Element<'_, Message> {
        let tabs = uniform(DebugView::ALL.map(|view| {
            let choose = Message::Run(Msg::View(view));
            chip(view.label(), Some(choose), view == self.run.view)
        }));
        // The views stand in a narrow column in one of them: there they are
        // under their heading and share its width.
        let stacked = self.run.view == DebugView::Execution;
        let title = text("Debugger").size(14);
        let mut views = if stacked {
            column![title, tabs.fill()]
        } else {
            column![
                row![title, tabs]
                    .spacing(6)
                    .align_y(iced::alignment::Vertical::Center)
            ]
        }
        .spacing(6);
        // What every view shows is of one game.
        if let Some(games) = self.game_choice(stacked) {
            views = views.push(games);
        }
        let shown = match self.run.view {
            DebugView::Execution => return self.execution_view(views.into()),
            DebugView::Trace => self.trace_view(),
            DebugView::Profiler => self.profiler_view(),
            DebugView::Breakpoints => self.breakpoints_view(),
            DebugView::Abilities => self.abilities_view(),
        };
        column![container(views).padding([6, 12]), shown]
            .height(Fill)
            .into()
    }

    /// Where the game is stopped and what it holds, under `views`.
    fn execution_view<'a>(&'a self, views: Element<'a, Message>) -> Element<'a, Message> {
        let controls = uniform([
            action(
                "Run",
                Command::Run.message(self).filter(|_| !self.run.running()),
            ),
            action(
                "Pause",
                Command::PauseRun
                    .message(self)
                    .filter(|_| self.run.traced.recorded),
            ),
            action("Continue", Command::ContinueRun.message(self)),
            action("Step into", Command::StepInto.message(self)),
            action("Step over", Command::StepOver.message(self)),
            action("Step out", Command::StepOut.message(self)),
            action(
                if self.run.games().len() > 1 {
                    "Stop all"
                } else {
                    "Stop"
                },
                Command::StopRun.message(self),
            ),
        ])
        .fill();
        let mut body = column![views, controls, fact("State", self.run.label())].spacing(8);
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
                    body = body.push(fact_owned("Instance", self.instance_name(instance)));
                }
                // A line written for two nodes offers both.
                let one = place.targets.len() == 1;
                if !place.targets.is_empty() {
                    let shows = place.targets.iter().map(|target| {
                        let label = match (target, one) {
                            (Target::State { .. }, true) => "Show the state",
                            (Target::State { .. }, false) => "Show state",
                            (Target::Part { .. }, _) => "Show the part",
                            (_, true) => "Show the node",
                            (_, false) => "Show node",
                        };
                        chip(label, Some(target.message()), false)
                    });
                    body = body.push(uniform(shows).fill());
                }
                if place.targets.iter().any(|held| self.run.edited(*held)) {
                    body = body.push(
                        text("It changed since the running game was built.")
                            .size(12)
                            .color(theme::colors().accent),
                    );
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
        body = body.push(self.launch_list());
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
        let choices = uniform(Fade::ALL.map(|fade| {
            let choose = Message::Run(Msg::Fade(fade));
            chip(fade.label(), Some(choose), fade == self.prefs.fade)
        }))
        .fill();
        let mut body = column![text("Execution highlight").size(12), choices].spacing(4);
        let dropped = self.run.lit.dropped;
        if dropped > 0 {
            let lost = [&dropped.to_string(), " arrivals came too fast to be shown"].concat();
            body = body.push(text(lost).size(12).color(theme::colors().muted));
        }
        body
    }

    /// What a row of the stack says before the title of `target`: that it is
    /// a use of a macro or collapsed graph the row above was expanded from,
    /// which is no call, or that the document no longer holds the node.
    fn row_mark(&self, target: Target) -> &'static str {
        let Target::Node {
            document,
            graph,
            node,
        } = target
        else {
            return "";
        };
        let Some((_, authoring)) = self.known_document(document) else {
            return "";
        };
        let session = authoring.session(graph);
        match session.and_then(|session| session.graph().node(node)) {
            None => "Removed since this build · ",
            Some(_) if self.run.edited(target) => "Changed since this build · ",
            Some(found) if matches!(found.kind(), Kind::Expand(_)) => "Expanded from ",
            Some(_) => "",
        }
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
            let mut said = String::from(held.map_or("", |held| self.row_mark(*held)));
            said.push_str(node.map_or("Node", |title| title));
            // A state is named with its tree already.
            if let Some(state) = held.and_then(|held| self.state_title(*held)) {
                (said, within) = (state, None);
            }
            // An entry node is titled as its graph is.
            if let Some(within) = within.filter(|within| *within != said) {
                said.push_str(" · ");
                said.push_str(within);
            }
            let held = held.and_then(|held| self.known_document(held.document()));
            if let Some((document, _)) = held {
                said.push_str(" · ");
                said.push_str(document);
            }
            // What goes on after a wait is no call of what armed it.
            if let Some(wait) = call.continuation {
                said.insert_str(0, "Continuation · ");
                let armed = self.node_title(wait).map_or("a wait", |title| title);
                said.push_str("\nResumed by ");
                said.push_str(armed);
                said.push_str(", whose call has returned");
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
}

fn note(said: &str) -> Element<'_, Message> {
    text(said).size(12).color(theme::colors().muted).into()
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
