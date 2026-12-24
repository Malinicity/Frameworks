//! What is written in a field of a panel and not applied yet. It is applied
//! when its author goes on to something else, and Escape takes it back.

use super::contents::{
    MachineMsg, MachineTyped, Msg as Content, QueryMsg, RowMsg, RowPart, TalkMsg, TimeMsg,
    TimePart, TreeMsg, WidgetMsg, WidgetTyped,
};
use super::declare::{Act, Change, ClassChange, Part};
use super::files::Action;
use super::given::Msg as Value;
use super::navigate::Nav;
use super::reference::Msg;
use super::{Message, Studio, build, run};
use iced::Task;
use visual::graph::SymbolId;
use visual::semantic::{Part as BeatPart, QueryField, TreeField, VariablePart};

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
    /// What a deprecated member says to use instead.
    Note,
    Export(Part),
    Start(SymbolId),
    Row(RowPart),
    Time(TimePart),
    Beat(usize, BeatPart),
    State(TreeField),
    Variable(usize, VariablePart),
    Query(QueryField),
    Control(WidgetTyped),
    Machine(MachineTyped),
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
                Act::Note(_) => (Self::Note, false),
                Act::CommitNote | Act::Deprecate(_) => (Self::Note, true),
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
            Message::Content(Content::Talk(TalkMsg::Type(at, part, _))) => {
                (Self::Beat(*at, *part), false)
            }
            Message::Content(Content::Talk(TalkMsg::Commit(at, part))) => {
                (Self::Beat(*at, *part), true)
            }
            Message::Content(Content::Tree(TreeMsg::Type(part, _))) => (Self::State(*part), false),
            Message::Content(Content::Tree(TreeMsg::Commit(part))) => (Self::State(*part), true),
            Message::Content(Content::Tree(TreeMsg::TypeVariable(at, part, _))) => {
                (Self::Variable(*at, *part), false)
            }
            Message::Content(Content::Tree(TreeMsg::CommitVariable(at, part))) => {
                (Self::Variable(*at, *part), true)
            }
            Message::Content(Content::Query(QueryMsg::Type(part, _))) => {
                (Self::Query(*part), false)
            }
            Message::Content(Content::Query(QueryMsg::Commit(part))) => (Self::Query(*part), true),
            Message::Content(Content::Widget(WidgetMsg::Type(part, _))) => {
                (Self::Control(*part), false)
            }
            Message::Content(Content::Widget(WidgetMsg::Commit(part))) => {
                (Self::Control(*part), true)
            }
            Message::Content(Content::Machine(MachineMsg::Type(part, _))) => {
                (Self::Machine(*part), false)
            }
            Message::Content(Content::Machine(MachineMsg::Commit(part))) => {
                (Self::Machine(*part), true)
            }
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
            Self::Note => Message::Declare(Act::CommitNote),
            Self::Export(part) => Message::Declare(Act::Export(Change::Commit(part))),
            Self::Start(id) => Message::Declare(Act::Class(ClassChange::Commit(id))),
            Self::Row(part) => Message::Content(Content::Rows(RowMsg::Commit(part))),
            Self::Time(part) => Message::Content(Content::Time(TimeMsg::Commit(part))),
            Self::Beat(at, part) => Message::Content(Content::Talk(TalkMsg::Commit(at, part))),
            Self::State(part) => Message::Content(Content::Tree(TreeMsg::Commit(part))),
            Self::Variable(at, part) => {
                Message::Content(Content::Tree(TreeMsg::CommitVariable(at, part)))
            }
            Self::Query(part) => Message::Content(Content::Query(QueryMsg::Commit(part))),
            Self::Control(part) => Message::Content(Content::Widget(WidgetMsg::Commit(part))),
            Self::Machine(part) => Message::Content(Content::Machine(MachineMsg::Commit(part))),
        }
    }
}

