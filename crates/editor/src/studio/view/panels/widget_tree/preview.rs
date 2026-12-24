//! The preview beside the tree of a widget: the size of its view, and the picture Godot made.

use super::super::choices::{Offer, choice, input, muted};
use super::picture::Picture;
use crate::studio::designer::{Msg, SIZES, Side};
use crate::studio::view::action;
use crate::studio::{Message, Studio};
use crate::theme;
use builder::ViewSize;
use iced::widget::{canvas, column, row, text};
use iced::{Element, Fill};
use visual::semantic::{PartId, Widget};

const FIELD: u32 = 70;

const fn say(message: Msg) -> Message {
    Message::Designer(message)
}

fn size_name(width: u32, height: u32) -> String {
    [&width.to_string(), " × ", &height.to_string()].concat()
}

impl Studio {
    pub(super) fn widget_preview<'a>(
        &'a self,
        widget: &'a Widget,
        chosen: PartId,
    ) -> Element<'a, Message> {
        let ground = self.layout_ground();
        let shown = self.widget_shown();
        let running = shown.is_some_and(|of| self.designer.running_of(of));
        let picture = self.designer.picture();
        let picture = picture.filter(|held| shown == Some(held.of));
        let mut notes = column![].spacing(2);
        match ground {
            Err(why) => notes = notes.push(muted(why)),
            Ok(_) if running => notes = notes.push(muted("Godot is laying it out…")),
            Ok((product, _)) if picture.is_none() => {
                if !self.workspace.unchanged(&product.source) {
                    let why = "The last build is older than the document.";
                    notes = notes.push(muted(why));
                }
            }
            Ok(_) => {}
        }
        if let Some(held) = picture {
            let view = size_name(held.view.width, held.view.height);
            notes = notes.push(muted(["Laid out by Godot at ", &view].concat()));
            if self.picture_stale() {
                let why = "This picture is older than the document: build, then Show preview.";
                notes = notes.push(text(why).size(11).color(theme::colors().accent));
            }
        }
        notes = notes.push(muted(
            "The project's theme and stretch settings are not applied.",
        ));
        let mut held = column![self.preview_tools(running, ground.is_ok()), notes]
            .spacing(4)
            .padding([4, 6]);
        match picture.map(|held| (held.view, &held.laid)) {
            Some((view, Ok(shown))) => {
                for line in &shown.withheld {
                    let line = text(line.as_str()).size(11).color(theme::colors().red);
                    held = held.push(crate::access::status(line));
                }
                let picture = Picture {
                    view,
                    controls: &shown.controls,
                    widget,
                    chosen,
                };
                held = held.push(canvas(picture).width(Fill).height(Fill));
            }
            Some((_, Err(why))) => {
                let why = text(why.as_str()).size(12).color(theme::colors().red);
                held = held.push(crate::access::status(why));
            }
            None => {}
        }
        held.height(Fill).into()
    }

    fn preview_tools(&self, running: bool, ready: bool) -> Element<'_, Message> {
        let now = self.designer.view;
        let name = size_name(now.width, now.height);
        let open = self.designer.sizes_open;
        let sizes = choice(open, say(Msg::Sizes), ("View size", &name), || {
            let offered = SIZES.into_iter().map(|(width, height)| Offer {
                name: size_name(width, height),
                chosen: now == ViewSize { width, height },
                take: say(Msg::Size(ViewSize { width, height })),
            });
            offered.collect()
        });
        let typed = |words, side| {
            let shown = self.designer.shown(side);
            let typed = move |text| say(Msg::Type(side, text));
            input(words, &shown, FIELD, typed, say(Msg::Apply))
        };
        let run = if running {
            action("Cancel preview", Some(say(Msg::Cancel)))
        } else {
            action("Show preview", ready.then(|| say(Msg::Show)))
        };
        let line = row![
            typed(("Width", "View width"), Side::Width),
            typed(("Height", "View height"), Side::Height),
            run,
        ]
        .spacing(6)
        .align_y(iced::alignment::Vertical::Bottom);
        column![sizes, line.wrap()].spacing(4).into()
    }
}
