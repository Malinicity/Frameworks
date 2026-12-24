//! A control that is an instance of another widget of the project: what it names, and what
//! keeps that from going round.

use super::{Widget, WidgetFault, WidgetNode};
use crate::graph::SymbolId;
use crate::semantic::Symbols;
use crate::semantic::content::{Content, PartId};
use std::collections::BTreeSet;

impl WidgetNode {
    /// Whether a control dropped on it goes under it: an instance holds none.
    pub fn takes_drops(&self) -> bool {
        self.widget.is_none() && self.class.takes_drops()
    }
}

impl Widget {
    /// Each control that is an instance, with the widget it names.
    pub fn instances(&self) -> impl Iterator<Item = (PartId, SymbolId)> + '_ {
        let nodes = self.nodes.iter();
        nodes.filter_map(|node| Some((node.id, node.widget?)))
    }
}

impl Symbols {
    /// Whether the widget `child` is `holder`, or holds it: an instance of it in `holder`
    /// would go round. Only widgets of this document are followed; the compiler follows all.
    pub fn holds_widget(&self, child: SymbolId, holder: SymbolId) -> bool {
        let mut seen = BTreeSet::new();
        let mut pending = Vec::from([child]);
        while let Some(id) = pending.pop() {
            if id == holder {
                return true;
            }
            let widget = self.content(id).and_then(Content::widget);
            if let Some(widget) = widget.filter(|_| seen.insert(id)) {
                pending.extend(widget.instances().map(|(_, held)| held));
            }
        }
        false
    }

    /// Whether an instance can name `id`: a widget of this document, or what is taken from
    /// another, which only the other document can tell apart from a class.
    pub fn names_widget(&self, id: SymbolId) -> bool {
        self.content(id).and_then(Content::widget).is_some()
            || self.import(id).is_some_and(|held| held.symbol.is_some())
    }

    /// What the instances of the widget `holder` name and do not have, or name to go round.
    pub fn instance_faults(&self, holder: SymbolId, widget: &Widget) -> Vec<WidgetFault> {
        let faults = widget.instances().filter_map(|(node, child)| {
            if !self.names_widget(child) {
                Some(WidgetFault::Instance { node })
            } else if self.holds_widget(child, holder) {
                Some(WidgetFault::Round { node })
            } else {
                None
            }
        });
        faults.collect()
    }
}
