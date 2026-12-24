//! What the engine says each control of a layout looks like, with the values its themes give,
//! and how it puts the canvas the controls are laid out in into the window. Nothing here
//! resolves a theme or a stretch: every value is one the engine told.

use super::{ViewRect, ViewSize};
use crate::json::Json;

/// A color as the engine holds it: red, green, blue and alpha, from zero to one.
pub type Rgba = [f32; 4];

/// What a box casts, or what goes round or under the letters of a text, in the canvas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PaintCast {
    /// How far it grows past the shape it is of.
    pub size: f64,
    /// How far it is moved across and down.
    pub offset: [f64; 2],
    pub color: Rgba,
}

/// A box of a style: its filled inside, its border and its corners.
#[derive(Clone, Debug, PartialEq)]
pub struct PaintBox {
    /// In the canvas the controls are laid out in.
    pub rect: ViewRect,
    /// `None` when the inside is not drawn.
    pub fill: Option<Rgba>,
    /// The widths of the left, top, right and bottom borders.
    pub border: [f64; 4],
    pub border_color: Rgba,
    /// The radii of the top left, top right, bottom right and bottom left corners.
    pub radius: [f64; 4],
    pub shadow: Option<PaintCast>,
}

/// Where a text sits along one axis of its area.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Along {
    #[default]
    Start,
    Center,
    End,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PaintText {
    pub text: String,
    pub color: Rgba,
    /// The height of the font, in the canvas.
    pub size: f64,
    /// The room the style leaves the text, in the canvas.
    pub area: ViewRect,
    pub horizontal: Along,
    pub vertical: Along,
    /// Whether it breaks into lines at the width of its area.
    pub wrap: bool,
    /// Which font of the layout it is drawn with; `None` when the engine draws it with its own
    /// or the font has no file.
    pub font: Option<usize>,
    /// Round its letters; it is not moved.
    pub outline: Option<PaintCast>,
    pub shadow: Option<PaintCast>,
}

/// What a control draws of itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Paint {
    /// In the order they are drawn.
    pub boxes: Vec<PaintBox>,
    pub label: Option<PaintText>,
    /// What the engine would draw and the picture cannot.
    pub missing: Vec<String>,
    /// Where it is drawn at all, in the canvas, when it or a control above it cuts what it
    /// holds.
    pub clip: Option<ViewRect>,
}

/// The window of a preview and the canvas in it, as the stretch settings of the project give
/// them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    /// The window the game would open.
    pub window: ViewSize,
    /// The canvas the controls are anchored in.
    pub canvas: [f64; 2],
    /// Canvas to window: a point of the canvas is at `offset + point * scale`.
    pub scale: [f64; 2],
    pub offset: [f64; 2],
    /// The color the game clears its window with.
    pub clear: Rgba,
    /// The window the project opens by itself.
    pub project_window: ViewSize,
}

impl Screen {
    /// A window that is its own canvas.
    pub fn plain(size: ViewSize) -> Self {
        Self {
            window: size,
            canvas: [f64::from(size.width), f64::from(size.height)],
            scale: [1.0, 1.0],
            offset: [0.0, 0.0],
            clear: [0.0, 0.0, 0.0, 1.0],
            project_window: size,
        }
    }
}

fn number(held: &Json) -> Option<f64> {
    match held {
        Json::Number(held) => held.parse().ok(),
        _ => None,
    }
}

/// A list of exactly `N` numbers.
fn numbers<const N: usize>(held: Option<&Json>) -> Option<[f64; N]> {
    let rows = held?.list();
    let found: Option<Vec<f64>> = rows.iter().map(number).collect();
    found?.try_into().ok()
}

fn rgba(held: Option<&Json>) -> Option<Rgba> {
    Some(numbers::<4>(held)?.map(|part| part as f32))
}

fn rect(held: Option<&Json>) -> Option<ViewRect> {
    let [x, y, width, height] = numbers::<4>(held)?;
    Some(ViewRect {
        x,
        y,
        width,
        height,
    })
}

fn size(held: Option<&Json>) -> Option<ViewSize> {
    let [width, height] = numbers::<2>(held)?;
    Some(ViewSize {
        width: width as u32,
        height: height as u32,
    })
}

fn along(held: Option<&Json>) -> Option<Along> {
    Some(match held?.text()? {
        "start" => Along::Start,
        "center" => Along::Center,
        "end" => Along::End,
        _ => return None,
    })
}

/// The size, the two offsets and the color of a cast, when the row has one.
fn cast(row: &Json, key: &str) -> Option<Option<PaintCast>> {
    let Some(held) = row.get(key) else {
        return Some(None);
    };
    let [size, across, down, red, green, blue, alpha] = numbers::<7>(Some(held))?;
    Some(Some(PaintCast {
        size,
        offset: [across, down],
        color: [red, green, blue, alpha].map(|part| part as f32),
    }))
}

fn boxed(row: &Json) -> Option<PaintBox> {
    let fill = match row.get("fill") {
        Some(held) => Some(rgba(Some(held))?),
        None => None,
    };
    Some(PaintBox {
        rect: rect(row.get("rect"))?,
        fill,
        border: numbers(row.get("border"))?,
        border_color: rgba(row.get("border_color"))?,
        radius: numbers(row.get("radius"))?,
        shadow: cast(row, "shadow")?,
    })
}

fn label(row: &Json) -> Option<PaintText> {
    let font = match row.get("font") {
        Some(held) => Some(number(held)? as usize),
        None => None,
    };
    Some(PaintText {
        font,
        text: row.get("text")?.text()?.to_owned(),
        color: rgba(row.get("color"))?,
        size: number(row.get("size")?)?,
        area: rect(row.get("area"))?,
        horizontal: along(row.get("horizontal"))?,
        vertical: along(row.get("vertical"))?,
        wrap: row.get("wrap").and_then(Json::boolean)?,
        outline: cast(row, "outline")?,
        shadow: cast(row, "shadow")?,
    })
}

pub(super) fn paint(row: &Json) -> Option<Paint> {
    let boxes: Option<Vec<PaintBox>> = row.get("boxes")?.list().iter().map(boxed).collect();
    let text = match row.get("label") {
        Some(held) => Some(label(held)?),
        None => None,
    };
    let missing = row.get("missing")?.list().iter();
    let missing: Option<Vec<String>> = missing.map(|held| held.text().map(str::to_owned)).collect();
    let clip = match row.get("clip") {
        Some(held) => Some(rect(Some(held))?),
        None => None,
    };
    Some(Paint {
        boxes: boxes?,
        label: text,
        missing: missing?,
        clip,
    })
}

pub(super) fn screen(row: &Json) -> Option<Screen> {
    Some(Screen {
        window: size(row.get("window"))?,
        canvas: numbers(row.get("canvas"))?,
        scale: numbers(row.get("scale"))?,
        offset: numbers(row.get("offset"))?,
        clear: rgba(row.get("clear"))?,
        project_window: size(row.get("project_window"))?,
    })
}
