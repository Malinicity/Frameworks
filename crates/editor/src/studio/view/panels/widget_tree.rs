//! The panel of a widget: its controls as an outline, the picture Godot made of
//! them, and the properties of the chosen one.

use super::choices::{Offer, offers};
use crate::access::button;
use crate::studio::contents::{Msg, WidgetMsg, WidgetPick, widget_instance_of};
use crate::studio::view::action;
use crate::studio::{Message, Studio};
use crate::theme;
use crate::uniform::uniform;
use iced::widget::{column, container, mouse_area, row, scrollable, text};
use iced::{Element, Fill, FillPortion, Padding};
use std::collections::BTreeSet;
use visual::semantic::{PartId, Widget, WidgetClass, WidgetFault, WidgetNode};

mod draw;
mod gesture;
mod ghost;
mod mapping;
mod picture;
mod pixels;
mod preview;
mod properties;
mod settings;

const INDENT: f32 = 16.0;

const fn say(message: WidgetMsg) -> Message {
    Message::Content(Msg::Widget(message))
}

/// The classes a new child can be of.
fn classes() -> Vec<Offer> {
    let offered = WidgetClass::ALL.into_iter();
    let offered = offered.map(|class| Offer {
        name: class.engine_class().to_string(),
        chosen: false,
        take: say(WidgetMsg::Add(class)),
    });
    offered.collect()
}

/// The same classes as handles to drag onto the picture.
fn carried<'a>() -> Element<'a, Message> {
    let handles = WidgetClass::ALL.into_iter().map(|class| {
        let name = container(text(class.engine_class()).size(11).center())
            .padding([2, 6])
            .style(container::bordered_box);
        let take = Message::Designer(crate::studio::designer::Msg::Carry(class));
        mouse_area(name)
            .interaction(iced::mouse::Interaction::Grab)
            .on_press(take)
            // Let go where it was taken: nothing is carried on.
            .on_release(Message::Designer(crate::studio::designer::Msg::Uncarry))
    });
    let label = text("Drag onto the picture:").size(11);
    row![label, uniform(handles).spacing(4.0)]
        .spacing(4)
        .align_y(iced::alignment::Vertical::Center)
        .into()
}

/// Whether another control can go under `node`: an instance of a widget takes
/// none, and a full container no more.
fn has_room(widget: &Widget, node: &WidgetNode) -> bool {
    node.widget.is_none() && !widget.is_full(node, None)
}

/// The controls `node` can be moved under: all but itself, what it holds, an
/// instance of a widget, and the one it is under already.
fn parents<'a>(widget: &'a Widget, node: &WidgetNode) -> Vec<&'a WidgetNode> {
    if node.parent.is_none() {
        return Vec::new();
    }
    let mut held = BTreeSet::from([node.id]);
    for other in &widget.nodes {
        if other.parent.is_some_and(|parent| held.contains(&parent)) {
            held.insert(other.id);
        }
    }
    let others = widget.nodes.iter();
    let others = others.filter(|other| !held.contains(&other.id));
    others
        .filter(|other| other.widget.is_none() && Some(other.id) != node.parent)
        .filter(|other| has_room(widget, other))
        .collect()
}

/// The name of a control in the outline, marked when it names what is gone.
fn outline_name(node: &WidgetNode, broken: bool) -> String {
    let mark = if broken { "! " } else { "" };
    [mark, &node.name, "  · ", node.class.engine_class()].concat()
}

impl Studio {
    /// The name of a control in the outline, with the widget an instance is of.
    fn entry_name(&self, node: &WidgetNode, broken: bool) -> String {
        let symbols = self.workspace.document();
        let symbols = symbols.map(|held| held.authoring().symbols());
        match symbols.and_then(|symbols| widget_instance_of(symbols, node)) {
            Some(widget) => {
                let mark = if broken { "! " } else { "" };
                [mark, &node.name, "  · widget ", &widget].concat()
            }
            None => outline_name(node, broken),
        }
    }

    /// The widgets of the project a new child can be an instance of.
    fn project_widgets<'a>(&self) -> Option<Element<'a, Message>> {
        let found = self.nestable().into_iter();
        let found: Vec<Offer> = found
            .map(|held| Offer {
                name: held.label,
                chosen: false,
                take: say(WidgetMsg::Nest(held.of)),
            })
            .collect();
        if found.is_empty() {
            return None;
        }
        let words = text("Widgets of the project:").size(11);
        Some(column![words, offers(found)].spacing(4).into())
    }

