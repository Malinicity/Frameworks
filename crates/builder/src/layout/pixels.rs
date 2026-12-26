//! The picture Godot draws of a layout. The engine renders the view into a window inside its
//! own, which may be any size, and writes the canvas of that view raw beside its answer.

use super::{LayoutError, ViewSize};
use crate::json::Json;
use crate::paths;
use std::fmt;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;

/// The file the node of the preview writes the picture in.
const FILE: &str = "frameworks_pixels.rgba";
/// The most pixels of a window that is drawn, and its longest side; a larger one is only laid
/// out. The application draws the picture as one texture, which has these limits.
const MOST: u64 = 4096 * 4096;
const LONGEST: u32 = 8192;
/// The size of the window on the screen. It holds the window of the view and is on the screen
/// while the engine runs: small, without a frame or the focus.
/// Under the `viewport` stretch of a project the engine hangs on a window of one pixel.
/// The display driver stays the default one: the Wayland one can hang as the engine ends.
const ROOT: &str = "64x64";
/// The settings of the preview project that keep the frame and the focus off that window.
const UNNOTICED: (&str, &[u8]) = (
    "override.cfg",
    b"[display]\nwindow/size/borderless=true\nwindow/size/no_focus=true\n",
);

/// The canvas as the engine drew it: rows from the top, four bytes a pixel, red first. It
/// covers the canvas of the [`super::Screen`] of the same layout.
#[derive(Clone, Eq, PartialEq)]
pub struct PreviewPixels {
    pub width: u32,
    pub height: u32,
    pub data: Arc<[u8]>,
}

impl fmt::Debug for PreviewPixels {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PreviewPixels")
            .field("width", &self.width)
            .field("height", &self.height)
            .finish_non_exhaustive()
    }
}

/// Start the engine of `command` for a view: drawing it when it is not too large, and headless
/// otherwise. The picture of an earlier run is removed first.
///
/// The engine draws only what the node of the preview asks for.
pub(super) fn draw(command: &mut Command, project: &Path, view: ViewSize) -> std::io::Result<()> {
    let file = project.join(FILE);
    if paths::present(&file)? {
        paths::remove_file(&file)?;
    }
    let area = u64::from(view.width) * u64::from(view.height);
    if area > MOST || view.width.max(view.height) > LONGEST {
        command.arg("--headless");
        return Ok(());
    }
    let (name, settings) = UNNOTICED;
    if !paths::present(&project.join(name))? {
        paths::new_file(&project.join(name), settings)?;
    }
    command
        .args(["--disable-render-loop", "--resolution", ROOT])
        .args(["--rendering-method", "gl_compatibility"])
        .args(["--audio-driver", "Dummy", "--disable-vsync"]);
    Ok(())
}

/// The picture `answer` tells of; `None` when it tells of none.
pub(super) fn read(project: &Path, answer: &Json) -> Result<Option<PreviewPixels>, LayoutError> {
    let Some(size) = answer.get("pixels") else {
        return Ok(None);
    };
    let unread = || LayoutError::Failed(String::from("the picture of the preview cannot be read"));
    let sides: Vec<u32> = size.list().iter().filter_map(Json::index).collect();
    let [width, height] = sides[..] else {
        return Err(unread());
    };
    let bytes = u64::from(width) * u64::from(height) * 4;
    if bytes > MOST * 4 {
        return Err(unread());
    }
    let data = paths::read(&project.join(FILE), bytes)?;
    let data = data.filter(|held| held.len() as u64 == bytes);
    Ok(Some(PreviewPixels {
        width,
        height,
        data: data.ok_or_else(unread)?.into(),
    }))
}
