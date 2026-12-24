//! The controls of a widget. Each change is one edit of the widget, so each is
//! one step of history. Godot lays the controls out; nothing here does.

use super::number;
use crate::studio::Studio;
use crate::studio::build::project::Folder;
use std::sync::atomic::AtomicBool;
use visual::authoring::{Outcome, Refactor};
use visual::graph::{Float, SymbolId};
use visual::semantic::{
    Edges, PartId, SizeFlags, Sizing, TextureFile, ThemeFile, ValueRange, Widget, WidgetClass,
    WidgetEdit, WidgetGesture, WidgetNode, WidgetProperty, WidgetSide, WidgetSignal,
};

mod gesture;

/// A field of the chosen control that is typed in.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Typed {
    Name,
    Text,
    Variation,
    Anchor(WidgetSide),
    Offset(WidgetSide),
    Width,
    Height,
    /// The `res://` path of the texture, empty for none.
    Texture,
    /// The `res://` path of the theme of the control, empty for none of its own.
    Theme,
    Minimum,
    Maximum,
    Value,
}

/// A list of choices that opens under its button.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Pick {
    /// The class of a new child.
    Class,
    /// The control to move under.
    Parent,
    Preset,
    Focus(WidgetSide),
    Handler(WidgetSignal),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Axis {
    Horizontal,
    Vertical,
}

#[derive(Clone, Debug)]
pub enum Msg {
    /// Choose the control the fields are about.
    Open(PartId),
    /// Open a list of choices, or close it.
    Pick(Pick),
    Add(WidgetClass),
    Remove,
    Duplicate,
    /// Change places with the sibling before or after.
    Shift(bool),
    Reparent(PartId),
    /// The anchors of a preset of Godot: left, top, right and bottom.
    Preset([f64; 4]),
    Sizing(Axis, Sizing),
    Expand(Axis, bool),
    Visible(bool),
    Toggle(bool),
    Focus(WidgetSide, Option<PartId>),
    Handler(WidgetSignal, Option<SymbolId>),
    Type(Typed, String),
    Commit(Typed),
    /// What was done on the picture.
    Arrange(WidgetGesture),
}

const fn side(edges: Edges, side: WidgetSide) -> Float {
    match side {
        WidgetSide::Left => edges.left,
        WidgetSide::Top => edges.top,
        WidgetSide::Right => edges.right,
        WidgetSide::Bottom => edges.bottom,
    }
}

const fn with_side(mut edges: Edges, side: WidgetSide, value: Float) -> Edges {
    match side {
        WidgetSide::Left => edges.left = value,
        WidgetSide::Top => edges.top = value,
        WidgetSide::Right => edges.right = value,
        WidgetSide::Bottom => edges.bottom = value,
    }
    edges
}

pub const fn flags(node: &WidgetNode, axis: Axis) -> SizeFlags {
    match axis {
        Axis::Horizontal => node.horizontal,
        Axis::Vertical => node.vertical,
    }
}

const fn sized(axis: Axis, flags: SizeFlags) -> WidgetProperty {
    match axis {
        Axis::Horizontal => WidgetProperty::Horizontal(flags),
        Axis::Vertical => WidgetProperty::Vertical(flags),
    }
}

#[derive(Default)]
pub struct State {
    /// The chosen control; the root when there is none or it is gone.
    open: Option<PartId>,
    pub picking: Option<Pick>,
    pub typed: Option<(Typed, String)>,
}

impl State {
    /// The control the fields are about.
    pub fn chosen<'a>(&self, widget: &'a Widget) -> Option<&'a WidgetNode> {
        let held = self.open.and_then(|id| widget.node(id));
        held.or_else(|| widget.nodes.first())
    }

    fn open(&mut self, node: PartId) {
        self.open = Some(node);
        self.picking = None;
        self.typed = None;
    }

    /// What the field shows: what is typed in it, or else what `held` says.
    pub fn text(&self, part: Typed, held: &WidgetNode) -> String {
        if let Some((typed, text)) = &self.typed
            && *typed == part
        {
            return text.clone();
        }
        match part {
            Typed::Name => held.name.to_string(),
            Typed::Text => held.text.to_string(),
            Typed::Variation => held.variation.to_string(),
            Typed::Anchor(at) => side(held.anchors, at).get().to_string(),
            Typed::Offset(at) => side(held.offsets, at).get().to_string(),
            Typed::Width => held.minimum.width.get().to_string(),
            Typed::Height => held.minimum.height.get().to_string(),
            Typed::Texture => {
                let shown = held.texture.as_ref();
                shown.map_or_else(String::new, |texture| texture.path.to_string())
            }
            Typed::Theme => {
                let given = held.theme.as_ref();
                given.map_or_else(String::new, |theme| theme.path.to_string())
            }
            Typed::Minimum => held.values.minimum.get().to_string(),
            Typed::Maximum => held.values.maximum.get().to_string(),
            Typed::Value => held.values.value.get().to_string(),
        }
    }
}

