//! The properties only some classes of control have.

use super::super::choices::{Offer, input, muted, toggle};
use super::say;
use crate::studio::contents::{WidgetAxis, WidgetMsg, WidgetPick, WidgetTyped};
use crate::studio::view::action;
use crate::studio::{Message, Studio};
use iced::Element;
use iced::widget::{column, row};
use visual::semantic::{
    ITEM_CELL_HINT, ScrollBar, Widget, WidgetClass, WidgetNode, WidgetProperty, WidgetSide,
};

const WIDE: u32 = 220;
const NARROW: u32 = 106;

const fn bar_name(bar: ScrollBar) -> &'static str {
    match bar {
        ScrollBar::Disabled => "Disabled",
        ScrollBar::Auto => "Auto",
        ScrollBar::Always => "Always shown",
        ScrollBar::Hidden => "Never shown",
    }
}

impl Studio {
    /// The fields of the class of `node` that no other class shares.
    pub(super) fn control_class<'a>(
        &self,
        widget: &Widget,
        node: &WidgetNode,
    ) -> Element<'a, Message> {
        match node.class {
            WidgetClass::Button | WidgetClass::CheckBox | WidgetClass::CheckButton
                if node.stays_down() =>
            {
                toggle("Starts pressed", node.settings.pressed, |pressed| {
                    say(WidgetMsg::Starts(WidgetProperty::Pressed(pressed)))
                })
            }
            WidgetClass::Tab => self.control_pages(widget, node),
            WidgetClass::Grid => {
                let words = ("Columns", "Columns");
                self.control_input(node, words, WidgetTyped::Columns, NARROW)
            }
            WidgetClass::Scroll => self.control_scroll(node),
            WidgetClass::NinePatch => self.control_margins(node),
            WidgetClass::Option => self.control_items(node),
            WidgetClass::LineEdit => {
                let words = ("Placeholder", "Shown while it is empty");
                self.control_input(node, words, WidgetTyped::Placeholder, WIDE)
            }
            WidgetClass::ItemGrid => {
                let words = ("Cell size", ITEM_CELL_HINT);
                self.control_input(node, words, WidgetTyped::CellSize, NARROW)
            }
            _ => column![].into(),
        }
    }

    /// The title of a page of tabs.
    pub(super) fn control_title<'a>(&self, node: &WidgetNode) -> Element<'a, Message> {
        let words = ("Tab title", "Empty for the name");
        self.control_input(node, words, WidgetTyped::Title, WIDE)
    }

    fn control_scroll<'a>(&self, node: &WidgetNode) -> Element<'a, Message> {
        let (across, down) = node.settings.bars;
        let axes = [
            (WidgetAxis::Horizontal, "Horizontal bar", across),
            (WidgetAxis::Vertical, "Vertical bar", down),
        ];
        let mut held = column![].spacing(8);
        for (axis, label, now) in axes {
            let list = WidgetPick::Bar(axis);
            held = held.push(self.control_choice(list, label, bar_name(now), || {
                let offered = ScrollBar::ALL.into_iter().map(|bar| Offer {
                    name: bar_name(bar).to_string(),
                    chosen: bar == now,
                    take: say(WidgetMsg::Bar(axis, bar)),
                });
                offered.collect()
            }));
        }
        let follow = toggle("Follow focus", node.settings.follow_focus, |follow| {
            say(WidgetMsg::FollowFocus(follow))
        });
        held.push(follow).into()
    }

    /// The parts of the texture a patch does not stretch.
    fn control_margins<'a>(&self, node: &WidgetNode) -> Element<'a, Message> {
        let mut held = row![].spacing(8);
        for side in WidgetSide::ALL {
            let words = match side {
                WidgetSide::Left => ("Margin left", "Patch margin left"),
                WidgetSide::Top => ("Margin top", "Patch margin top"),
                WidgetSide::Right => ("Margin right", "Patch margin right"),
                WidgetSide::Bottom => ("Margin bottom", "Patch margin bottom"),
            };
            held = held.push(self.control_input(node, words, WidgetTyped::Margin(side), NARROW));
        }
        held.wrap().into()
    }

    fn control_items<'a>(&self, node: &WidgetNode) -> Element<'a, Message> {
        let mut held = column![muted("Options")].spacing(4);
        // Far fewer than a `u16` counts are admitted.
        for (at, _) in (0u16..).zip(&node.settings.items) {
            let part = WidgetTyped::Item(at);
            let shown = self.contents.widget.text(part, node);
            let typed = move |text| say(WidgetMsg::Type(part, text));
            let field = input(
                ("Option", "Option text"),
                &shown,
                WIDE,
                typed,
                say(WidgetMsg::Commit(part)),
            );
            let remove = action("Remove", Some(say(WidgetMsg::RemoveItem(at))));
            held = held.push(row![field, remove].spacing(4));
        }
        held = held.push(action("+  Option", Some(say(WidgetMsg::AddItem))));
        let options = (0u32..).zip(&node.settings.items);
        let chosen = node.settings.selected;
        if let Some((_, now)) = options.clone().find(|(at, _)| *at == chosen) {
            held = held.push(
                self.control_choice(WidgetPick::Selected, "Selected", now, || {
                    let offered = options.map(|(at, item)| Offer {
                        name: item.to_string(),
                        chosen: at == chosen,
                        take: say(WidgetMsg::Starts(WidgetProperty::Selected(at))),
                    });
                    offered.collect()
                }),
            );
        }
        held.into()
    }

    /// The page the tabs start on: the first until one is chosen.
    fn control_pages<'a>(&self, widget: &Widget, node: &WidgetNode) -> Element<'a, Message> {
        let title = |page: &WidgetNode| match page.settings.title.is_empty() {
            true => page.name.to_string(),
            false => page.settings.title.to_string(),
        };
        let first = widget.children(node.id).next().map(|page| page.id);
        let shown = node.settings.tab.or(first);
        let Some(now) = shown.and_then(|page| widget.node(page)).map(title) else {
            return column![].into();
        };
        self.control_choice(WidgetPick::CurrentTab, "Current tab", &now, || {
            let offered = widget.children(node.id).map(|page| Offer {
                name: title(page),
                chosen: shown == Some(page.id),
                take: say(WidgetMsg::Starts(WidgetProperty::CurrentTab(Some(page.id)))),
            });
            offered.collect()
        })
    }
}
