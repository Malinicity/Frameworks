//! The states, transitions and parameters of a state machine of animations.
//! Each change is one edit of the machine, so each is one step of history.

use super::number;
use crate::studio::{DockTab, Studio};
use visual::authoring::{Outcome, Refactor};
use visual::graph::{Float, SymbolId};
use visual::semantic::{
    Animation, AnimationCondition, AnimationEdit, AnimationParameter, AnimationState,
    AnimationTransition, PartId, TransitionDraft,
};

mod checks;

pub use checks::{Flag, flags, issues, part_label, state_name, when_label};

/// The crossfade a new transition has, in seconds.
const FADE: f64 = 0.2;
const NOT_A_PRIORITY: &str = "Write a whole number from 0 to 255";

/// A field of the chosen part that is typed in.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Typed {
    Player,
    StateName,
    Clip,
    Fade,
    Priority,
    ParameterName,
}

/// A list of choices that opens under its button.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Pick {
    Class,
    /// The variable of a new parameter.
    NewParameter,
    /// The variable the chosen parameter is.
    Variable,
    From,
    To,
    Condition,
}

#[derive(Clone, Debug)]
pub enum Msg {
    /// Choose the part the fields are about; none for the machine itself.
    Open(Option<PartId>),
    /// Open a list of choices, or close it.
    Pick(Pick),
    Class(Option<SymbolId>),
    AddState,
    Entry,
    AddTransition,
    From(PartId),
    To(PartId),
    Condition(AnimationCondition),
    /// A parameter for this variable, or one of a new name.
    AddParameter(Option<Flag>),
    /// Make the chosen parameter the one of this variable.
    Variable(Flag),
    Starts(bool),
    /// Delete the chosen part.
    Delete,
    Type(Typed, String),
    Commit(Typed),
}

/// What the fields are about.
#[derive(Clone, Copy)]
pub enum Chosen<'a> {
    Machine,
    State(&'a AnimationState),
    Transition(&'a AnimationTransition),
    Parameter(&'a AnimationParameter),
}

impl Chosen<'_> {
    pub const fn id(self) -> Option<PartId> {
        match self {
            Self::Machine => None,
            Self::State(held) => Some(held.id),
            Self::Transition(held) => Some(held.id),
            Self::Parameter(held) => Some(held.id),
        }
    }
}

#[derive(Default)]
pub struct State {
    /// The chosen part; the machine when there is none or it is gone.
    open: Option<PartId>,
    pub picking: Option<Pick>,
    pub typed: Option<(Typed, String)>,
}

impl State {
    pub fn chosen<'a>(&self, machine: &'a Animation) -> Chosen<'a> {
        let Some(id) = self.open else {
            return Chosen::Machine;
        };
        if let Some(held) = machine.state(id) {
            return Chosen::State(held);
        }
        if let Some(held) = machine.transition(id) {
            return Chosen::Transition(held);
        }
        if let Some(held) = machine.parameter(id) {
            return Chosen::Parameter(held);
        }
        Chosen::Machine
    }

    pub fn open(&mut self, part: Option<PartId>) {
        self.open = part;
        self.picking = None;
        self.typed = None;
    }

    /// What the field shows: what is typed in it, or else what `machine` says.
    pub fn text(&self, part: Typed, machine: &Animation) -> String {
        if let Some((typed, text)) = &self.typed
            && *typed == part
        {
            return text.clone();
        }
        match (part, self.chosen(machine)) {
            (Typed::Player, _) => machine.player.to_string(),
            (Typed::StateName, Chosen::State(held)) => held.name.to_string(),
            (Typed::Clip, Chosen::State(held)) => held.clip.to_string(),
            (Typed::Fade, Chosen::Transition(held)) => held.fade.get().to_string(),
            (Typed::Priority, Chosen::Transition(held)) => held.priority.to_string(),
            (Typed::ParameterName, Chosen::Parameter(held)) => held.name.to_string(),
            _ => String::new(),
        }
    }
}

const fn draft(held: &AnimationTransition) -> TransitionDraft {
    TransitionDraft {
        from: held.from,
        to: held.to,
        fade: held.fade,
        priority: held.priority,
        condition: held.condition,
    }
}