/// What arrives by itself, or does not take its author from the field.
pub(super) const fn arrives(message: &Message) -> bool {
    match message {
        Message::Access(_)
        | Message::Assets(_)
        | Message::Authoring(_)
        | Message::ResourceTools(_)
        | Message::Designer(super::designer::Msg::Laid(..))
        | Message::DismissPopup
        | Message::DockScroll(..)
        | Message::Reference(Msg::Taken(..))
        | Message::Run(run::Msg::Event(..) | run::Msg::Printed(..))
        | Message::Build(build::Msg::Done(..) | build::Msg::Committed(..))
        | Message::Build(build::Msg::Installed(..)) => true,
        // Going to the hub or elsewhere is leaving the field; what answers is not.
        Message::File(Action::Hub(message)) => message.is_answer(),
        // The answers of the disk come this way too.
        Message::File(action) => !matches!(
            action,
            Action::Command(_) | Action::Graph(_) | Action::OfferConnections
        ),
        _ => false,
    }
}

/// What acts on the document as it stands, and so would leave out a value
/// that was refused.
const fn acts(message: &Message) -> bool {
    matches!(
        message,
        Message::Run(run::Msg::Start | run::Msg::Preview(_))
            | Message::Build(build::Msg::Compile | build::Msg::Build | build::Msg::Export(_))
            | Message::File(Action::Command(_))
    )
}

/// What may be the way to one of those, or does not leave the field.
pub(super) const fn keeps(message: &Message) -> bool {
    arrives(message)
        || acts(message)
        || matches!(
            message,
            Message::Menu(_) | Message::Submenu(_) | Message::MenuKey(_) | Message::Shortcut(_)
        )
}

impl Studio {
    /// Carry out `message`, and before it what was written in another field.
    pub(super) fn update(&mut self, message: Message) -> Task<Message> {
        // Coming back to the window closes nothing and leaves no field.
        if matches!(message, Message::ReadModules) {
            self.read_modules();
            return Task::none();
        }
        // Escape with no field holding the keyboard still gives up what was
        // refused.
        let message = match message {
            Message::Escape if self.written.is_some_and(|field| self.refused(field)) => {
                Message::Reference(Msg::Leave)
            }
            // Escape goes back in the hub, which cancels a decision about a project.
            Message::Escape if self.escape_goes_back() => {
                Message::File(Action::Hub(crate::studio::welcome::Msg::Cancel))
            }
            Message::Escape => Message::DismissPopup,
            other => other,
        };
        if arrives(&message) || self.build.holding() {
            return self.advance(message);
        }
        let about = Field::of(&message);
        let now = about.and_then(|(field, applies)| (!applies).then_some(field));
        let before = std::mem::replace(&mut self.written, now);
        let before = before.filter(|held| about.is_none_or(|(field, _)| field != *held));
        let Some(before) = before else {
            let task = self.advance(message);
            // What Enter could not apply is still pending.
            if let Some((field, true)) = about
                && self.refused(field)
            {
                self.written = Some(field);
            }
            return task;
        };
        if matches!(message, Message::Reference(Msg::Leave)) {
            self.declarations.forget_buffers();
            self.contents.forget_typed();
            self.refresh_selection_keeping_symbol();
            return self.advance(message);
        }
        let applied = self.advance(before.applied());
        let refused = self.refused(before);
        if refused && keeps(&message) {
            self.written = Some(before);
            // It waits until the value is corrected or given up.
            if acts(&message) {
                return applied;
            }
        }
        let why = refused.then_some(self.status);
        let task = Task::batch([applied, self.advance(message)]);
        // The text is gone with its field; why it was not taken is not.
        if let Some(why) = why {
            self.status = why;
        }
        task
    }

    /// Whether what `field` held was not taken.
    fn refused(&self, field: Field) -> bool {
        match field {
            Field::Name => self.name_error.is_some(),
            Field::Given => self.value_refused(),
            _ => self.declarations.error.is_some(),
        }
    }
}

#[cfg(test)]
mod tests;
