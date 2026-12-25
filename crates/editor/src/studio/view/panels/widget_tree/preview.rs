//! The preview beside the tree of a widget: the resolution of its window, the picture Godot
//! made, and what that picture cannot show.

use super::super::choices::{Offer, choice, input, muted};
use super::picture::Picture;
use super::pixels::Drawn;
use crate::studio::designer::{Msg, SIZES, Shown, Side, places};
use crate::studio::view::action;
use crate::studio::{Message, Studio};
use crate::theme;
use builder::{Screen, ViewSize};
use iced::widget::{canvas, column, row, scrollable, stack, text};
use iced::{Element, Fill};
use std::collections::BTreeMap;
use visual::semantic::{PartId, Widget};

const FIELD: u32 = 70;
/// The most the list of what is not drawn takes of the panel.
const LACKS: f32 = 90.0;

const fn say(message: Msg) -> Message {
    Message::Designer(message)
}

fn size_name(width: u32, height: u32) -> String {
    [&width.to_string(), " × ", &height.to_string()].concat()
}

/// How the window and the canvas of a picture stand to each other.
fn stretched(screen: Screen) -> String {
    let window = size_name(screen.window.width, screen.window.height);
    let [width, height] = screen.canvas.map(|side| side.round().to_string());
    let [across, down] = screen.scale.map(|held| (held * 100.0).round().to_string());
    let scale = if across == down {
        [&across, "%"].concat()
    } else {
        [&across, "% × ", &down, "%"].concat()
    };
    [
        "Laid out by Godot in a ",
        &window,
        " window · canvas ",
        &width,
        " × ",
        &height,
        " shown at ",
        &scale,
    ]
    .concat()
}

/// A line for each thing the picture does not draw, and the controls it is of.
pub(super) fn lacking(shown: &Shown) -> Vec<String> {
    let mut found: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    for control in shown.controls.iter().filter(|held| held.visible) {
        let name = match control.path.as_str() {
            "." => "Root",
            path => path,
        };
        for what in &control.paint.missing {
            found.entry(what.clone()).or_default().push(name);
        }
        let number = control.paint.label.as_ref().and_then(|held| held.font);
        let face = number.and_then(|number| shown.fonts.get(number));
        if let Some(face) = face.filter(|face| face.font.is_none()) {
            let what = ["font ", &face.name, " · the editor cannot load its file"].concat();
            found.entry(what).or_default().push(name);
        }
    }
    found
        .into_iter()
        .map(|(what, names)| [&names.join(", "), ": ", &what].concat())
        .collect()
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
        let laid = picture.and_then(|held| held.laid.as_ref().ok());
        if let Some(shown) = laid {
            notes = notes.push(muted(stretched(shown.screen)));
            notes = notes.push(muted(match shown.pixels {
                Some(_) => "The pixels are Godot's own; the outlines are the editor's.",
                None => {
                    "No pixels from Godot (a window over 4096 × 4096 is only laid out): drawn from theme values, the engine's own font being the editor's."
                }
            }));
        }
        if let Some(picture) = picture.filter(|_| self.picture_stale()) {
            let why = match picture.built {
                Some(_) => "This picture is older than the document: build, then Show preview.",
                None => {
                    "This picture is older than the widget: to drag its controls, build, then Show preview."
                }
            };
            notes = notes.push(text(why).size(11).color(theme::colors().accent));
        }
        let mut held = column![self.preview_tools(running, ground.is_ok()), notes]
            .spacing(4)
            .padding([4, 6]);
        let built = picture.and_then(|held| held.built.as_ref());
        let arranges = built.is_some();
        // Without it the controls are only told apart by their names, to choose among them.
        let built = match built {
            Some(built) => built,
            None => widget,
        };
        match picture.map(|held| &held.laid) {
            Some(Ok(shown)) => {
                for line in &shown.withheld {
                    let line = text(line.as_str()).size(11).color(theme::colors().red);
                    held = held.push(crate::access::status(line));
                }
                let lacks = lacking(shown);
                if shown.pixels.is_none() && !lacks.is_empty() {
                    let mut list = column![muted("Not drawn here:")].spacing(2);
                    for line in lacks {
                        list = list.push(muted(line));
                    }
                    held = held.push(iced::widget::container(scrollable(list)).max_height(LACKS));
                }
                let picture = Picture {
                    screen: shown.screen,
                    controls: &shown.controls,
                    fonts: &shown.fonts,
                    drawn: shown.pixels.is_some(),
                    widget,
                    chosen,
                    built,
                    places: places(shown, built, widget),
                    arranges,
                    snap: self.snap,
                    carried: self.designer.carried,
                    keys: self.menu.is_none() && self.files.dialog.is_none(),
                };
                let over = canvas(picture).width(Fill).height(Fill);
                held = match &shown.pixels {
                    Some(pixels) => {
                        let under = Drawn {
                            screen: shown.screen,
                            pixels: pixels.clone(),
                        };
                        let under = iced::widget::shader(under).width(Fill).height(Fill);
                        held.push(stack![under, over])
                    }
                    None => held.push(over),
                };
            }
            Some(Err(why)) => {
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
        let project = self.designer.project_window();
        let sizes = choice(open, say(Msg::Sizes), ("Window size", &name), || {
            let offer = |name: String, view: ViewSize| Offer {
                name,
                chosen: now == view,
                take: say(Msg::Size(view)),
            };
            let own = project.map(|view| {
                let name = size_name(view.width, view.height);
                offer(["Project window · ", &name].concat(), view)
            });
            let offered = SIZES
                .into_iter()
                .map(|(width, height)| offer(size_name(width, height), ViewSize { width, height }));
            own.into_iter().chain(offered).collect()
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
            typed(("Width", "Window width"), Side::Width),
            typed(("Height", "Window height"), Side::Height),
            run,
        ]
        .spacing(6)
        .align_y(iced::alignment::Vertical::Bottom);
        column![sizes, line.wrap()].spacing(4).into()
    }
}
