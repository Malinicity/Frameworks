//! The uninstaller window: what will be removed, what may be kept, and the end.

use super::chrome::{self, action, page, pages, sheet};
use super::places::Places;
use super::uninstall::{Keep, Removal};
use crate::{caption, theme};
use iced::widget::{checkbox, column};
use iced::{Element, Task};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// What the window is opened with.
#[derive(Clone, Debug)]
pub(super) struct Opened {
    pub places: Places,
    pub folder: PathBuf,
    /// What the installer added besides Frameworks.
    pub added: Vec<String>,
}

#[derive(Debug)]
struct Uninstall {
    opened: Opened,
    keep: Keep,
    working: bool,
    lines: Vec<String>,
    told: Option<Result<Vec<String>, String>>,
    cancel: Arc<AtomicBool>,
    closing: bool,
}

#[derive(Clone, Debug)]
enum Msg {
    /// Something was pressed on the bar or the edges of the window.
    Bar(caption::Action),
    RemoveAdded(bool),
    KeepSettings(bool),
    Start,
    Line(String),
    Finished(Result<Vec<String>, String>),
    Close,
}

impl Uninstall {
    fn start(&mut self) -> Task<Msg> {
        self.working = true;
        let opened = self.opened.clone();
        let cancel = Arc::clone(&self.cancel);
        let keep = self.keep;
        chrome::away(
            move |send| {
                let mut say = |line: &str| _ = send.unbounded_send(Msg::Line(line.to_owned()));
                let mut removal = Removal {
                    places: &opened.places,
                    cancel: &cancel,
                    say: &mut say,
                };
                let told = removal.uninstall(&opened.folder, keep);
                _ = send.unbounded_send(Msg::Finished(told));
            },
            Msg::Finished(Err(String::from("The removal could not be started"))),
        )
    }

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Bar(caption::Action::Close) => return self.update(Msg::Close),
            Msg::Bar(action) => return caption::perform(action),
            Msg::RemoveAdded(held) => self.keep.added = !held,
            Msg::KeepSettings(held) => self.keep.settings = held,
            Msg::Start => return self.start(),
            Msg::Line(line) => self.lines.push(line),
            Msg::Finished(told) => {
                self.working = false;
                self.told = Some(told);
                if self.closing {
                    return iced::exit();
                }
            }
            Msg::Close if self.working => {
                self.closing = true;
                self.cancel.store(true, Ordering::Release);
            }
            Msg::Close => return iced::exit(),
        }
        Task::none()
    }

    fn asked(&self) -> Element<'_, Msg> {
        let folder = self.opened.folder.to_string_lossy();
        let mut told = [
            "Frameworks will be removed from ",
            &folder,
            ", with its menu entries and command. Your projects are not touched.",
        ]
        .concat();
        if !self.opened.added.is_empty() {
            told.push_str("\n\nThis installer also installed:\n\n");
            for added in &self.opened.added {
                told.extend(["- ", added, "\n"]);
            }
            told.push_str("\nAnything else that has used them since will stop working.");
        }
        let mut body = column![pages(told)].spacing(10);
        if !self.opened.added.is_empty() {
            let remove = checkbox(!self.keep.added)
                .label("Remove them too")
                .on_toggle(Msg::RemoveAdded)
                .text_size(13);
            body = body.push(remove);
        }
        let keep = checkbox(self.keep.settings)
            .label("Keep my settings, recovery drafts, templates and build results")
            .on_toggle(Msg::KeepSettings)
            .text_size(13);
        body = body.push(keep);
        let foot = Vec::from([
            action("Cancel", Some(Msg::Close), false),
            action("Uninstall", Some(Msg::Start), true),
        ]);
        page("Uninstall Frameworks", body.into(), foot)
    }

    fn view(&self) -> Element<'_, Msg> {
        chrome::framed("Uninstall Frameworks", self.shown(), Msg::Bar)
    }

    fn shown(&self) -> Element<'_, Msg> {
        if self.working {
            let foot = Vec::from([action("Cancel", Some(Msg::Close), false)]);
            return page("Uninstalling", sheet(self.lines.join("\n")), foot);
        }
        let Some(told) = &self.told else {
            return self.asked();
        };
        let (title, said) = match told {
            Ok(left) if left.is_empty() => (
                "Frameworks was removed",
                String::from("Nothing of it is left."),
            ),
            Ok(left) => ("Frameworks was removed, except", left.join("\n\n")),
            Err(why) => (
                "The removal did not finish",
                [
                    why.as_str(),
                    "\n\nWhat is left stays listed: uninstall again.",
                ]
                .concat(),
            ),
        };
        let foot = Vec::from([action("Finish", Some(Msg::Close), true)]);
        page(title, pages(said), foot)
    }
}

pub(super) fn run(opened: Opened) -> iced::Result {
    let boot = move || Uninstall {
        opened: opened.clone(),
        keep: Keep::default(),
        working: false,
        lines: Vec::new(),
        told: None,
        cancel: Arc::default(),
        closing: false,
    };
    iced::application(boot, Uninstall::update, Uninstall::view)
        .subscription(|_| iced::window::close_requests().map(|_| Msg::Close))
        .title("Uninstall Frameworks")
        .theme(|_: &Uninstall| theme::theme())
        .default_font(theme::INTERFACE)
        .window(chrome::window())
        .run()
}
