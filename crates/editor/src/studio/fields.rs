//! What is written in a field of a panel and not applied yet. It is applied
//! when its author goes on to something else, and Escape takes it back.

use super::contents::{Msg as Content, RowMsg, RowPart, TimeMsg, TimePart};
use super::declare::{Act, Change, ClassChange, Part};
use super::files::Action;
use super::given::Msg as Value;
use super::navigate::Nav;
use super::reference::Msg;
use super::{Message, Studio, build, run};
use iced::Task;
use visual::graph::SymbolId;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Field {
    /// The name of a node or of a frame.
    Name,
    Symbol,
    Value,
    Literal,
    /// The value of an input nothing is connected to.
    Given,
    Library,
    Export(Part),
    Start(SymbolId),
    Row(RowPart),
    Time(TimePart),
}

impl Field {
    /// The field `message` is about, and whether it settles what is written.
    fn of(message: &Message) -> Option<(Self, bool)> {
        Some(match message {
            Message::Name(_) => (Self::Name, false),
            Message::Rename => (Self::Name, true),
            Message::Declare(act) => match act {
                Act::Name(_) => (Self::Symbol, false),
                Act::CommitName => (Self::Symbol, true),
                Act::Value(_) => (Self::Value, false),
                Act::CommitValue | Act::Flag(_) | Act::Null => (Self::Value, true),
                Act::NodeValue(_) => (Self::Literal, false),
                Act::CommitNodeValue | Act::ChooseNodeValue(_) | Act::NodeFlag(_) => {
                    (Self::Literal, true)
                }
                Act::Library(_) => (Self::Library, false),
                Act::CommitLibrary => (Self::Library, true),
                Act::Export(Change::Typed(part, _)) => (Self::Export(*part), false),
                Act::Export(Change::Commit(part)) => (Self::Export(*part), true),
                Act::Class(ClassChange::Typed(id, _)) => (Self::Start(*id), false),
                Act::Class(ClassChange::Commit(id) | ClassChange::Inherit(id)) => {
                    (Self::Start(*id), true)
                }
                _ => return None,
            },
            Message::Given(Value::Type(_)) => (Self::Given, false),
            Message::Given(Value::Commit | Value::Choose(_)) => (Self::Given, true),
            // The new name goes to every file of the project.
            Message::Nav(Nav::Rename) => (Self::Symbol, true),
            Message::Content(Content::Rows(RowMsg::Reset(id))) => {
                (Self::Row(RowPart::Cell(*id)), true)
            }
            Message::Content(Content::Rows(RowMsg::Type(part, _))) => (Self::Row(*part), false),
            Message::Content(Content::Rows(RowMsg::Commit(part))) => (Self::Row(*part), true),
            Message::Content(Content::Time(TimeMsg::Type(part, _))) => (Self::Time(*part), false),
            Message::Content(Content::Time(TimeMsg::Commit(part))) => (Self::Time(*part), true),
            _ => return None,
        })
    }

    /// What Enter does in the field.
    const fn applied(self) -> Message {
        match self {
            Self::Name => Message::Rename,
            Self::Symbol => Message::Declare(Act::CommitName),
            Self::Value => Message::Declare(Act::CommitValue),
            Self::Literal => Message::Declare(Act::CommitNodeValue),
            Self::Given => Message::Given(Value::Commit),
            Self::Library => Message::Declare(Act::CommitLibrary),
            Self::Export(part) => Message::Declare(Act::Export(Change::Commit(part))),
            Self::Start(id) => Message::Declare(Act::Class(ClassChange::Commit(id))),
            Self::Row(part) => Message::Content(Content::Rows(RowMsg::Commit(part))),
            Self::Time(part) => Message::Content(Content::Time(TimeMsg::Commit(part))),
        }
    }
}

/// What arrives by itself, or does not take its author from the field.
const fn passes(message: &Message) -> bool {
    match message {
        Message::Access(_)
        | Message::Assets(_)
        | Message::Authoring(_)
        | Message::Bridge(_)
        | Message::DismissPopup
        | Message::DockScroll(..)
        | Message::Reference(Msg::Taken(..))
        | Message::Run(run::Msg::Event(..) | run::Msg::Printed(..))
        | Message::Build(build::Msg::Done(..) | build::Msg::Committed(..))
        | Message::Build(build::Msg::Installed(..)) => true,
        // The answers of the disk come this way too.
        Message::File(action) => !matches!(
            action,
            Action::Command(_) | Action::Graph(_) | Action::OfferConnections
        ),
        _ => false,
    }
}

impl Studio {
    /// Carry out `message`, and before it what was written in another field.
    pub(super) fn update(&mut self, message: Message) -> Task<Message> {
        if passes(&message) || self.build.holding() {
            return self.advance(message);
        }
        let about = Field::of(&message);
        let now = about.and_then(|(field, applies)| (!applies).then_some(field));
        let before = std::mem::replace(&mut self.written, now);
        let before = before.filter(|held| about.is_none_or(|(field, _)| field != *held));
        let Some(before) = before else {
            return self.advance(message);
        };
        if matches!(message, Message::Reference(Msg::Leave)) {
            self.declarations.forget_buffers();
            self.contents.forget_typed();
            self.refresh_selection_keeping_symbol();
            return self.advance(message);
        }
        let applied = self.advance(before.applied());
        let refused =
            self.declarations.error.is_some() || self.name_error.is_some() || self.value_refused();
        let why = refused.then_some(self.status);
        let task = Task::batch([applied, self.advance(message)]);
        // The text is gone with its field; why it was not taken is not.
        if let Some(why) = why {
            self.status = why;
        }
        task
    }
}

#[cfg(test)]
mod tests;
