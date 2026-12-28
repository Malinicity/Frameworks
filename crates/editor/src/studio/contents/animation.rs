//! The states, aliases, layers, transitions and parameters of a state machine of
//! animations. Each change is one edit of the machine, so each is one step of
//! history; the preview changes nothing.

use crate::studio::{DockTab, Studio};
use drafts::{draft, free, joining, written};
use visual::authoring::{Outcome, Refactor};
use visual::graph::Float;
use visual::semantic::{
    Animation, AnimationCondition, AnimationEdit, ParameterValue, PartId, TransitionDraft,
};

mod checks;
mod drafts;
mod marks;
mod messages;
mod motion;
mod preview;
mod rules;

pub use checks::{Flag, flags, issues, part_label, state_name, when_label};
pub use marks::clips;
pub use messages::{Chosen, Msg, Pick, Typed};
pub use preview::{Preview, Try};
pub use rules::offered;

const NOTHING_LEFT: &str =
    "The transition already waits for all this machine offers: add a parameter first.";

#[derive(Default)]
pub struct State {
    /// The chosen part; the machine when there is none or it is gone.
    open: Option<PartId>,
    pub picking: Option<Pick>,
    pub typed: Option<(Typed, String)>,
    pub preview: Option<Preview>,
}

impl State {
    pub fn chosen<'a>(&self, machine: &'a Animation) -> Chosen<'a> {
        let Some(id) = self.open else {
            return Chosen::Machine;
        };
        if let Some(held) = machine.state(id) {
            return Chosen::State(held);
        }
        if let Some(held) = machine.layer(id) {
            return Chosen::Layer(held);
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
        let chosen = self.chosen(machine);
        match (part, chosen) {
            (Typed::Player, _) => machine.player.to_string(),
            (Typed::RootTrack, _) => machine.root.track.to_string(),
            (Typed::RootPosition, _) => machine.root.position.to_string(),
            (Typed::RootRotation, _) => machine.root.rotation.to_string(),
            (Typed::StateName, Chosen::State(held)) => held.name.to_string(),
            (Typed::LayerName, Chosen::Layer(held)) => held.name.to_string(),
            (Typed::Weight, Chosen::Layer(held)) => match held.weight {
                visual::semantic::LayerWeight::Fixed(weight) => weight.get().to_string(),
                visual::semantic::LayerWeight::Parameter(_) => String::new(),
            },
            (Typed::Tracks, Chosen::Layer(held)) => held.tracks.join(", "),
            (Typed::Fade, Chosen::Transition(held)) => held.fade.get().to_string(),
            (Typed::Priority, Chosen::Transition(held)) => held.priority.to_string(),
            (Typed::ParameterName, Chosen::Parameter(held)) => held.name.to_string(),
            (Typed::ParameterStart, Chosen::Parameter(held)) => match held.start {
                ParameterValue::Number(start) => start.get().to_string(),
                ParameterValue::Flag(_) => String::new(),
            },
            (Typed::MarkName(_) | Typed::NotifyTime(_) | Typed::CurveKeys(_), _) => {
                marks::shown(part, machine)
            }
            (Typed::Speed, Chosen::State(held)) => held.speed.get().to_string(),
            (Typed::Against(at), Chosen::Transition(held)) => {
                match held.when.get(usize::from(at)) {
                    Some(AnimationCondition::Compare { against, .. }) => against.get().to_string(),
                    _ => String::new(),
                }
            }
            (Typed::TryValue(id), _) => {
                let preview = self.preview.as_ref();
                let value = preview.and_then(|held| held.value(machine, id));
                match value {
                    Some(ParameterValue::Number(held)) => held.get().to_string(),
                    Some(ParameterValue::Flag(_)) | None => String::new(),
                }
            }
            _ => motion::shown(part, chosen),
        }
    }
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
        // Who works on its states no longer means the machine itself by the Delete key.
        self.declarations.explored = false;
        match message {
            Msg::Open(part) => self.contents.animation.open(part),
            Msg::Pick(list) => {
                let open = &mut self.contents.animation.picking;
                *open = (*open != Some(list)).then_some(list);
            }
            Msg::Type(part, text) => self.contents.animation.typed = Some((part, text)),
            Msg::Commit(part @ Typed::TryValue(id)) => self.try_value(part, id),
            Msg::Commit(part) => self.commit_machine_field(part),
            Msg::Try(what) => self.try_machine(what),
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
        let found = motion::changed(&message, machine, chosen)
            .or_else(|| marks::changed(&message, machine, chosen))
            .or_else(|| rules::changed(&message, machine, chosen));
        if let Some((status, edit)) = found {
            self.edit_machine(status, edit);
            return;
        }
        let taken = || machine.parameters.iter().map(|held| &*held.name);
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
            (Msg::AddAlias, _) => {
                let taken = machine.states.iter().map(|held| &*held.name);
                let name = free("Alias", taken);
                let edit = AnimationEdit::AddAlias { name };
                return self.make_part("Alias added", edit);
            }
            (Msg::AddLayer, _) => {
                let taken = machine.layers.iter().map(|held| &*held.name);
                let name = free("Layer", taken);
                let edit = AnimationEdit::AddLayer { name };
                return self.make_part("Layer added", edit);
            }
            (Msg::AddTransition, _) => {
                let Some(draft) = joining(machine, chosen) else {
                    return;
                };
                let edit = AnimationEdit::AddTransition(draft);
                return self.make_part("Transition added", edit);
            }
            (Msg::AddParameter(flag), _) => {
                let (name, start) = match flag {
                    Some(flag) => (flag.name, flag.start),
                    None => (free("parameter", taken()), ParameterValue::Flag(false)),
                };
                let edit = AnimationEdit::AddParameter { name, start };
                return self.make_part("Parameter added", edit);
            }
            (Msg::AddNumber, _) => {
                let edit = AnimationEdit::AddParameter {
                    name: free("number", taken()),
                    start: ParameterValue::Number(Float::ZERO),
                };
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
                    start: ParameterValue::Flag(start),
                };
                ("Parameter changed", edit)
            }
            (Msg::Delete, _) => return self.delete_part(),
            // A transition waits for each thing once; no edit was found.
            (Msg::AddCondition, Chosen::Transition(_)) => return self.refuse(NOTHING_LEFT),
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
            Chosen::Layer(held) => (AnimationEdit::RemoveLayer(held.id), None),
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
