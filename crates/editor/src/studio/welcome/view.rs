//! The welcome hub as it is drawn: the project browser, the form of a new
//! project and the dialog of a step. Drawing reads no file and sorts nothing.

mod actions;
mod choose;
mod list;
mod new;
mod progress;
mod review;
mod steps;

use super::{Msg, Step};
use crate::access::{Button, button, reachable};
use crate::studio::files::{Action, FileCommand};
use crate::studio::view::{frame, icon_action, line, reopen};
use crate::studio::{Message, Studio};
use crate::uniform::uniform;
use crate::{icons::Icon, theme};
use iced::widget::{
    column, container, mouse_area, responsive, row, scrollable, space, stack, text,
};
use iced::{Element, Fill, Size};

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

/// Below this width each field of the new project form takes its own line.
const ONE_LINE: f32 = 880.0;
/// What a dialog takes of the height of the window besides its body.
const FRAMED: f32 = 190.0;

fn hub(message: Msg) -> Message {
    Message::File(Action::Hub(message))
}

fn command(command: FileCommand) -> Message {
    Message::File(Action::Command(command))
}

fn press(label: &str, message: Option<Message>) -> Button<'_> {
    button(text(label).size(13).center())
        .padding([6, 12])
        .style(theme::control)
        .on_press_maybe(message)
}

fn primary(label: &str, message: Option<Message>) -> Button<'_> {
    press(label, message).style(theme::primary)
}

fn muted<'a>(content: impl text::IntoFragment<'a>) -> text::Text<'a> {
    text(content).size(12).color(theme::colors().muted)
}

/// `content` which, while the menu of a tile is open, only closes it when
/// clicked. The tree keeps its shape either way.
fn veiled<'a>(content: impl Into<Element<'a, Message>>, open: bool) -> Element<'a, Message> {
    let veil: Element<'a, Message> = if open {
        let close = hub(Msg::TileMenu(None));
        mouse_area(space().width(Fill).height(Fill))
            .on_press(close.clone())
            .on_right_press(close)
            .into()
    } else {
        space().into()
    };
    stack![content.into(), veil].into()
}

impl Studio {
    /// Home, which also stays behind the dialog of a step.
    pub(in crate::studio) fn home_view(&self) -> Element<'_, Message> {
        self.framed(None)
    }

    pub(in crate::studio) fn step_view(&self, step: Step) -> Element<'_, Message> {
        self.framed(Some(step))
    }

    fn framed(&self, step: Option<Step>) -> Element<'_, Message> {
        // What is built here is built during layout, so it is marked anew.
        responsive(move |size| reachable(|| self.hub_page(step, size))).into()
    }

    fn hub_page(&self, step: Option<Step>, size: Size) -> Element<'_, Message> {
        match step {
            None => self.browser(),
            Some(Step::New) => self.new_window(size.width >= ONE_LINE),
            Some(step) => self.step_dialog(step, size.height),
        }
    }

    /// The recent projects beside the ways to start, over what answers them.
    fn browser(&self) -> Element<'_, Message> {
        let open = self.hub.recents().menu().is_some();
        let chosen = self.hub.recents().selected();
        let ask = chosen.map(|held| {
            let root = held.root().to_path_buf();
            hub(Msg::Ask(super::Request::OpenFolder(root)))
        });
        let mut main = primary("Open", ask);
        if let Some(held) = chosen {
            main = main.name(&held.names().open);
        }
        let project = Some(command(FileCommand::OpenProject));
        let foot = row![
            container(reopen(self, "Reopen last project on startup")).width(Fill),
            uniform([press("Open Project", project), main]).spacing(10.0),
        ]
        .spacing(10)
        .align_y(iced::Alignment::Center);
        let foot = container(foot)
            .padding([10, 14])
            .width(Fill)
            .style(theme::window_foot);
        let middle = row![
            veiled(self.sidebar(Step::Home), open),
            container(space::vertical()).width(1).style(theme::divider),
            self.recent_projects(),
        ]
        .height(Fill);
        self.window_page(
            veiled(self.hub_bar(), open),
            middle.into(),
            veiled(foot, open),
        )
    }

    /// The one window of Home and of the form of a new project.
    fn window_page<'a>(
        &'a self,
        top: Element<'a, Message>,
        middle: Element<'a, Message>,
        foot: Element<'a, Message>,
    ) -> Element<'a, Message> {
        let page = column![
            top,
            line(),
            container(middle).width(Fill).height(Fill),
            line(),
            foot,
            line(),
            self.status_line(),
        ];
        container(page)
            .width(Fill)
            .height(Fill)
            .style(|_| theme::surface(theme::colors().canvas))
            .into()
    }

    fn status_line(&self) -> Element<'_, Message> {
        let status = crate::access::status(muted(told(self.status)).size(11));
        container(status)
            .padding([5, 12])
            .width(Fill)
            .style(|_| theme::surface(theme::colors().canvas))
            .into()
    }

    /// The dialog of a step over Home. The status stays where Home has it.
    fn step_dialog(&self, step: Step, height: f32) -> Element<'_, Message> {
        let sheet = self.sheet(step);
        let body = if sheet.scrolls {
            let most = (height - FRAMED).max(120.0);
            container(scrollable(container(sheet.body).width(Fill)))
                .max_height(most)
                .into()
        } else {
            sheet.body
        };
        let bar = frame::Bar {
            left: sheet.left,
            answers: sheet.answers,
        };
        let window = frame::window(sheet.title, sheet.close, body, bar, sheet.width);
        let dialog = frame::modal(sheet.title, window);
        column![
            container(dialog).width(Fill).height(Fill),
            line(),
            self.status_line(),
        ]
        .into()
    }

    fn hub_bar(&self) -> Element<'_, Message> {
        let preferences = Some(command(FileCommand::Preferences));
        let bar = row![
            Icon::Cube.view(theme::colors().accent),
            text("Frameworks Project Browser").size(15),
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
}
