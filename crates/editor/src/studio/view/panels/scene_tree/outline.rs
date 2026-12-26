//! The hierarchy of the scene. The chosen node, or a right click on any, unfolds under its row
//! the tools that can be run on it.

use super::words::node_label;
use super::{INDENT, muted, say};
use crate::access::button;
use crate::studio::resource_tools::compose::{Msg, State};
use crate::studio::resource_tools::{Msg as Tools, tool_label};
use crate::studio::view::flat;
use crate::studio::{Message, Studio};
use crate::theme;
use iced::widget::{Column, column, container, mouse_area, row, space, text};
use iced::{Element, Fill, Padding};

impl Studio {
    pub(super) fn outline<'a>(&self, state: &State, chosen: usize) -> Element<'a, Message> {
        let mut list = column![].spacing(2).padding([4, 10]);
        for (at, depth) in state.tree.rows() {
            let Some(node) = state.tree.node(at) else {
                continue;
            };
            let style = if at == chosen {
                theme::selected
            } else {
                theme::flat
            };
            let path = state.tree.path(at);
            let entry = button(text(node_label(node)).size(12))
                .padding([4, 8])
                .width(Fill)
                .style(style)
                .on_press(say(Msg::Select(path.clone())));
            let unfolded = at == chosen && state.unfolded;
            let indent = u32::from(depth).saturating_mul(INDENT);
            let mut line = row![space::horizontal().width(indent), entry]
                .align_y(iced::alignment::Vertical::Center);
            if at == chosen {
                let toggle =
                    flat("⋯", Some(say(Msg::Unfold(path.clone()))), unfolded).name("Node actions");
                line = line.push(toggle);
            }
            let area = mouse_area(line).on_right_press(say(Msg::Unfold(path.clone())));
            list = list.push(area);
            if unfolded {
                let actions = container(self.node_actions(state, path)).padding(Padding {
                    left: f32::from(depth.saturating_add(1)) * 16.0,
                    ..Padding::default()
                });
                list = list.push(actions);
            }
        }
        list.into()
    }

    /// Running each tool of the last build on the node at `path` of the scene.
    fn node_actions<'a>(&self, state: &State, path: String) -> Column<'a, Message> {
        let mut actions = column![].spacing(1);
        let tools = self.offered_tools();
        if tools.is_empty() {
            return actions.push(muted(self.no_tools()));
        }
        let on = match state.runnable(&path) {
            Ok(on) => on,
            Err(why) => return actions.push(muted(why)),
        };
        for tool in 0..tools.len() {
            let on = Some(on.clone());
            let run = Message::ResourceTools(Tools::Run { tool, on });
            let label = ["Run ", &tool_label(&tools, tool)].concat();
            actions = actions.push(flat(label, Some(run), false));
        }
        actions
    }
}
