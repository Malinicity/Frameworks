//! A second conversation, written by hand: one line and it ends.

use super::written;
use dialogue_core::run::Cx;
use dialogue_core::{
    DialogueId, Input, Library, Prompt, Script, Segment, SpeakerId, StateId, Step,
};

pub(super) const GOSSIP: DialogueId = DialogueId(1);
pub(super) const GOSSIP_STATES: usize = 2;

static LINE: [Segment; 1] = [Segment::Plain("Have you heard?")];
struct Gossip;

impl Script for Gossip {
    fn hash(&self) -> u64 {
        7
    }

    fn advance(&self, cx: &mut Cx<'_>, _input: Input) -> Step {
        match cx.session.state().0 {
            0 => {
                cx.session.goto(StateId(1));
                cx.presenting(StateId(0));
                Step::Prompt(Prompt::Line {
                    speaker: SpeakerId(1),
                    portrait: 0,
                    text: &LINE,
                    voice: None,
                })
            }
            _ => Step::End,
        }
    }

    fn restore_prompt(&self, _: StateId, _: StateId, _: (u16, u16)) -> Option<Prompt> {
        None
    }
}

/// The written dialogues and this one.
pub(super) struct Both;

impl Library for Both {
    fn script(&self, id: DialogueId) -> Option<&dyn Script> {
        if id == GOSSIP {
            Some(&Gossip)
        } else {
            written::Dialogues.script(id)
        }
    }
}
