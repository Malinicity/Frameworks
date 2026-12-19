//! What the author decides about a connection of a signal: the function it
//! runs, and how.

use super::declared::{Choice, chooser};
use super::inspector::field;
use crate::studio::Message;
use crate::studio::declare::{Act, full_name};
use crate::theme;
use iced::widget::{checkbox, column, text};
use iced::{Element, Length};
use visual::authoring::Authoring;
use visual::graph::{Kind, Listen, SymbolId, Tie};

const NONE: &str = "No function";
const FITTING: &str =
    "Only functions of a class that take what the signal carries, in its order, are listed.";

/// The functions that can be joined to `signal`.
fn fitting(authoring: &Authoring, signal: SymbolId) -> Vec<Choice> {
    let symbols = authoring.symbols();
    let own = symbols.functions.iter().map(|held| held.id);
    let imports = symbols.imports.iter();
    let taken = imports.flat_map(|held| held.members.iter().map(|member| member.id));
    let fits = own
        .chain(taken)
        .filter(|id| symbols.answers(signal, *id))
        .filter_map(|id| {
            Some(Choice {
                id: Some(id),
                label: full_name(authoring, id)?,
            })
        });
    let none = Choice {
        id: None,
        label: String::from(NONE),
    };
    std::iter::once(none).chain(fits).collect()
}

fn flag<'a>(name: &'static str, held: bool, turned: Listen) -> Element<'a, Message> {
    let turn = move || Message::Declare(Act::Recast(Kind::Listen(turned)));
    let toggle = checkbox(held).on_toggle(move |_| turn()).size(14);
    field(name, crate::access::check(name, held, Some(turn()), toggle))
}

pub(super) fn joined(authoring: &Authoring, link: Listen) -> Element<'_, Message> {
    let choose = move |method| Act::Recast(Kind::Listen(Listen { method, ..link }));
    let choices = fitting(authoring, link.signal);
    let mut form = column![
        chooser("Function", choices, link.method, choose),
        text(FITTING)
            .size(11)
            .color(theme::colors().muted)
            .width(Length::Fill),
    ]
    .spacing(10);
    if let Tie::Connect { deferred, once } = link.tie {
        let tied = |deferred, once| Listen {
            tie: Tie::Connect { deferred, once },
            ..link
        };
        form = form
            .push(flag("When idle", deferred, tied(!deferred, once)))
            .push(flag("Only once", once, tied(deferred, !once)));
    }
    form.into()
}