/// `base`, or `base` with the first number that no name of `taken` has.
fn free<'a>(base: &str, taken: impl Iterator<Item = &'a str> + Clone) -> Box<str> {
    let mut name = String::from(base);
    let mut number = 1_usize;
    while taken.clone().any(|held| held == name) {
        number = number.saturating_add(1);
        name = [base, &number.to_string()].concat();
    }
    name.into()
}

/// The transition a new one starts as: from the chosen state, to the first it
/// does not lead to yet, at the end of the clip.
fn joining(machine: &Animation, chosen: Chosen<'_>) -> Option<TransitionDraft> {
    let from = match chosen {
        Chosen::State(held) => held.id,
        Chosen::Transition(held) if machine.state(held.from).is_some() => held.from,
        _ => machine.entry,
    };
    let others = || machine.states.iter().filter(|state| state.id != from);
    let joined = |to| {
        let mut held = machine.transitions.iter();
        held.any(|held| held.from == from && held.to == to)
    };
    let to = others().find(|state| !joined(state.id));
    let to = to.or_else(|| others().next())?.id;
    Some(TransitionDraft {
        from,
        to,
        fade: Float::new(FADE)?,
        priority: 0,
        condition: AnimationCondition::AtEnd,
    })
}

/// The edit that writes `text` in the field `part`, if it is one of `chosen`.
fn written(
    part: Typed,
    text: &str,
    machine: &Animation,
    chosen: Chosen<'_>,
) -> Result<Option<AnimationEdit>, &'static str> {
    Ok(Some(match (part, chosen) {
        (Typed::Player, Chosen::Machine) => AnimationEdit::Bind {
            class: machine.class,
            player: text.trim().into(),
        },
        (Typed::StateName, Chosen::State(held)) => AnimationEdit::RenameState {
            state: held.id,
            name: text.trim().into(),
        },
        (Typed::Clip, Chosen::State(held)) => AnimationEdit::SetClip {
            state: held.id,
            clip: text.trim().into(),
        },
        (Typed::Fade, Chosen::Transition(held)) => AnimationEdit::SetTransition {
            transition: held.id,
            draft: TransitionDraft {
                fade: number(text)?,
                ..draft(held)
            },
        },
        (Typed::Priority, Chosen::Transition(held)) => AnimationEdit::SetTransition {
            transition: held.id,
            draft: TransitionDraft {
                priority: text.trim().parse().map_err(|_| NOT_A_PRIORITY)?,
                ..draft(held)
            },
        },
        (Typed::ParameterName, Chosen::Parameter(held)) => AnimationEdit::SetParameter {
            parameter: held.id,
            name: text.trim().into(),
            start: held.start,
        },
        _ => return Ok(None),
    }))
}

impl Studio {
    fn machine(&self) -> Option<&Animation> {
        self.content()?.animation()
    }

    /// Carry `edit` out on the inspected machine as one step.
    fn edit_machine(&mut self, status: &'static str, edit: AnimationEdit) -> Option<Outcome> {
        let id = self.content()?.id;
        self.refactored(&Refactor::EditAnimation { id, edit }, status)
    }

    /// Make a part with `edit` and choose it.
    fn make_part(&mut self, status: &'static str, edit: AnimationEdit) {
        let made = self.edit_machine(status, edit).and_then(|held| held.part);
        if made.is_some() {
            self.contents.animation.open(made);
        }
    }

    /// Show the part `part` of the inspected machine; zero is the machine.
    pub(in crate::studio) fn show_part(&mut self, part: u32) {
        let part = (part != 0).then_some(PartId(part));
        self.contents.animation.open(part);
        self.dock = DockTab::Animation;
        self.diagnostics = true;
    }

    pub(super) fn animation_message(&mut self, message: Msg) {
        // Who works on its states no longer means the machine itself by the
        // Delete key.
        self.declarations.explored = false;
        match message {
            Msg::Open(part) => self.contents.animation.open(part),
            Msg::Pick(list) => {
                let open = &mut self.contents.animation.picking;
                *open = (*open != Some(list)).then_some(list);
            }
            Msg::Type(part, text) => self.contents.animation.typed = Some((part, text)),
            Msg::Commit(part) => self.commit_machine_field(part),
            message => {
                self.contents.animation.picking = None;
                self.change_machine(message);
            }
        }
    }

