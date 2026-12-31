//! The picture Godot draws of a layout. The engine is run with a window nothing shows, so that
//! it renders, and writes the canvas of that window raw beside its answer.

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
/// The arguments of an engine whose window is under `HWND_MESSAGE` of Windows: what is under
/// it is never on a screen, in the taskbar or in the list of windows, and is still rendered to.
pub const UNSEEN_WINDOW: [&str; 2] = ["--wid", "-3"];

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
    let size = [view.width.to_string(), view.height.to_string()].join("x");
    command
        .args(UNSEEN_WINDOW)
        .args(["--resolution", &size])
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