/// `values` with its value kept between the limits, as the engine keeps it.
fn limited(mut values: ValueRange) -> WidgetProperty {
    let (minimum, maximum) = (values.minimum.get(), values.maximum.get());
    let value = values.value.get().max(minimum).min(maximum);
    if let Some(value) = Float::new(value) {
        values.value = value;
    }
    WidgetProperty::Values(values)
}

/// The identity the engine gave the imported file at `path`, or nothing.
fn identity(folder: Option<&Folder>, path: &str) -> String {
    let imported = folder.map(|folder| builder::imported(folder.path(), &AtomicBool::new(false)));
    let mut imported = imported.into_iter().flatten().flatten();
    let found = imported.find(|asset| asset.path == path);
    found.map_or_else(String::new, |asset| asset.uid)
}

/// The edit that writes `text` in the field `part` of `node`.
fn written(
    part: Typed,
    text: &str,
    node: &WidgetNode,
    folder: Option<&Folder>,
) -> Result<WidgetEdit, &'static str> {
    let id = node.id;
    let values = node.values;
    let property = match part {
        Typed::Name => {
            let name = text.trim().into();
            return Ok(WidgetEdit::Rename { node: id, name });
        }
        Typed::Text => WidgetProperty::Text(text.into()),
        Typed::Variation => WidgetProperty::Variation(text.trim().into()),
        Typed::Anchor(at) => WidgetProperty::Anchors(with_side(node.anchors, at, number(text)?)),
        Typed::Offset(at) => WidgetProperty::Offsets(with_side(node.offsets, at, number(text)?)),
        Typed::Width => WidgetProperty::MinimumSize(number(text)?, node.minimum.height),
        Typed::Height => WidgetProperty::MinimumSize(node.minimum.width, number(text)?),
        Typed::Texture => {
            let path = text.trim();
            let held = (!path.is_empty()).then(|| TextureFile {
                uid: identity(folder, path).into(),
                path: path.into(),
            });
            WidgetProperty::Texture(held)
        }
        Typed::Theme => {
            let path = text.trim();
            let held = (!path.is_empty()).then(|| ThemeFile {
                uid: identity(folder, path).into(),
                path: path.into(),
            });
            WidgetProperty::Theme(held)
        }
        Typed::Minimum => limited(ValueRange {
            minimum: number(text)?,
            ..values
        }),
        Typed::Maximum => limited(ValueRange {
            maximum: number(text)?,
            ..values
        }),
        Typed::Value => WidgetProperty::Values(ValueRange {
            value: number(text)?,
            ..values
        }),
    };
    Ok(WidgetEdit::Set { node: id, property })
}

const NO_CONTROL: &str = "That control is gone";

impl Studio {
    /// Why the texture of `node` shows nothing: the project has no such file.
    /// Without a project there is nothing to say it against.
    pub(in crate::studio) fn texture_trouble(&self, node: &WidgetNode) -> Option<String> {
        self.missing_file(&node.texture.as_ref()?.path)
    }

    /// Why the theme of `node` is not applied: the project has no such file.
    pub(in crate::studio) fn theme_trouble(&self, node: &WidgetNode) -> Option<String> {
        self.missing_file(&node.theme.as_ref()?.path)
    }

    fn missing_file(&self, path: &str) -> Option<String> {
        let inside = path.strip_prefix("res://")?;
        let folder = self.project_folder()?;
        let there = folder.path().join(inside).is_file();
        (!there).then(|| ["The project has no ", path].concat())
    }

    fn widget_node(&self) -> Option<&WidgetNode> {
        let held = self.content()?.widget()?;
        self.contents.widget.chosen(held)
    }

    /// Carry `edit` out on the inspected widget as one step.
    fn edit_widget(&mut self, status: &'static str, edit: WidgetEdit) -> Option<Outcome> {
        let id = self.content()?.id;
        self.refactored(&Refactor::EditWidget { id, edit }, status)
    }

    /// Set a property of the chosen control.
    fn set_widget(&mut self, status: &'static str, property: WidgetProperty) {
        let Some(node) = self.widget_node().map(|node| node.id) else {
            self.refuse(NO_CONTROL);
            return;
        };
        self.edit_widget(status, WidgetEdit::Set { node, property });
    }

    /// Make a control with `edit` and choose it.
    fn make_control(&mut self, status: &'static str, edit: WidgetEdit) {
        let made = self.edit_widget(status, edit).and_then(|held| held.part);
        if let Some(made) = made {
            self.contents.widget.open(made);
        }
    }

