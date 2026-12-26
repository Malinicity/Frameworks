//! What the preview of a class lays out in a view of a given size: each control where the engine
//! put it, the picture it drew of them, or the kind of the refusal. The engine runs on a
//! preview project the caller has prepared, and the node of the preview answers in a file of it.

mod assets;
mod depends;
mod paint;
mod pixels;
mod settings;

pub use assets::{Gap, PreviewFile, Withheld, preview_assets};
pub use paint::{Along, Paint, PaintBox, PaintText, Rgba, Screen};
pub use pixels::PreviewPixels;
pub use settings::preview_settings;

use crate::json::{self, Json};
use crate::paths;
use crate::run::{Failure, capture, tail};
use std::fmt;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// The file the node of the preview writes at the root of its project.
const ANSWER: &str = "frameworks_layout.json";
const BYTES: u64 = 4 << 20;
/// The file the node writes each font of a layout in, before its number.
const FONT: &str = "frameworks_font_";
const LARGEST_FONT: u64 = 64 << 20;
const LIMIT: Duration = Duration::from_secs(60);
/// The longest side of a view.
const SIDE: u32 = 16_384;

/// The size of the window a class is laid out in, each side from 1 to 16384.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ViewSize {
    pub width: u32,
    pub height: u32,
}

/// Where a control is in the canvas, from its top left corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// One control of the tree a class made.
#[derive(Clone, Debug, PartialEq)]
pub struct PreviewControl {
    /// From the root, which is `.`; a node below it is `Rows/Title`.
    pub path: String,
    /// The class of the engine.
    pub class: String,
    pub rect: ViewRect,
    /// Whether it is drawn: it and every control above it are visible.
    pub visible: bool,
    /// The text of a button or a label, or the percentage a progress bar writes over itself;
    /// empty for any other, and for a bar that writes none.
    pub text: String,
    /// What it draws of itself, as its themes say.
    pub paint: Paint,
}

/// A font a text of the layout is drawn with, as the file the engine holds.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PreviewFont {
    /// The family the engine reads in it.
    pub name: String,
    pub data: Arc<[u8]>,
}

/// What a preview tells: the window and its canvas, the controls in the canvas, and the fonts
/// their texts name by number.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub screen: Screen,
    pub controls: Vec<PreviewControl>,
    pub fonts: Vec<PreviewFont>,
    /// What Godot drew of the canvas; `None` for a window too large to draw.
    pub pixels: Option<PreviewPixels>,
}

/// Why the preview tells nothing of a class.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LayoutRefusal {
    /// The view size or the class cannot be asked for.
    Arguments,
    NoInstances,
    NoConstruction,
    /// The construction removed its own instance.
    Removed,
    Faulted,
    /// A node, a resource or a material has a script.
    Scripted,
    TooDeep,
    /// A node of a class the preview does not copy.
    Unsupported,
    Unmade,
    NotAControl,
}

impl LayoutRefusal {
    fn of(word: &str) -> Option<Self> {
        Some(match word {
            "arguments" => Self::Arguments,
            "no_instances" => Self::NoInstances,
            "no_construction" => Self::NoConstruction,
            "removed" => Self::Removed,
            "faulted" => Self::Faulted,
            "scripted" => Self::Scripted,
            "too_deep" => Self::TooDeep,
            "unsupported" => Self::Unsupported,
            "unmade" => Self::Unmade,
            "not_a_control" => Self::NotAControl,
            _ => return None,
        })
    }
}

#[derive(Debug)]
pub enum LayoutError {
    Refused {
        refusal: LayoutRefusal,
        message: String,
    },
    Cancelled,
    /// The engine could not be run, or gave no answer that can be read.
    Failed(String),
}

