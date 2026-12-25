//! The states, aliases, layers, transitions and parameters of a state machine of
//! animations. Each change is one edit of the machine, so each is one step of
//! history; the preview changes nothing.

use crate::studio::{DockTab, Studio};
use drafts::{draft, free, joining, written};
use visual::authoring::{Outcome, Refactor};
use visual::graph::{Float, SymbolId};
use visual::semantic::{
    Animation, AnimationCondition, AnimationEdit, AnimationLayer, AnimationParameter,
    AnimationState, AnimationTransition, BlendSync, Comparison, ParameterValue, PartId,
    TransitionDraft,
};

mod checks;
mod drafts;
mod marks;
mod motion;
mod preview;
mod rules;

pub use checks::{Flag, flags, issues, part_label, state_name, when_label};
pub use marks::clips;
pub use preview::{Preview, Try};

/// A field of the chosen part that is typed in.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Typed {
    Player,
    StateName,
    /// The one clip of a state or layer.
    Clip,
    /// The clip and the place of a point of a blend space.
    PointClip(u8),
    PointX(u8),
    PointY(u8),
    /// The bounds, divisions and smoothing of an axis of a blend space.
    AxisLow(u8),
    AxisHigh(u8),
    AxisDivisions(u8),
    AxisSmoothing(u8),
    /// The bones a layer touches with their descendants, separated by commas.
    Branches,
    LayerName,
    Weight,
    /// The tracks of a layer, separated by commas.
    Tracks,
    RootTrack,
    RootPosition,
    RootRotation,
    Fade,
    Priority,
    ParameterName,
    /// What a number parameter starts with.
    ParameterStart,
    /// The signal of a notify or the variable of a curve.
    MarkName(PartId),
    /// The time of a notify, in seconds.
    NotifyTime(PartId),
    /// The keys of a curve, as `time:value` separated by commas.
    CurveKeys(PartId),
    /// The value a transition compares its number with.
    Against,
    /// The value of a number parameter in the preview.
    TryValue(PartId),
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
    /// How a transition compares its number.
    Comparison,
    /// Whether a state or layer plays a clip or a blend space.
    Plays,
    /// The parameter of an axis of a blend space.
    Axis(u8),
    /// What says the weight of a layer.
    Weighed,
    /// How the clips of a blend space keep time.
    Sync,
    /// The clip of a notify or curve.
    MarkClip(PartId),
}

#[derive(Clone, Debug)]
pub enum Msg {
    /// Choose the part the fields are about; none for the machine itself.
    Open(Option<PartId>),
    /// Open a list of choices, or close it.
    Pick(Pick),
    Class(Option<SymbolId>),
    AddState,
    AddAlias,
    /// Have the chosen alias stand for this state, or no more; none is every
    /// state.
    Stands(Option<PartId>),
    Comparison(Comparison),
    Try(Try),
    AddLayer,
    Entry,
    AddTransition,
    From(PartId),
    To(PartId),
    Condition(AnimationCondition),
    /// A parameter for this variable, or a flag of a new name.
    AddParameter(Option<Flag>),
    /// A number parameter of a new name.
    AddNumber,
    /// Make the chosen parameter the one of this variable.
    Variable(Flag),
    Starts(bool),
    /// Play a clip, or a blend space of one or two axes.
    Plays(usize),
    /// Give this axis of the blend space this parameter.
    Axis(usize, PartId),
    AddPoint,
    RemovePoint(u8),
    /// Whether the layer is added to what is below instead of replacing it.
    Additive(bool),
    /// The parameter that weighs the layer; none for a fixed weight.
    Weighed(Option<PartId>),
    /// Whether this axis of the blend space snaps to its grid.
    Snap(usize, bool),
    Sync(BlendSync),
    LayerSynced(bool),
    /// A notify on the first clip of the chosen state or layer.
    AddNotify,
    /// A curve on the first clip of the chosen state or layer.
    AddCurve,
    /// Delete a notify or a curve.
    RemoveMark(PartId),
    /// Put a notify or curve on another clip.
    MarkClip(PartId, Box<str>),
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
    Layer(&'a AnimationLayer),
    Transition(&'a AnimationTransition),
    Parameter(&'a AnimationParameter),
}

impl Chosen<'_> {
    pub const fn id(self) -> Option<PartId> {
        match self {
            Self::Machine => None,
            Self::State(held) => Some(held.id),
            Self::Layer(held) => Some(held.id),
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
            (Typed::Against, Chosen::Transition(held)) => match held.condition {
                AnimationCondition::Compare { against, .. } => against.get().to_string(),
                AnimationCondition::AtEnd | AnimationCondition::Parameter(_) => String::new(),
            },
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
                    start: ParameterValue::Flag(start),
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
