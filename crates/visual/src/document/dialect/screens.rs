//! What the widgets, state machines and breakpoints of a document say that an
//! older schema could not.

use super::DocumentData;
use crate::semantic::{Content, Held, WidgetNode};

impl DocumentData {
    /// Whether the document holds a widget or a state machine of animations.
    pub(super) fn uses_screens(&self) -> bool {
        let mut contents = self.symbols.contents.iter();
        contents.any(|held| matches!(held.what, Held::Widget(_) | Held::Animation(_)))
    }

    /// Whether a widget says of a control what its first form could not.
    pub(super) fn dresses_widgets(&self) -> bool {
        self.any_control(WidgetNode::dressed)
    }

    /// Whether a widget has a control of a later class, or says what only those do.
    pub(super) fn uses_later_controls(&self) -> bool {
        self.any_control(WidgetNode::later)
    }

    /// Whether a control says where it draws its text.
    pub(super) fn aligns_text(&self) -> bool {
        self.any_control(|node| node.text_align.is_some() || node.text_valign.is_some())
    }

    /// Whether a widget follows an actor.
    pub(super) fn follows_actors(&self) -> bool {
        self.any_control(|node| node.follow.is_some())
    }

    fn any_control(&self, says: impl Fn(&WidgetNode) -> bool) -> bool {
        let mut held = self.symbols.contents.iter().filter_map(Content::widget);
        held.any(|held| held.nodes.iter().any(&says))
    }

    pub(super) fn uses_triggers(&self) -> bool {
        let mut contents = self.symbols.contents.iter();
        let states = contents.any(|held| match &held.what {
            Held::StateTree(tree) => tree.states.iter().any(|state| state.trigger.is_some()),
            _ => false,
        });
        states
            || self.graphs.iter().any(|graph| {
                let mut nodes = graph.data.nodes.iter();
                nodes.any(|node| node.properties.breakpoint && node.trigger.is_some())
            })
    }
}