impl fmt::Display for LayoutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused { message, .. } => f.write_str(message),
            Self::Cancelled => f.write_str("the preview was cancelled"),
            Self::Failed(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for LayoutError {}

impl From<std::io::Error> for LayoutError {
    fn from(error: std::io::Error) -> Self {
        Self::Failed(error.to_string())
    }
}

/// The controls `class` makes of itself, parents before their children, in a window of `view`.
///
/// `project` is a preview project: a built generation is installed in it, the development library
/// is added to it and `preview.tscn` holds one `FrameworksPreview`; [`preview_settings`] gives it
/// the stretch and theme settings of the user's project and [`preview_assets`] copies in the
/// files of it the class is shown with.
/// `engine` is run and waited for, so this is for a worker thread; a small window of it is on
/// the screen meanwhile.
pub fn preview_layout(
    engine: &Path,
    project: &Path,
    class: &str,
    view: ViewSize,
    cancel: &AtomicBool,
) -> Result<Layout, LayoutError> {
    let sides = 1..=SIDE;
    if class.is_empty() || !sides.contains(&view.width) || !sides.contains(&view.height) {
        return Err(LayoutError::Refused {
            refusal: LayoutRefusal::Arguments,
            message: String::from("A preview needs a class and a view of 1 to 16384 a side"),
        });
    }
    let asked = [
        class.to_owned(),
        view.width.to_string(),
        view.height.to_string(),
    ];
    let mut command = Command::new(engine);
    pixels::draw(&mut command, project, view)?;
    let told = answered(command, project, &asked, cancel)?;
    let unread = || told.unread();
    let held = &told.answer;
    if let Some(word) = held.get("refusal").and_then(Json::text) {
        let refusal = LayoutRefusal::of(word).ok_or_else(unread)?;
        let message = held.get("message").and_then(Json::text);
        let message = message.ok_or_else(unread)?.to_owned();
        return Err(LayoutError::Refused { refusal, message });
    }
    let rows = held.get("controls").filter(|_| told.success);
    let rows = rows.ok_or_else(unread)?.list();
    let controls: Option<Vec<PreviewControl>> = rows.iter().map(control).collect();
    let screen = held.get("screen").and_then(paint::screen);
    let mut fonts = Vec::new();
    for (number, name) in held
        .get("fonts")
        .ok_or_else(unread)?
        .list()
        .iter()
        .enumerate()
    {
        let file = project.join([FONT, &number.to_string()].concat());
        let data = paths::read(&file, LARGEST_FONT)?.ok_or_else(unread)?;
        fonts.push(PreviewFont {
            name: name.text().ok_or_else(unread)?.to_owned(),
            data: data.into(),
        });
    }
    Ok(Layout {
        screen: screen.ok_or_else(unread)?,
        controls: controls.ok_or_else(unread)?,
        pixels: pixels::read(project, held)?,
        fonts,
    })
}

/// What a run of the node of the preview answered.
struct Answered {
    answer: Json,
    success: bool,
    stderr: String,
}

impl Answered {
    fn unread(&self) -> LayoutError {
        unanswered(&self.stderr)
    }
}

fn unanswered(stderr: &str) -> LayoutError {
    let said = tail(stderr);
    LayoutError::Failed(["the preview told no layout: ", &said].concat())
}

/// Run the node of the preview project at `project` headless with `asked` and read its answer.
fn ask(
    engine: &Path,
    project: &Path,
    asked: &[String],
    cancel: &AtomicBool,
) -> Result<Answered, LayoutError> {
    let mut command = Command::new(engine);
    command.arg("--headless");
    answered(command, project, asked, cancel)
}

/// Run `command`, an engine told how to open, on the node of the preview project at `project`.
fn answered(
    mut command: Command,
    project: &Path,
    asked: &[String],
    cancel: &AtomicBool,
) -> Result<Answered, LayoutError> {
    let answer = project.join(ANSWER);
    if paths::present(&answer)? {
        paths::remove_file(&answer)?;
    }
    command
        .args(["--quit-after", "600", "--path"])
        .arg(project)
        .args(["res://preview.tscn", "--"])
        .args(asked);
    let ran = capture(command, cancel, LIMIT).map_err(|failure| match failure {
        Failure::Cancelled => LayoutError::Cancelled,
        Failure::Process(error) => error.into(),
    })?;
    let held = paths::read(&answer, BYTES)?;
    let held = held.and_then(|held| String::from_utf8(held).ok());
    let held = held.and_then(|text| json::parse(&text));
    Ok(Answered {
        answer: held.ok_or_else(|| unanswered(&ran.stderr))?,
        success: ran.success,
        stderr: ran.stderr,
    })
}

fn control(row: &Json) -> Option<PreviewControl> {
    let text = |key| row.get(key).and_then(Json::text).map(str::to_owned);
    let number = |key| match row.get(key) {
        Some(Json::Number(held)) => held.parse::<f64>().ok(),
        _ => None,
    };
    Some(PreviewControl {
        path: text("path")?,
        class: text("class")?,
        rect: ViewRect {
            x: number("x")?,
            y: number("y")?,
            width: number("width")?,
            height: number("height")?,
        },
        visible: row.get("visible").and_then(Json::boolean)?,
        text: text("text")?,
        paint: paint::paint(row.get("paint")?)?,
    })
}
