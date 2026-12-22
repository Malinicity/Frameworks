//! The welcome hub as it is drawn: its bar, the body of its step and the
//! status. Drawing reads no file and sorts nothing.

mod actions;
mod choose;
mod list;
mod new;
mod review;
mod steps;

use super::{Msg, Step};
use crate::access::{Button, button, reachable};
use crate::studio::files::{Action, FileCommand};
use crate::studio::view::icon_action;
use crate::studio::{Message, Studio};
use crate::{icons::Icon, theme};
use iced::widget::{column, container, responsive, row, scrollable, space, text};
use iced::{Element, Fill, FillPortion};

/// The status the editor starts with, over the example document.
pub(in crate::studio) const SAMPLE: &str = "Sample document · Godot disconnected";
const BAR_HEIGHT: u32 = 44;
/// What the status of the hub says. What the start says is about the
/// Workspace behind it.
pub(in crate::studio) fn told(status: &'static str) -> &'static str {
    match status {
        SAMPLE => "Ready",
        other => other,
    }
}

/// Below this width the two columns of Home are stacked, the actions first.
const TWO_COLUMNS: f32 = 880.0;

fn hub(message: Msg) -> Message {
    Message::File(Action::Hub(message))
}

fn command(command: FileCommand) -> Message {
    Message::File(Action::Command(command))
}

fn press(label: &str, message: Option<Message>) -> Button<'_> {
    button(text(label).size(13))
        .padding([6, 12])
        .style(theme::control)
        .on_press_maybe(message)
}

fn primary(label: &str, message: Option<Message>) -> Button<'_> {
    press(label, message).style(theme::selected)
}

fn heading(content: &str) -> Element<'_, Message> {
    text(content).size(14).into()
}

fn muted<'a>(content: impl text::IntoFragment<'a>) -> text::Text<'a> {
    text(content).size(12).color(theme::colors().muted)
}

fn rule() -> Element<'static, Message> {
    container(space::horizontal())
        .height(1)
        .style(theme::divider)
        .into()
}

impl Studio {
    /// Home, which also stays behind a step.
    pub(in crate::studio) fn home_view(&self) -> Element<'_, Message> {
        self.framed(None)
    }

    pub(in crate::studio) fn step_view(&self, step: Step) -> Element<'_, Message> {
        self.framed(Some(step))
    }

    fn framed(&self, step: Option<Step>) -> Element<'_, Message> {
        // What is built here is built during layout, so it is marked anew.
        responsive(move |size| reachable(|| self.hub_page(step, size.width))).into()
    }

    fn hub_page(&self, step: Option<Step>, width: f32) -> Element<'_, Message> {
        let body = match step {
            None => self.home(width >= TWO_COLUMNS),
            Some(Step::Home | Step::ChooseDocument) => self.decision_page(),
            Some(Step::Trust) => self.trust_page(),
            Some(Step::Inspecting) => self.progress_page(),
            Some(Step::Publishing) => self.publishing_page(),
            Some(Step::New) => self.new_project_page(),
            Some(Step::Upgrade) => self.upgrade_page(),
            Some(Step::Repair) => self.repair_page(),
            Some(Step::Review) => self.review_page(),
        };
        let status = crate::access::status(muted(told(self.status)).size(11));
        let page = column![
            self.hub_bar(),
            rule(),
            container(body).width(Fill).height(Fill),
            rule(),
            container(status).padding([5, 12]).width(Fill),
        ];
        container(page)
            .width(Fill)
            .height(Fill)
            .style(|_| theme::surface(theme::colors().canvas))
            .into()
    }

    fn hub_bar(&self) -> Element<'_, Message> {
        let preferences = Some(command(FileCommand::Preferences));
        let bar = row![
            Icon::Cube.view(theme::colors().accent),
            text("Frameworks").size(22),
            space::horizontal(),
            icon_action(Icon::Gear, "", preferences, false, true).name("Preferences"),
        ]
        .spacing(10)
        .align_y(iced::Alignment::Center);
        container(bar)
            .padding([0, 12])
            .height(BAR_HEIGHT - 1)
            .width(Fill)
            .align_y(iced::alignment::Vertical::Center)
            .style(|_| theme::surface(theme::colors().title))
            .into()
    }

    /// The recent projects beside the ways to start, or under them.
    fn home(&self, wide: bool) -> Element<'_, Message> {
        if !wide {
            let stacked = column![self.start_actions(), self.recent_projects(false)]
                .spacing(20)
                .padding(16);
            return scrollable(stacked).width(Fill).height(Fill).into();
        }
        let actions = container(self.start_actions()).padding(16).width(Fill);
        row![
            container(self.recent_projects(true))
                .padding(16)
                .width(FillPortion(2))
                .height(Fill)
                .style(|_| theme::surface(theme::colors().shell)),
            container(space::vertical()).width(1).style(theme::divider),
            scrollable(actions).width(FillPortion(3)).height(Fill),
        ]
        .height(Fill)
        .into()
    }
}
