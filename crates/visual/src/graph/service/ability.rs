//! The nodes of an ability graph: the events the world calls, what a run does
//! to its owner and the things it can wait for. They exist only in the graphs
//! of a class marked as an ability.
//!
//! Each is stated once, as data: the pins it shows, what it is called and what
//! it says. The contract, the compiler and the editor read it from here.

use super::Carried;
use crate::graph::Pin;

/// What calls into an ability.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum AbilityEvent {
    Activated,
    InputPressed,
    InputReleased,
    Ended,
    Granted,
    Removed,
}

/// A node an ability graph has and no other graph.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum AbilityNode {
    On(AbilityEvent),
    Commit,
    End,
    Apply,
    Cue,
    AddCue,
    RemoveCue,
    Send,
    Level,
    Attribute,
    HasTag,
    Repeat,
    Condition,
    WaitEvent,
    WaitPress,
    WaitRelease,
    WaitConfirm,
    TagAdded,
    TagRemoved,
    AttributeChanged,
    Threshold,
    EffectApplied,
    EffectRemoved,
    OwnerRow,
}

/// What kind of thing a node is, which says how its pins run.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AbilityShape {
    /// Where execution begins: no way in.
    Event,
    /// Does something and goes on.
    Action,
    /// Only looks: no execution pins.
    Read,
    /// Goes on when something happens.
    Wait,
}

pub type AbilityPart = (&'static str, Carried);

/// The rules of the game a text input names a row of.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Named {
    /// The structure of the table whose rows are named.
    pub table: &'static str,
    /// Whether an empty name is a choice of its own: nothing, or any.
    pub may_be_empty: bool,
}

const fn row_of(table: &'static str) -> Option<Named> {
    Some(Named {
        table,
        may_be_empty: false,
    })
}

const fn any_or_row_of(table: &'static str) -> Option<Named> {
    Some(Named {
        table,
        may_be_empty: true,
    })
}

const TAG: AbilityPart = ("Tag", Carried::Text);
const TARGET: AbilityPart = ("To Target", Carried::Boolean);
const PLACE: Carried = Carried::Builtin(crate::graph::Builtin::Vector3);

impl AbilityNode {
    pub const ALL: [Self; 29] = [
        Self::On(AbilityEvent::Activated),
        Self::On(AbilityEvent::InputPressed),
        Self::On(AbilityEvent::InputReleased),
        Self::On(AbilityEvent::Ended),
        Self::On(AbilityEvent::Granted),
        Self::On(AbilityEvent::Removed),
        Self::Commit,
        Self::End,
        Self::Apply,
        Self::Cue,
        Self::AddCue,
        Self::RemoveCue,
        Self::Send,
        Self::Level,
        Self::Attribute,
        Self::HasTag,
        Self::Repeat,
        Self::Condition,
        Self::WaitEvent,
        Self::WaitPress,
        Self::WaitRelease,
        Self::WaitConfirm,
        Self::TagAdded,
        Self::TagRemoved,
        Self::AttributeChanged,
        Self::Threshold,
        Self::EffectApplied,
        Self::EffectRemoved,
        Self::OwnerRow,
    ];

    pub const fn shape(self) -> AbilityShape {
        match self {
            Self::On(_) => AbilityShape::Event,
            Self::Commit
            | Self::End
            | Self::Apply
            | Self::Cue
            | Self::AddCue
            | Self::RemoveCue
            | Self::Send => AbilityShape::Action,
            Self::Level | Self::Attribute | Self::HasTag | Self::OwnerRow => AbilityShape::Read,
            _ => AbilityShape::Wait,
        }
    }

