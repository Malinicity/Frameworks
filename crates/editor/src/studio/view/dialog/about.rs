//! What Frameworks is and which build this is.

use super::{Buttons, Control, card, closes, secondary};
use crate::icons::Icon;
use crate::studio::Message;
use crate::studio::authoring::{Msg, Page};
use crate::studio::help::{Aid, facts};
use crate::studio::view::frame::{Bar, NARROW, field};
use crate::theme;
use iced::widget::{column, row, text};
use iced::{Alignment, Element};

const TAGLINE: &str = "Draw your game's logic. Ship it as native code.";
const WHAT: &str = "A desktop application for making Godot 4.8 games. You build behavior as \
    graphs: what happens, under which conditions, and what follows. Frameworks turns them into \
    Rust, compiles it, and your game loads it as a native library. No interpreter walks your \
    graphs while the game runs, and there is no script to write.";
const HEART: &str = "At its heart are visual programming and GAS_Core, a gameplay ability \
    system written in Rust. Items, quests, dialogues, state trees and spatial queries join in \
    when a game needs them.";
const TERMS: &str = "Third-party components keep their own terms, listed in THIRD_PARTY.md.";

fn paragraph(content: &str) -> Element<'_, Message> {
    text(content).size(13).color(theme::colors().text).into()
}

pub(super) fn about<'a>(buttons: Buttons) -> Element<'a, Message> {
    let name = column![
        text("Frameworks").size(26).font(theme::strong()),
        text(TAGLINE).size(13).color(theme::colors().muted),
    ]
    .spacing(2);
    let header = row![Icon::Cube.view(theme::colors().accent), name]
        .spacing(14)
        .align_y(Alignment::Center);
    let mut build = column![].spacing(6);
    for (label, value) in facts() {
        build = build.push(field(label, text(value).size(13)));
    }
    let body = column![
        header,
        paragraph(WHAT),
        paragraph(HEART),
        build,
        text(TERMS).size(12).color(theme::colors().muted),
    ]
    .spacing(14);
    let manual = Message::Aid(Aid::Manual);
    let source = Message::Authoring(Msg::Visit(Page::Source));
    let bar = Bar {
        left: Vec::from([
            secondary("Manual", Some(manual)),
            secondary("Source on GitHub", Some(source)),
        ]),
        answers: Vec::from([buttons.primary("Close", Control::Cancel)]),
    };
    card("About Frameworks", closes(), body, bar, NARROW)
}
