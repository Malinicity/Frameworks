//! The tree a state without states of its own runs, and which of that tree's
//! variables are ours.

use super::variables::{offered, variable_picker};
use super::{Named, say};
use crate::dropdown::pick_list;
use crate::studio::contents::TreeMsg;
use crate::studio::{Message, Studio};
use iced::Element;
use iced::widget::row;
use visual::graph::SymbolId;
use visual::semantic::{StateTree, TreeState};

/// The entry that runs no tree.
const NONE: u16 = u16::MAX;
const OWN: &str = "its own";

impl Studio {
    pub(super) fn state_runs<'a>(
        &'a self,
        tree: &StateTree,
        at: usize,
        state: &TreeState,
    ) -> Element<'a, Message> {
        let under = |held: &TreeState| held.parent.map(usize::from) == Some(at);
        let current = self.content().map(|held| held.id);
        let mut others =
            self.runnable(|held| held.state_tree().is_some() && Some(held.id) != current);
        if tree.states.iter().any(under) || others.is_empty() && state.runs.is_none() {
            return row![].into();
        }
        others.insert(
            0,
            Named {
                at: NONE,
                id: SymbolId::new(0),
                name: "none".into(),
            },
        );
        let runs = state.runs.as_ref().map(|link| link.tree);
        let now = others
            .iter()
            .find(|held| match runs {
                Some(runs) => held.id == runs && held.at != NONE,
                None => held.at == NONE,
            })
            .cloned();
        let go = |held: Named| say(TreeMsg::PickRuns((held.at != NONE).then_some(held.id)));
        let picker = pick_list(others.clone(), now.clone(), go)
            .placeholder("That tree is gone")
            .text_size(11)
            .width(super::NARROW);
        let control = crate::access::choice("Runs tree", others, now, go, picker);
        let mut line = row![super::labelled("Runs tree", control)]
            .spacing(8)
            .align_y(iced::alignment::Vertical::Bottom);
        let document = self.workspace.document();
        let symbols = document.map(|held| held.authoring().symbols());
        let contents = symbols.into_iter().flat_map(|held| held.contents.iter());
        let mut found = contents.filter(|held| Some(held.id) == runs);
        let linked = found.next().and_then(|held| held.state_tree());
        let Some((link, linked)) = state.runs.as_ref().zip(linked) else {
            return line.wrap().into();
        };
        for variable in &linked.variables {
            let kind = variable.start.word();
            let mut ours = offered(tree, true, |value| value.word() == kind);
            if let Some(first) = ours.first_mut() {
                first.name = OWN.into();
            }
            let name: &'a str = &variable.name;
            let pick = move |of| say(TreeMsg::PickUse(name.into(), of));
            line = line.push(variable_picker(name, ours, link.of(name), pick));
        }
        line.wrap().into()
    }
}
