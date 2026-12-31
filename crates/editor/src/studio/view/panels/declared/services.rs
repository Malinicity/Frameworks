//! The choice of an input action of the project for the constant that names one.

use super::{act, field};
use crate::dropdown::pick_list;
use crate::studio::declare::Act;
use crate::studio::{Message, Studio};
use iced::{Element, Fill};
use visual::graph::{Literal, Node, Parts};

impl Studio {
    /// The input actions of the project, for a constant that names one.
    pub(super) fn action_choice(&self, node: &Node) -> Option<Element<'_, Message>> {
        let held = self
            .reference
            .held()
            .filter(|held| !held.actions.is_empty())?;
        let graph = self.workspace.active.graph();
        let Literal::Builtin(_, Parts::Text(now)) = node.literal()? else {
            return None;
        };
        if !self.authoring()?.names_action(graph, node.id()) {
            return None;
        }
        let now = held.actions.iter().find(|name| ***name == **now).cloned();
        let choose = |name: String| act(Act::ChooseNodeValue(name));
        let list = pick_list(held.actions.as_slice(), now.clone(), choose);
        let list = list.text_size(12).width(Fill);
        let known = crate::access::choice("Action", held.actions.clone(), now, choose, list);
        Some(field("Action of the project", known))
    }
}
