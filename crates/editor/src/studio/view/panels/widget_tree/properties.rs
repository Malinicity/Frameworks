//! The properties of the chosen control.

use super::super::choices::{Offer, choice, input, muted, toggle};
use super::say;
use crate::access::button;
use crate::studio::contents::{
    WidgetAxis, WidgetMsg, WidgetPick, WidgetTyped, widget_flags, widget_instance_of,
};
use crate::studio::{Message, Studio};
use crate::theme;
use crate::uniform::uniform;
use iced::Element;
use iced::widget::{column, container, row, text};
use visual::graph::SymbolId;
use visual::semantic::{
    Edges, FocusMode, MouseFilter, PartId, Sizing, Widget, WidgetClass, WidgetNode, WidgetSide,
    WidgetSignal,
};

const WIDE: u32 = 220;
/// Two of these and the space between them are as wide as one `WIDE`.
const NARROW: u32 = 106;

/// The anchor presets of Godot's `Control`, in its order: left, top, right and
/// bottom. A preset sets the anchors and leaves the offsets.
const PRESETS: [(&str, [f64; 4]); 16] = [
    ("Top left", [0.0, 0.0, 0.0, 0.0]),
    ("Top right", [1.0, 0.0, 1.0, 0.0]),
    ("Bottom left", [0.0, 1.0, 0.0, 1.0]),
    ("Bottom right", [1.0, 1.0, 1.0, 1.0]),
    ("Center left", [0.0, 0.5, 0.0, 0.5]),
    ("Center top", [0.5, 0.0, 0.5, 0.0]),
    ("Center right", [1.0, 0.5, 1.0, 0.5]),
    ("Center bottom", [0.5, 1.0, 0.5, 1.0]),
    ("Center", [0.5, 0.5, 0.5, 0.5]),
    ("Left wide", [0.0, 0.0, 0.0, 1.0]),
    ("Top wide", [0.0, 0.0, 1.0, 0.0]),
    ("Right wide", [1.0, 0.0, 1.0, 1.0]),
    ("Bottom wide", [0.0, 1.0, 1.0, 1.0]),
    ("Vertical center wide", [0.5, 0.0, 0.5, 1.0]),
    ("Horizontal center wide", [0.0, 0.5, 1.0, 0.5]),
    ("Full rect", [0.0, 0.0, 1.0, 1.0]),
];

/// The preset whose anchors `held` are, if any.
pub(super) fn preset_of(held: Edges) -> Option<&'static str> {
    let now = [held.left, held.top, held.right, held.bottom].map(|side| side.get());
    let found = PRESETS.iter().find(|(_, anchors)| *anchors == now);
    found.map(|(name, _)| *name)
}

const fn sizing_name(sizing: Sizing) -> &'static str {
    match sizing {
        Sizing::ShrinkBegin => "Shrink begin",
        Sizing::Fill => "Fill",
        Sizing::ShrinkCenter => "Shrink center",
        Sizing::ShrinkEnd => "Shrink end",
    }
}

/// The choice of one that does as its class does.
const OWN: &str = "Class default";

const fn mouse_name(filter: MouseFilter) -> &'static str {
    match filter {
        MouseFilter::Stop => "Stop",
        MouseFilter::Pass => "Pass",
        MouseFilter::Ignore => "Ignore",
    }
}

const fn focus_name(mode: FocusMode) -> &'static str {
    match mode {
        FocusMode::Never => "None",
        FocusMode::Click => "Click",
        FocusMode::All => "All",
    }
}

const fn side_name(side: WidgetSide) -> &'static str {
    match side {
        WidgetSide::Left => "Left",
        WidgetSide::Top => "Top",
        WidgetSide::Right => "Right",
        WidgetSide::Bottom => "Bottom",
    }
}

fn section<'a>(name: &'static str) -> Element<'a, Message> {
    crate::studio::view::frame::category(name)
}