    /// The data inputs, at `Pin::Slot` of their position.
    pub const fn takes(self) -> &'static [AbilityPart] {
        match self {
            Self::End => &[("Cancelled", Carried::Boolean)],
            Self::Apply => &[
                ("Effect", Carried::Text),
                TARGET,
                ("Caller Tag", Carried::Text),
                ("Caller Value", Carried::Float),
                ("Second Caller Tag", Carried::Text),
                ("Second Caller Value", Carried::Float),
            ],
            // The later pins go last: a saved graph names a pin by its place.
            Self::Cue => &[
                TAG,
                TARGET,
                ("Location", PLACE),
                ("Normal", PLACE),
                ("Magnitude", Carried::Float),
                ("Target Instigates", Carried::Boolean),
            ],
            Self::AddCue | Self::RemoveCue => &[TAG],
            Self::Send => &[TAG, ("Magnitude", Carried::Float), TARGET],
            Self::Attribute => &[
                ("Attribute", Carried::Text),
                ("Of Target", Carried::Boolean),
            ],
            Self::HasTag => &[TAG, ("Of Target", Carried::Boolean)],
            Self::Repeat => &[("Interval", Carried::Float), ("Times", Carried::Integer)],
            Self::Condition => &[("Condition", Carried::Boolean)],
            Self::WaitEvent => &[
                TAG,
                ("Exact", Carried::Boolean),
                ("Request Tag", Carried::Text),
            ],
            Self::TagAdded | Self::TagRemoved => &[TAG],
            Self::AttributeChanged => &[("Attribute", Carried::Text)],
            Self::Threshold => &[
                ("Attribute", Carried::Text),
                ("At Least", Carried::Boolean),
                ("Value", Carried::Float),
            ],
            Self::EffectApplied | Self::EffectRemoved => &[("Effect Tag", Carried::Text)],
            Self::OwnerRow => &[("Of Target", Carried::Boolean)],
            Self::On(_)
            | Self::Commit
            | Self::Level
            | Self::WaitPress
            | Self::WaitRelease
            | Self::WaitConfirm => &[],
        }
    }

    /// Which table the data input at `slot` names a row of. Every text input
    /// does; the compiler and the editor read it here.
    pub const fn names(self, slot: u8) -> Option<Named> {
        match (self, slot) {
            (Self::Apply, 0) => row_of("Effect"),
            (Self::Attribute | Self::AttributeChanged | Self::Threshold, 0) => row_of("Attribute"),
            (
                Self::Cue
                | Self::AddCue
                | Self::RemoveCue
                | Self::Send
                | Self::HasTag
                | Self::TagAdded
                | Self::TagRemoved
                | Self::WaitEvent,
                0,
            ) => row_of("Tag"),
            (Self::Apply, 2 | 4)
            | (Self::WaitEvent, 2)
            | (Self::EffectApplied | Self::EffectRemoved, 0) => any_or_row_of("Tag"),
            _ => None,
        }
    }

    /// The data outputs, at `Pin::Slot` of their position.
    pub const fn gives(self) -> &'static [AbilityPart] {
        match self {
            Self::On(AbilityEvent::Activated) => &[
                ("Level", Carried::Float),
                ("Magnitude", Carried::Float),
                ("From Event", Carried::Boolean),
                ("Has Target", Carried::Boolean),
            ],
            Self::On(AbilityEvent::Ended) => &[("Cancelled", Carried::Boolean)],
            Self::Level => &[("Level", Carried::Float)],
            Self::Attribute => &[("Value", Carried::Float)],
            Self::HasTag => &[("Has", Carried::Boolean)],
            Self::Repeat => &[("Index", Carried::Integer)],
            Self::WaitEvent => &[("Magnitude", Carried::Float)],
            Self::WaitConfirm => &[("Confirmed", Carried::Boolean)],
            Self::AttributeChanged => &[("New Value", Carried::Float)],
            Self::OwnerRow => &[("Row Name", Carried::Text)],
            _ => &[],
        }
    }

    /// The execution outputs, with what each is called.
    pub const fn ways(self) -> &'static [(Pin, &'static str)] {
        match self {
            Self::Repeat => &[(Pin::Body, "Each"), (Pin::Completed, "Completed")],
            Self::Commit | Self::Apply => &[(Pin::Next, ""), (Pin::False, "Failed")],
            _ => match self.shape() {
                AbilityShape::Event | AbilityShape::Action => &[(Pin::Next, "")],
                AbilityShape::Wait => &[(Pin::Completed, "")],
                AbilityShape::Read => &[],
            },
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            Self::On(AbilityEvent::Activated) => "Activated",
            Self::On(AbilityEvent::InputPressed) => "Input Pressed",
            Self::On(AbilityEvent::InputReleased) => "Input Released",
            Self::On(AbilityEvent::Ended) => "Ended",
            Self::On(AbilityEvent::Granted) => "Granted",
            Self::On(AbilityEvent::Removed) => "Removed",
            Self::Commit => "Commit Ability",
            Self::End => "End Ability",
            Self::Apply => "Apply Effect",
            Self::Cue => "Execute Cue",
            Self::AddCue => "Add Cue",
            Self::RemoveCue => "Remove Cue",
            Self::Send => "Send Gameplay Event",
            Self::Level => "Ability Level",
            Self::Attribute => "Get Attribute",
            Self::HasTag => "Has Tag",
            Self::Repeat => "Repeat Every",
            Self::Condition => "Wait Condition",
            Self::WaitEvent => "Wait Gameplay Event",
            Self::WaitPress => "Wait Input Press",
            Self::WaitRelease => "Wait Input Release",
            Self::WaitConfirm => "Wait Confirm or Cancel",
            Self::TagAdded => "Wait Tag Added",
            Self::TagRemoved => "Wait Tag Removed",
            Self::AttributeChanged => "Wait Attribute Change",
            Self::Threshold => "Wait Attribute Threshold",
            Self::EffectApplied => "Wait Effect Applied",
            Self::EffectRemoved => "Wait Effect Removed",
            Self::OwnerRow => "Owner Row Name",
        }
    }

    /// The word a document and an agent know it by.
    pub const fn word(self) -> &'static str {
        match self {
            Self::On(AbilityEvent::Activated) => "ability-activated",
            Self::On(AbilityEvent::InputPressed) => "ability-pressed",
            Self::On(AbilityEvent::InputReleased) => "ability-released",
            Self::On(AbilityEvent::Ended) => "ability-ended",
            Self::On(AbilityEvent::Granted) => "ability-granted",
            Self::On(AbilityEvent::Removed) => "ability-removed",
            Self::Commit => "ability-commit",
            Self::End => "ability-end",
            Self::Apply => "ability-apply",
            Self::Cue => "ability-cue",
            Self::AddCue => "ability-cue-add",
            Self::RemoveCue => "ability-cue-remove",
            Self::Send => "ability-send",
            Self::Level => "ability-level",
            Self::Attribute => "ability-attribute",
            Self::HasTag => "ability-has-tag",
            Self::Repeat => "ability-repeat",
            Self::Condition => "ability-condition",
            Self::WaitEvent => "ability-event",
            Self::WaitPress => "ability-press",
            Self::WaitRelease => "ability-release",
            Self::WaitConfirm => "ability-confirm",
            Self::TagAdded => "ability-tag-added",
            Self::TagRemoved => "ability-tag-removed",
            Self::AttributeChanged => "ability-attribute-changed",
            Self::Threshold => "ability-threshold",
            Self::EffectApplied => "ability-effect-applied",
            Self::EffectRemoved => "ability-effect-removed",
            Self::OwnerRow => "ability-owner-row",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::On(AbilityEvent::Activated) => {
                "Runs when the ability is activated. Magnitude and Has Target come from the event that activated it."
            }
            Self::On(AbilityEvent::InputPressed) => {
                "Runs when the input of the ability is pressed while it is running."
            }
            Self::On(AbilityEvent::InputReleased) => {
                "Runs when the input of the ability is released while it is running."
            }
            Self::On(AbilityEvent::Ended) => "Runs when a run of the ability ends.",
            Self::On(AbilityEvent::Granted) => "Runs when the ability is given to its owner.",
            Self::On(AbilityEvent::Removed) => "Runs when the ability is taken from its owner.",
            Self::Commit => "Pays the cost and starts the cooldown of the ability.",
            Self::End => "Ends this run of the ability.",
            Self::Apply => {
                "Applies an effect of the table of effects, to the owner or to the target of the event. It can bring up to two numbers, each under its own tag: a pair with an empty tag brings nothing."
            }
            Self::Cue => {
                "Plays a cue once, on the owner or on the target of the event. Location and Normal say where, and the way the surface there faces; left unwired they say nothing. Magnitude says how much. Target Instigates names who caused it: the target of the event when true, the owner when false, and the usual one when unwired."
            }
            Self::AddCue => {
                "Starts a cue on the owner that plays until it is removed, or until this run ends."
            }
            Self::RemoveCue => "Stops the cues with the tag that this run added.",
            Self::Send => {
                "Sends a gameplay event to the owner or to the target of the event, which the graph of that actor answers."
            }
            Self::Level => "The level of the ability.",
            Self::Attribute => "The current value of an attribute of the owner or of the target.",
            Self::HasTag => "Whether the owner or the target holds the tag or one under it.",
            Self::Repeat => {
                "Runs Each every so many seconds, the number of times asked or without end when zero, then Completed. A negative number runs Each not once and goes to Completed at the next update."
            }
            Self::Condition => "Goes on when the condition holds, asked again at every update.",
            Self::WaitEvent => {
                "Goes on when the owner receives a gameplay event with the tag. With a Request Tag it first waits, then sends the owner an event with that tag, so an answer sent at once is heard."
            }
            Self::WaitPress => "Goes on when the input of the ability is pressed.",
            Self::WaitRelease => "Goes on when the input of the ability is released.",
            Self::WaitConfirm => "Goes on when the player confirms or cancels.",
            Self::TagAdded => "Goes on when the owner gets the tag or one under it.",
            Self::TagRemoved => "Goes on when the owner holds neither the tag nor one under it.",
            Self::AttributeChanged => "Goes on when the attribute of the owner changes.",
            Self::Threshold => {
                "Goes on when the attribute of the owner is at least, or at most, the value. At once if it already is."
            }
            Self::EffectApplied => {
                "Goes on when an effect with the asset tag is applied to the owner; any effect when the tag is empty."
            }
            Self::EffectRemoved => {
                "Goes on when an effect with the asset tag is removed from the owner; any effect when the tag is empty."
            }
            Self::OwnerRow => {
                "The row of the game's tables that stands for the owner or for the target of the event: the row_name of its ability system component. Empty when none was named."
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::AbilityNode;
    use crate::graph::Carried;

    #[test]
    fn every_text_input_and_no_other_names_a_row_of_a_table() {
        for node in AbilityNode::ALL {
            for (slot, part) in (0..).zip(node.takes()) {
                let text = part.1 == Carried::Text;
                assert_eq!(node.names(slot).is_some(), text, "{node:?} {}", part.0);
            }
        }
    }
}
