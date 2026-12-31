//! The Inspector of a function that the games of other players can ask for.

use super::forms::{Choice, chooser, turned};
use super::{act, field, muted, section};
use crate::dropdown::pick_list;
use crate::studio::Message;
use crate::studio::declare::Act;
use crate::studio::view::action;
use crate::uniform::uniform;
use iced::widget::column;
use iced::{Element, Fill};
use visual::authoring::{Authoring, Code, Refactor};
use visual::graph::{Audience, Kind, SymbolId};
use visual::semantic::{Caller, Function, Remote, Transfer, unqualified};

/// The channels offered; a document may say a higher one.
const CHANNELS: std::ops::RangeInclusive<u8> = 0..=15;

fn set(id: SymbolId, remote: Option<Remote>) -> Act {
    Act::Function(Box::new(Refactor::SetRemote { id, remote }))
}

/// One of a few values of what is said of the function.
fn one_of<'a, T: Clone + PartialEq + std::fmt::Display + 'static>(
    name: &'a str,
    (all, held): (Vec<T>, T),
    to: impl Fn(T) -> Message + Copy + 'a,
) -> Element<'a, Message> {
    let shown = pick_list(all.clone(), Some(held.clone()), to);
    let shown = shown.text_size(12).width(Fill);
    field(
        name,
        crate::access::choice(name, all, Some(held), to, shown),
    )
}

/// The functions that can let a request in.
fn checks(authoring: &Authoring, function: &Function) -> Vec<Choice> {
    let symbols = authoring.symbols();
    let mut choices = Vec::from([Choice {
        id: None,
        label: String::from("Nothing more"),
    }]);
    let held = symbols.functions.iter();
    let held = held.filter(|held| symbols.guards(held.id, function));
    choices.extend(held.filter_map(|held| {
        Some(Choice {
            id: Some(held.id),
            label: String::from(unqualified(authoring.name(held.graph)?)),
        })
    }));
    choices
}

/// Who may ask for `function`, how that travels and what else it has to pass.
pub(super) fn form<'a>(
    authoring: &'a Authoring,
    function: &'a Function,
) -> Option<Element<'a, Message>> {
    let symbols = authoring.symbols();
    let class = function.runs_for()?;
    let in_scene = symbols.engine_lineage(class).contains(&"Node");
    if function.overrides.is_some() || !(in_scene || function.remote.is_some()) {
        return None;
    }
    let id = function.id;
    let label = "Remote: the games of other players can ask this one to run it";
    let is = function.remote.is_some();
    let mark = turned(is, label, move |on| Refactor::SetRemote {
        id,
        remote: on.then(Remote::default),
    });
    let mut form = column![section("Network"), mark].spacing(10);
    let Some(remote) = function.remote else {
        return Some(form.into());
    };
    let with = move |remote: Remote| act(set(id, Some(remote)));
    form = form.push(one_of(
        "Asked by",
        (Caller::ALL.to_vec(), remote.caller),
        move |caller| with(Remote { caller, ..remote }),
    ));
    form = form.push(one_of(
        "Delivery",
        (Transfer::ALL.to_vec(), remote.transfer),
        move |transfer| with(Remote { transfer, ..remote }),
    ));
    form = form.push(one_of(
        "Channel",
        (CHANNELS.collect(), remote.channel),
        move |channel| with(Remote { channel, ..remote }),
    ));
    let label = "Also here: asking everyone runs it in the game that asks";
    form = form.push(turned(remote.local, label, move |local| {
        let remote = Some(Remote { local, ..remote });
        Refactor::SetRemote { id, remote }
    }));
    form = form.push(chooser(
        "Let in by",
        checks(authoring, function),
        remote.check,
        move |check| set(id, Some(Remote { check, ..remote })),
    ));
    if !symbols.is_askable(function) {
        form = form.push(muted(Code::UnsuitedRemote.message()));
    }
    let send = |to| act(Act::Place(Kind::Send(to, id)));
    let uses = uniform([
        action("Add remote call", Some(send(Audience::Everyone))),
        action("Add call on peer", Some(send(Audience::One))),
    ])
    .fill();
    Some(form.push(uses).into())
}
