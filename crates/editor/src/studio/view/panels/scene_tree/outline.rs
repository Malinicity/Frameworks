//! The hierarchy of the scene. The chosen node, or a right click on any, unfolds under its row
//! the tools that can be run on it.

use super::words::node_label;
use super::{INDENT, heading, muted, say};
use crate::access::button;
use crate::studio::resource_tools::compose::{Msg, Origin, State};
use crate::studio::resource_tools::{Msg as Tools, tool_label};
use crate::studio::view::chip;
use crate::studio::{Message, Studio};
use crate::{icons::Icon, theme};
use iced::widget::button::{Status, Style};
use iced::widget::{Column, column, container, mouse_area, row, space, text};
use iced::{Element, Fill, Padding, Theme};

/// The width kept at the end of every row for the chosen one's actions, so all
/// rows end at the same place.
const TOGGLE: f32 = 32.0;
const GAP: f32 = 3.0;

impl Studio {
    pub(super) fn outline<'a>(&self, state: &State, chosen: usize) -> Element<'a, Message> {
        let colors = theme::colors();
        let mut list = column![].spacing(3).padding(4);
        for (at, depth) in state.tree.rows() {
            let Some(node) = state.tree.node(at) else {
                continue;
            };
            let (style, tint): (fn(&Theme, Status) -> Style, _) = if at == chosen {
                (theme::selected, colors.accent)
            } else {
                (theme::raised, colors.muted)
            };
            let icon = if node.origin == Origin::Here {
                Icon::Cube
            } else {
                Icon::Layers
            };
            let path = state.tree.path(at);
            let named = row![icon.view(tint), text(node_label(node)).size(12)]
                .spacing(7)
                .align_y(iced::alignment::Vertical::Center);
            let indented = Padding {
                top: 4.0,
                right: 8.0,
                bottom: 4.0,
                left: 8.0 + f32::from(depth) * INDENT,
            };
            let entry = button(named)
                .padding(indented)
                .width(Fill)
                .style(style)
                .on_press(say(Msg::Select(path.clone())));
            let unfolded = at == chosen && state.unfolded;
            let mut line = row![entry]
                .spacing(GAP)
                .align_y(iced::alignment::Vertical::Center);
            line = if at == chosen {
                let toggle = chip("⋯", Some(say(Msg::Unfold(path.clone()))), unfolded)
                    .padding([2, 8])
                    .name("Node actions")
                    .width(TOGGLE);
                line.push(toggle)
            } else {
                line.push(space::horizontal().width(TOGGLE))
            };
            let area = mouse_area(line).on_right_press(say(Msg::Unfold(path.clone())));
            list = list.push(area);
            if unfolded {
                let actions = container(self.node_actions(state, path)).padding(Padding {
                    left: f32::from(depth.saturating_add(1)) * INDENT,
                    right: TOGGLE + GAP,
                    ..Padding::default()
                });
                list = list.push(actions);
            }
        }
        let held = container(list).width(Fill).style(theme::well);
        column![heading("Nodes"), held]
            .spacing(4)
            .padding([4, 10])
            .into()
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
            actions = actions.push(chip(label, Some(run), false).width(Fill));
        }
        actions
    }
}