    pub(super) fn widget_message(&mut self, message: Msg) {
        // Who works on its controls no longer means the widget itself by the
        // Delete key.
        self.declarations.explored = false;
        match message {
            Msg::Open(node) => self.contents.widget.open(node),
            Msg::Pick(list) => {
                let open = &mut self.contents.widget.picking;
                *open = (*open != Some(list)).then_some(list);
            }
            Msg::Type(part, text) => self.contents.widget.typed = Some((part, text)),
            Msg::Commit(part) => self.commit_control(part),
            Msg::Arrange(gesture) => self.arrange_control(gesture),
            message => {
                self.contents.widget.picking = None;
                self.change_control(message);
            }
        }
    }

    fn change_control(&mut self, message: Msg) {
        let Some(chosen) = self.widget_node() else {
            return;
        };
        let (node, parent) = (chosen.id, chosen.parent);
        let axes = [
            flags(chosen, Axis::Horizontal),
            flags(chosen, Axis::Vertical),
        ];
        let [horizontal, vertical] = axes;
        let held = |axis| match axis {
            Axis::Horizontal => horizontal,
            Axis::Vertical => vertical,
        };
        match message {
            Msg::Add(class) => {
                let edit = WidgetEdit::Add {
                    parent: node,
                    at: None,
                    class,
                };
                self.make_control("Control added", edit);
            }
            Msg::Duplicate => {
                self.make_control("Control duplicated", WidgetEdit::Duplicate { node });
            }
            Msg::Remove => {
                let status = "Control deleted · Ctrl+Z restores it";
                let removed = self.edit_widget(status, WidgetEdit::Remove { node });
                if let Some(parent) = parent.filter(|_| removed.is_some()) {
                    self.contents.widget.open(parent);
                }
            }
            Msg::Shift(up) => self.shift_control(up),
            Msg::Reparent(parent) => {
                let edit = WidgetEdit::Reparent {
                    node,
                    parent,
                    at: None,
                };
                self.edit_widget("Control moved", edit);
            }
            Msg::Preset(anchors) => {
                if let [Some(left), Some(top), Some(right), Some(bottom)] = anchors.map(Float::new)
                {
                    let edges = Edges {
                        left,
                        top,
                        right,
                        bottom,
                    };
                    self.set_widget("Anchors changed", WidgetProperty::Anchors(edges));
                }
            }
            Msg::Sizing(axis, sizing) => {
                let flags = SizeFlags {
                    sizing,
                    ..held(axis)
                };
                self.set_widget("Size flags changed", sized(axis, flags));
            }
            Msg::Expand(axis, expand) => {
                let flags = SizeFlags {
                    expand,
                    ..held(axis)
                };
                self.set_widget("Size flags changed", sized(axis, flags));
            }
            Msg::Visible(visible) => {
                self.set_widget("Visibility changed", WidgetProperty::Visible(visible));
            }
            Msg::Toggle(toggle) => {
                self.set_widget("Toggle mode changed", WidgetProperty::Toggle(toggle));
            }
            Msg::Focus(side, to) => {
                self.set_widget("Focus neighbor changed", WidgetProperty::Focus(side, to));
            }
            Msg::Handler(signal, function) => {
                let property = WidgetProperty::Handler(signal, function);
                self.set_widget("Signal connection changed", property);
            }
            Msg::Open(_) | Msg::Pick(_) | Msg::Type(..) | Msg::Commit(_) | Msg::Arrange(_) => {}
        }
    }

    fn shift_control(&mut self, up: bool) {
        let held = self.content().and_then(|held| held.widget());
        let Some((widget, node)) = held.zip(self.widget_node()) else {
            return;
        };
        let Some(parent) = node.parent else {
            return;
        };
        let at = widget.children(parent).position(|held| held.id == node.id);
        let to = at.and_then(|at| {
            if up {
                at.checked_sub(1)
            } else {
                at.checked_add(1)
            }
        });
        let node = node.id;
        if let Some(to) = to {
            self.edit_widget("Control moved", WidgetEdit::Reorder { node, to });
        }
    }

    fn commit_control(&mut self, part: Typed) {
        let typed = self.contents.widget.typed.take();
        let Some((_, text)) = typed.filter(|(held, _)| *held == part) else {
            return;
        };
        let folder = self.project_folder();
        let Some(node) = self.widget_node() else {
            return;
        };
        match written(part, &text, node, folder.as_ref()) {
            Ok(edit) => {
                self.edit_widget("Control changed", edit);
            }
            Err(why) => self.refuse(why),
        }
        // What was refused stays typed, beside the reason.
        if self.declarations.error.is_some() {
            self.contents.widget.typed = Some((part, text));
        }
    }
}
