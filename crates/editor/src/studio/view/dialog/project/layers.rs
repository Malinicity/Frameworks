//! Layer Names: a name for each layer of the set chosen.

use super::{MAP_HEIGHT, label, say};
use crate::dropdown::pick_list;
use crate::studio::Message;
use crate::studio::files::Action;
use crate::studio::project_settings::layers::Msg;
use crate::studio::project_settings::{Form, Msg as Settings};
use crate::studio::view::dialog::{category, field, file};
use builder::LayerKind;
use iced::widget::{column, container, row, scrollable, text_input};
use iced::{Element, Fill};
use std::fmt;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Offered(LayerKind);

impl fmt::Display for Offered {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(match self.0 {
            LayerKind::Physics2d => "2D Physics",
            LayerKind::Physics3d => "3D Physics",
            LayerKind::Render2d => "2D Render",
            LayerKind::Render3d => "3D Render",
            LayerKind::Navigation2d => "2D Navigation",
            LayerKind::Navigation3d => "3D Navigation",
            LayerKind::Avoidance => "Avoidance",
        })
    }
}

fn send(message: Msg) -> Message {
    say(Settings::Layers(message))
}

/// What names a layer is called, for the eye and for the reader of the screen.
const NUMBERS: [&str; 32] = [
    "Layer 1", "Layer 2", "Layer 3", "Layer 4", "Layer 5", "Layer 6", "Layer 7", "Layer 8",
    "Layer 9", "Layer 10", "Layer 11", "Layer 12", "Layer 13", "Layer 14", "Layer 15", "Layer 16",
    "Layer 17", "Layer 18", "Layer 19", "Layer 20", "Layer 21", "Layer 22", "Layer 23", "Layer 24",
    "Layer 25", "Layer 26", "Layer 27", "Layer 28", "Layer 29", "Layer 30", "Layer 31", "Layer 32",
];

fn layer<'a>(form: &'a Form, number: u8, name: &'static str) -> Element<'a, Message> {
    let typed = move |held| send(Msg::Name(number, held));
    let value = text_input("Unnamed", form.layers().name(number))
        .size(13)
        .padding(6)
        .on_input(typed)
        .on_submit(file(Action::Submit));
    column![label(name), crate::access::field(name, value)]
        .spacing(2)
        .width(Fill)
        .into()
}

/// The layers of the chosen set, four to a line.
pub(super) fn layer_names(form: &Form) -> Element<'_, Message> {
    let kind = form.layers().kind();
    let offers = LayerKind::ALL.map(Offered).to_vec();
    let take = |held: Offered| send(Msg::Kind(held.0));
    let current = Some(Offered(kind));
    let list = pick_list(offers.clone(), current, take)
        .text_size(13)
        .padding(8)
        .width(Fill);
    let numbered: Vec<_> = (1..=kind.count()).zip(NUMBERS).collect();
    let lines = numbered.chunks(4).map(|line| {
        let fields = line.iter().map(|&(number, name)| layer(form, number, name));
        row(fields).spacing(8).into()
    });
    let lines = column(lines).spacing(6).padding([0, 12]);
    column![
        category("Layer Names"),
        field(
            "Layers",
            crate::access::choice("Layers", offers, current, take, list)
        ),
        container(scrollable(lines).width(Fill)).max_height(MAP_HEIGHT),
    ]
    .spacing(8)
    .into()
}