impl Studio {
    /// A field of `node`.
    pub(super) fn control_input<'a>(
        &self,
        node: &WidgetNode,
        words: (&'static str, &'static str),
        part: WidgetTyped,
        width: u32,
    ) -> Element<'a, Message> {
        let shown = self.contents.widget.text(part, node);
        let typed = move |text| say(WidgetMsg::Type(part, text));
        input(words, &shown, width, typed, say(WidgetMsg::Commit(part)))
    }

    /// The list `list` of the chosen control.
    pub(super) fn control_choice<'a>(
        &self,
        list: WidgetPick,
        label: &str,
        now: &str,
        entries: impl FnOnce() -> Vec<Offer>,
    ) -> Element<'a, Message> {
        let open = self.contents.widget.picking == Some(list);
        choice(open, say(WidgetMsg::Pick(list)), (label, now), entries)
    }

    pub(super) fn control_fields<'a>(
        &'a self,
        widget: &'a Widget,
        node: &'a WidgetNode,
    ) -> Element<'a, Message> {
        let name = self.control_input(node, ("Name", "Control name"), WidgetTyped::Name, WIDE);
        let mut general = row![name].spacing(8);
        if node.class.holds_text() {
            let part = WidgetTyped::Text;
            general = general.push(self.control_input(node, ("Text", "Text"), part, WIDE));
        }
        let variation = ("Theme variation", "Theme type variation");
        general = general.push(self.control_input(node, variation, WidgetTyped::Variation, WIDE));
        let visible = toggle("Visible", node.visible, |visible| {
            say(WidgetMsg::Visible(visible))
        });
        let symbols = self.workspace.document();
        let symbols = symbols.map(|held| held.authoring().symbols());
        let instance = symbols.and_then(|symbols| widget_instance_of(symbols, node));
        let kind = match instance {
            Some(widget) => ["Instance of the widget ", &widget].concat(),
            None => node.class.engine_class().to_string(),
        };
        let mut fields = column![muted(kind), general.wrap(), visible]
            .spacing(8)
            .padding([4, 10]);
        fields = fields
            .push(self.control_theme(node))
            .push(self.control_behaviour(node));
        if node.class == WidgetClass::Button {
            fields = fields.push(toggle("Toggle mode", node.toggle, |toggle| {
                say(WidgetMsg::Toggle(toggle))
            }));
        }
        if node.class.shows_texture() {
            fields = fields.push(self.control_texture(node));
        }
        if node.class.is_range() {
            fields = fields.push(self.control_values(node));
        }
        fields = fields.push(self.control_class(widget, node));
        let above = node.parent.and_then(|parent| widget.node(parent));
        if above.is_some_and(|held| held.class == WidgetClass::Tab) {
            fields = fields.push(self.control_title(node));
        }
        if above.is_some_and(|held| held.class.is_container()) {
            fields = fields.push(muted(
                "Its parent is a container, which places it by its size flags.",
            ));
        }
        fields = fields
            .push(section("Layout"))
            .push(self.control_anchors(node))
            .push(self.control_sizes(node));
        fields = fields.push(section("Focus neighbors"));
        for side in WidgetSide::ALL {
            fields = fields.push(self.control_focus(widget, node, side));
        }
        fields
            .push(section("Signals"))
            .push(self.control_signals(node))
            .into()
    }

    /// What a control does with what it holds, the pointer and the focus.
    fn control_behaviour<'a>(&self, node: &WidgetNode) -> Element<'a, Message> {
        let words = ("Tooltip", "Empty for none");
        let tooltip = self.control_input(node, words, WidgetTyped::Tooltip, WIDE);
        let clip = toggle("Clip contents", node.clip, |clip| {
            say(WidgetMsg::Clip(clip))
        });
        let held = node.mouse;
        let now = held.map_or(OWN, mouse_name);
        let mouse = self.control_choice(WidgetPick::Mouse, "Mouse filter", now, || {
            let offered = std::iter::once(None).chain(MouseFilter::ALL.map(Some));
            let offered = offered.map(|mouse| Offer {
                name: mouse.map_or(OWN, mouse_name).to_string(),
                chosen: held == mouse,
                take: say(WidgetMsg::Mouse(mouse)),
            });
            offered.collect()
        });
        let held = node.focus_mode;
        let now = held.map_or(OWN, focus_name);
        let focus = self.control_choice(WidgetPick::FocusMode, "Focus mode", now, || {
            let offered = std::iter::once(None).chain(FocusMode::ALL.map(Some));
            let offered = offered.map(|mode| Offer {
                name: mode.map_or(OWN, focus_name).to_string(),
                chosen: held == mode,
                take: say(WidgetMsg::FocusMode(mode)),
            });
            offered.collect()
        });
        column![tooltip, clip, mouse, focus].spacing(8).into()
    }

    /// The file a `TextureRect` shows, and why it shows none when it is gone.
    fn control_texture<'a>(&self, node: &WidgetNode) -> Element<'a, Message> {
        let words = ("Texture", "res://…, or empty");
        let field = self.control_input(node, words, WidgetTyped::Texture, WIDE);
        let mut held = column![field].spacing(4);
        if let Some(why) = self.texture_trouble(node) {
            let why = text(why).size(11).color(theme::colors().red);
            held = held.push(crate::access::status(why));
        }
        held.into()
    }

    /// The theme of the control and of what it holds, and why it is not applied when its
    /// file is gone.
    fn control_theme<'a>(&self, node: &WidgetNode) -> Element<'a, Message> {
        let words = ("Theme", "res://…, or empty for the inherited one");
        let field = self.control_input(node, words, WidgetTyped::Theme, WIDE);
        let mut held = column![field].spacing(4);
        if let Some(why) = self.theme_trouble(node) {
            let why = text(why).size(11).color(theme::colors().red);
            held = held.push(crate::access::status(why));
        }
        held.into()
    }

    /// Where a slider or a bar starts and ends, where it is and how far it steps.
    fn control_values<'a>(&self, node: &WidgetNode) -> Element<'a, Message> {
        let parts = [
            (("Minimum", "Minimum"), WidgetTyped::Minimum),
            (("Maximum", "Maximum"), WidgetTyped::Maximum),
            (("Value", "Value"), WidgetTyped::Value),
            (("Step, or empty", "Step"), WidgetTyped::Step),
        ];
        let mut held = row![].spacing(8);
        for (words, part) in parts {
            held = held.push(self.control_input(node, words, part, NARROW));
        }
        held.wrap().into()
    }

    fn control_anchors<'a>(&self, node: &WidgetNode) -> Element<'a, Message> {
        let now = preset_of(node.anchors);
        let preset = self.control_choice(
            WidgetPick::Preset,
            "Anchor preset",
            now.map_or("Custom", |name| name),
            || {
                let offered = PRESETS.iter().map(|(name, anchors)| Offer {
                    name: (*name).to_string(),
                    chosen: now == Some(*name),
                    take: say(WidgetMsg::Preset(*anchors)),
                });
                offered.collect()
            },
        );
        let mut anchors = row![].spacing(8);
        let mut offsets = row![].spacing(8);
        for side in WidgetSide::ALL {
            let (anchor, offset) = match side {
                WidgetSide::Left => (("Anchor left", "Anchor left"), "Offset left"),
                WidgetSide::Top => (("Anchor top", "Anchor top"), "Offset top"),
                WidgetSide::Right => (("Anchor right", "Anchor right"), "Offset right"),
                WidgetSide::Bottom => (("Anchor bottom", "Anchor bottom"), "Offset bottom"),
            };
            let part = WidgetTyped::Anchor(side);
            anchors = anchors.push(self.control_input(node, anchor, part, NARROW));
            let part = WidgetTyped::Offset(side);
            offsets = offsets.push(self.control_input(node, (offset, offset), part, NARROW));
        }
        column![preset, anchors.wrap(), offsets.wrap()]
            .spacing(8)
            .into()
    }

    /// The minimum size and the size flags of both axes.
    fn control_sizes<'a>(&self, node: &WidgetNode) -> Element<'a, Message> {
        let width = ("Minimum width", "Minimum width");
        let height = ("Minimum height", "Minimum height");
        let minimum = row![
            self.control_input(node, width, WidgetTyped::Width, NARROW),
            self.control_input(node, height, WidgetTyped::Height, NARROW),
        ]
        .spacing(8)
        .wrap();
        let mut sizes = column![minimum].spacing(8);
        let axes = [
            (WidgetAxis::Horizontal, "Horizontal", "Expand horizontally"),
            (WidgetAxis::Vertical, "Vertical", "Expand vertically"),
        ];
        for (axis, label, expand) in axes {
            let held = widget_flags(node, axis);
            let flags = Sizing::ALL.into_iter().map(|sizing| {
                let style = if held.sizing == sizing {
                    theme::selected
                } else {
                    theme::control
                };
                let name = sizing_name(sizing);
                button(text(name).size(11).center())
                    .padding([3, 7])
                    .style(style)
                    .on_press(say(WidgetMsg::Sizing(axis, sizing)))
            });
            // Axis names of one width, so the flags of both start at one place.
            let line = row![
                container(muted(label)).width(NARROW),
                uniform(flags).spacing(4.0),
                toggle(expand, held.expand, move |expand| {
                    say(WidgetMsg::Expand(axis, expand))
                }),
            ]
            .spacing(4)
            .align_y(iced::alignment::Vertical::Center);
            sizes = sizes.push(line.wrap());
        }
        sizes.into()
    }

    fn control_focus<'a>(
        &self,
        widget: &Widget,
        node: &WidgetNode,
        side: WidgetSide,
    ) -> Element<'a, Message> {
        let held = node.focus.get(side);
        let now = match held.map(|to| widget.node(to)) {
            None => "none",
            Some(None) => "removed control",
            Some(Some(to)) => &to.name,
        };
        let list = WidgetPick::Focus(side);
        self.control_choice(list, side_name(side), now, || {
            let none = (None, String::from("none"));
            let others = widget.nodes.iter();
            let others = others.map(|to| (Some(to.id), to.name.to_string()));
            let offered = std::iter::once(none).chain(others);
            let offered = offered.map(|(to, name): (Option<PartId>, String)| Offer {
                name,
                chosen: held == to,
                take: say(WidgetMsg::Focus(side, to)),
            });
            offered.collect()
        })
    }

    /// The function each signal of the class calls.
    fn control_signals<'a>(&self, node: &WidgetNode) -> Element<'a, Message> {
        let authoring = self.workspace.document().map(|held| held.authoring());
        let declared = authoring.into_iter().flat_map(|authoring| {
            let functions = authoring.symbols().functions.iter();
            functions.filter_map(move |held| Some((held.id, authoring.name(held.graph)?)))
        });
        let functions: Vec<(SymbolId, &str)> = declared.collect();
        if functions.is_empty() && node.handlers.is_empty() {
            return muted("The document declares no function to connect.");
        }
        let mut signals = column![].spacing(6);
        let emitted = WidgetSignal::ALL.into_iter();
        for signal in emitted.filter(|signal| node.class.emits(*signal)) {
            let held = node.handlers.get(&signal).copied();
            let now = held.map_or("none", |held| {
                let found = functions.iter().find(|(id, _)| *id == held);
                found.map_or("removed function", |(_, name)| *name)
            });
            let list = WidgetPick::Handler(signal);
            let choice = self.control_choice(list, signal.word(), now, || {
                let none = (None, String::from("none"));
                let known = functions.iter();
                let known = known.map(|(id, name)| (Some(*id), (*name).to_string()));
                let offered = std::iter::once(none).chain(known);
                let offered = offered.map(|(function, name)| Offer {
                    name,
                    chosen: held == function,
                    take: say(WidgetMsg::Handler(signal, function)),
                });
                offered.collect()
            });
            signals = signals.push(choice);
        }
        signals.into()
    }
}
