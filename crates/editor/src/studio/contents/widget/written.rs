//! The edit that writes what was typed in a field of a control.

use super::super::number;
use super::Typed;
use crate::studio::build::project::Folder;
use std::sync::atomic::AtomicBool;
use visual::graph::Float;
use visual::semantic::{
    Edges, TextureFile, ThemeFile, ValueRange, WidgetEdit, WidgetNode, WidgetProperty, WidgetSide,
};

const NOT_A_COUNT: &str = "Type a whole number from zero";

pub(super) const fn side(edges: Edges, side: WidgetSide) -> Float {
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

fn count(text: &str) -> Result<u32, &'static str> {
    text.trim().parse().map_err(|_| NOT_A_COUNT)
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
pub(super) fn written(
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
        Typed::Tooltip => WidgetProperty::Tooltip(text.into()),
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
        Typed::Step => {
            let typed = !text.trim().is_empty();
            WidgetProperty::Step(typed.then(|| number(text)).transpose()?)
        }
        Typed::Columns => WidgetProperty::Columns(count(text)?),
        Typed::Margin(at) => {
            let mut margins = node.settings.margins;
            *margins.slot(at) = count(text)?;
            WidgetProperty::Margins(margins)
        }
        Typed::Item(at) => {
            let mut items = node.settings.items.clone();
            let item = items
                .get_mut(usize::from(at))
                .ok_or("That option is gone")?;
            *item = text.into();
            WidgetProperty::Items(items)
        }
        Typed::Title => WidgetProperty::Title(text.into()),
        Typed::Placeholder => WidgetProperty::Placeholder(text.into()),
        Typed::CellSize => {
            let cell = (!text.trim().is_empty()).then(|| count(text)).transpose()?;
            WidgetProperty::CellSize(cell)
        }
    };
    Ok(WidgetEdit::Set { node: id, property })
}