    fn change_machine(&mut self, message: Msg) {
        let Some(machine) = self.machine() else {
            return;
        };
        let chosen = self.contents.animation.chosen(machine);
        let (status, edit) = match (message, chosen) {
            (Msg::Class(class), _) => {
                let player = machine.player.clone();
                ("Class changed", AnimationEdit::Bind { class, player })
            }
            (Msg::AddState, _) => {
                let taken = machine.states.iter().map(|held| &*held.name);
                let edit = AnimationEdit::AddState {
                    name: free("State", taken),
                    clip: "".into(),
                };
                return self.make_part("State added", edit);
            }
            (Msg::AddTransition, _) => {
                let Some(draft) = joining(machine, chosen) else {
                    return;
                };
                let edit = AnimationEdit::AddTransition(draft);
                return self.make_part("Transition added", edit);
            }
            (Msg::AddParameter(flag), _) => {
                let taken = machine.parameters.iter().map(|held| &*held.name);
                let (name, start) = match flag {
                    Some(flag) => (flag.name, flag.start),
                    None => (free("parameter", taken), false),
                };
                let edit = AnimationEdit::AddParameter { name, start };
                return self.make_part("Parameter added", edit);
            }
            (Msg::Entry, Chosen::State(held)) => {
                ("Entry changed", AnimationEdit::SetEntry(held.id))
            }
            (Msg::From(from), Chosen::Transition(held)) => {
                let draft = TransitionDraft {
                    from,
                    ..draft(held)
                };
                changed(held.id, draft)
            }
            (Msg::To(to), Chosen::Transition(held)) => {
                let draft = TransitionDraft { to, ..draft(held) };
                changed(held.id, draft)
            }
            (Msg::Condition(condition), Chosen::Transition(held)) => {
                let draft = TransitionDraft {
                    condition,
                    ..draft(held)
                };
                changed(held.id, draft)
            }
            (Msg::Variable(flag), Chosen::Parameter(held)) => {
                let edit = AnimationEdit::SetParameter {
                    parameter: held.id,
                    name: flag.name,
                    start: flag.start,
                };
                ("Parameter changed", edit)
            }
            (Msg::Starts(start), Chosen::Parameter(held)) => {
                let edit = AnimationEdit::SetParameter {
                    parameter: held.id,
                    name: held.name.clone(),
                    start,
                };
                ("Parameter changed", edit)
            }
            (Msg::Delete, _) => return self.delete_part(),
            _ => return,
        };
        self.edit_machine(status, edit);
    }

    fn delete_part(&mut self) {
        let Some(machine) = self.machine() else {
            return;
        };
        let (edit, next) = match self.contents.animation.chosen(machine) {
            Chosen::Machine => return,
            Chosen::State(held) => (AnimationEdit::DeleteState(held.id), Some(machine.entry)),
            Chosen::Transition(held) => {
                let from = machine.state(held.from).map(|state| state.id);
                (AnimationEdit::RemoveTransition(held.id), from)
            }
            Chosen::Parameter(held) => (AnimationEdit::RemoveParameter(held.id), None),
        };
        let status = "Deleted · Ctrl+Z restores it";
        if self.edit_machine(status, edit).is_some() {
            self.contents.animation.open(next);
        }
    }

    fn commit_machine_field(&mut self, part: Typed) {
        let typed = self.contents.animation.typed.take();
        let Some((_, text)) = typed.filter(|(held, _)| *held == part) else {
            return;
        };
        let Some(machine) = self.machine() else {
            return;
        };
        let chosen = self.contents.animation.chosen(machine);
        match written(part, &text, machine, chosen) {
            Ok(Some(edit)) => {
                self.edit_machine("State machine changed", edit);
            }
            Ok(None) => {}
            Err(why) => self.refuse(why),
        }
        // What was refused stays typed, beside the reason.
        if self.declarations.error.is_some() {
            self.contents.animation.typed = Some((part, text));
        }
    }
}

const fn changed(transition: PartId, draft: TransitionDraft) -> (&'static str, AnimationEdit) {
    let edit = AnimationEdit::SetTransition { transition, draft };
    ("Transition changed", edit)
}