    pub(in crate::studio) fn widget_view(&self) -> Element<'_, Message> {
        let held = self.content().and_then(|held| held.widget());
        let chosen = held.and_then(|widget| {
            let node = self.contents.widget.chosen(widget)?;
            Some((widget, node))
        });
        let Some((widget, node)) = chosen else {
            let hint = text("Choose a widget to see its controls.").size(12);
            return container(hint).padding(14).into();
        };
        crate::access::reachable(|| self.widget_panel(widget, node))
    }

    fn widget_panel<'a>(
        &'a self,
        widget: &'a Widget,
        node: &'a WidgetNode,
    ) -> Element<'a, Message> {
        let picking = self.contents.widget.picking;
        let list: Option<Element<'_, Message>> = match picking {
            Some(WidgetPick::Class) => {
                let pictured = self
                    .designer
                    .picture()
                    .is_some_and(|held| self.widget_shown() == Some(held.of) && held.laid.is_ok());
                let handles = pictured.then(carried);
                let held = column![].push(handles).push(offers(classes()));
                Some(held.push(self.project_widgets()).spacing(4).into())
            }
            Some(WidgetPick::Parent) => {
                let entries = parents(widget, node).into_iter();
                let entries = entries.map(|parent| Offer {
                    name: self.entry_name(parent, false),
                    chosen: false,
                    take: say(WidgetMsg::Reparent(parent.id)),
                });
                Some(offers(entries.collect()))
            }
            _ => None,
        };
        let body = row![
            scrollable(self.widget_outline(widget, node.id))
                .height(Fill)
                .width(FillPortion(1)),
            container(self.widget_preview(widget, node.id))
                .height(Fill)
                .width(FillPortion(2)),
            scrollable(self.control_fields(widget, node))
                .height(Fill)
                .width(FillPortion(1)),
        ];
        column![
            self.widget_tools(widget, node),
            container(column(list)).padding([0, 10]),
            self.refusal_line(),
            body
        ]
        .into()
    }

    fn widget_tools<'a>(&self, widget: &Widget, node: &WidgetNode) -> Element<'a, Message> {
        let below = node.parent;
        let siblings = below.map(|parent| {
            let held = widget.children(parent);
            held.map(|held| held.id).collect::<Vec<PartId>>()
        });
        let first = siblings.as_ref().and_then(|held| held.first());
        let last = siblings.as_ref().and_then(|held| held.last());
        let when = |is: bool, message: WidgetMsg| is.then(|| say(message));
        let up = when(
            below.is_some() && first != Some(&node.id),
            WidgetMsg::Shift(true),
        );
        let down = when(
            below.is_some() && last != Some(&node.id),
            WidgetMsg::Shift(false),
        );
        let movable = !parents(widget, node).is_empty();
        let tools = uniform([
            action(
                "+  Child control…",
                when(has_room(widget, node), WidgetMsg::Pick(WidgetPick::Class)),
            ),
            action("Duplicate", when(below.is_some(), WidgetMsg::Duplicate)),
            action("Delete control", when(below.is_some(), WidgetMsg::Remove)),
            action("Move up", up),
            action("Move down", down),
            action(
                "Move under…",
                when(movable, WidgetMsg::Pick(WidgetPick::Parent)),
            ),
        ]);
        container(tools).padding([4, 10]).into()
    }

    fn widget_outline<'a>(&self, widget: &Widget, chosen: PartId) -> Element<'a, Message> {
        let symbols = self.workspace.document();
        let symbols = symbols.map(|held| held.authoring().symbols());
        let mut faults =
            widget.faults(|id| symbols.is_some_and(|held| held.function(id).is_some()));
        if let Some((symbols, content)) = symbols.zip(self.content()) {
            faults.extend(symbols.instance_faults(content.id, widget));
        }
        let broken: BTreeSet<PartId> = faults
            .into_iter()
            .map(|fault| match fault {
                WidgetFault::Focus { node, .. }
                | WidgetFault::Handler { node, .. }
                | WidgetFault::Instance { node }
                | WidgetFault::Round { node } => node,
            })
            .collect();
        let mut outline = column![].spacing(2).padding([4, 10]);
        for node in &widget.nodes {
            let levels = u16::try_from(widget.depth(node.id).saturating_sub(1));
            let indent = levels.map_or(0.0, f32::from) * INDENT;
            let style = if node.id == chosen {
                theme::selected
            } else {
                theme::raised
            };
            let name = self.entry_name(node, broken.contains(&node.id));
            let entry = button(text(name).size(12))
                .padding(Padding {
                    top: 4.0,
                    right: 8.0,
                    bottom: 4.0,
                    left: 8.0 + indent,
                })
                .width(Fill)
                .style(style)
                .on_press(say(WidgetMsg::Open(node.id)));
            outline = outline.push(entry);
        }
        outline.into()
    }
}

#[cfg(test)]
mod tests;
