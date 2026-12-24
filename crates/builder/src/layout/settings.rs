//! The settings of the user's project that change how a control looks and where it goes: the
//! window and its stretch, the project theme, and the color the window is cleared with. Their
//! lines are written into the preview project as they are, for the engine to read them as the
//! game does. The user's project is only read.

use super::PreviewFile;
use crate::paths;
use std::io;
use std::path::Path;
use std::sync::atomic::AtomicBool;

const LARGEST: u64 = 16 << 20;

/// The settings taken, by section and by how their names start.
const TAKEN: [(&str, &[&str]); 3] = [
    (
        "display",
        &[
            "window/size/viewport_",
            "window/size/window_",
            "window/stretch/",
        ],
    ),
    ("gui", &["theme/"]),
    ("rendering", &["environment/defaults/default_clear_color"]),
];

/// The settings that name a file of the project.
const FILES: [&str; 2] = ["theme/custom", "theme/custom_font"];

/// The lines of `settings` the preview takes, in their sections, and the files they name.
fn taken(settings: &str) -> (String, Vec<String>) {
    let mut lines = String::new();
    let mut named = Vec::new();
    let mut section = "";
    let mut written = "";
    for line in settings.lines() {
        if let Some(inside) = line.strip_prefix('[') {
            // A header that is not closed names no section.
            section = "";
            if let Some(held) = inside.trim_end().strip_suffix(']') {
                section = held;
            }
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let wanted = TAKEN.iter().any(|(held, starts)| {
            *held == section && starts.iter().any(|start| key.starts_with(start))
        });
        if !wanted {
            continue;
        }
        if written != section {
            written = section;
            lines.extend(["\n[", section, "]\n"]);
        }
        lines.extend([line, "\n"]);
        // A setting of one platform is written `name.platform`.
        let name = match key.split_once('.') {
            Some((name, _)) => name,
            None => key,
        };
        let file = value.trim().strip_prefix('"');
        let file = file.and_then(|held| held.strip_suffix('"'));
        if section == "gui"
            && FILES.contains(&name)
            && let Some(file) = file.filter(|held| !held.is_empty())
        {
            named.push(String::from(file));
        }
    }
    (lines, named)
}

/// The path of the text resource of `project` the engine calls `uid`, which its header says.
fn resource_of(project: &Path, uid: &str, cancel: &AtomicBool) -> io::Result<Option<String>> {
    let said = ["uid=\"", uid, "\""].concat();
    for held in crate::project::project_files(project, &["tres"], cancel)? {
        let Some(bytes) = paths::read(&held, LARGEST)? else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes);
        if text.lines().next().is_some_and(|head| head.contains(&said)) {
            let inside = held.strip_prefix(project).ok().and_then(Path::to_str);
            return Ok(inside.map(|held| ["res://", &held.replace('\\', "/")].concat()));
        }
    }
    Ok(None)
}

/// Write into the preview project at `preview` the settings of `project` that say how controls
/// look and where they go. Returns the files those settings name, for [`super::preview_assets`]
/// to copy.
pub fn preview_settings(
    project: Option<&Path>,
    preview: &Path,
    cancel: &AtomicBool,
) -> io::Result<Vec<PreviewFile>> {
    let Some(project) = project else {
        return Ok(Vec::new());
    };
    let Some(settings) = paths::read(&project.join("project.godot"), LARGEST)? else {
        return Ok(Vec::new());
    };
    let (lines, named) = taken(&String::from_utf8_lossy(&settings));
    if lines.is_empty() {
        return Ok(Vec::new());
    }
    let target = preview.join("project.godot");
    let held = paths::read(&target, LARGEST)?;
    let mut whole = match &held {
        Some(held) => held.clone(),
        None => Vec::new(),
    };
    whole.extend_from_slice(lines.as_bytes());
    paths::replace(&target, preview, held.as_deref(), Some(&whole))?;
    let mut files = Vec::new();
    for name in named {
        let mut file = PreviewFile {
            uid: String::new(),
            path: name,
        };
        if file.path.starts_with("uid://") {
            file.uid.clone_from(&file.path);
            // One that is not found keeps its identity for a name, and is told as absent.
            if let Some(found) = resource_of(project, &file.uid, cancel)? {
                file.path = found;
            }
        }
        files.push(file);
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::taken;

    #[test]
    fn only_what_changes_the_look_of_controls_is_taken() {
        let settings = concat!(
            "[application]\nrun/main_scene=\"res://m.tscn\"\n",
            "[display]\nwindow/size/viewport_width=640\nwindow/size/mode=3\n",
            "window/stretch/mode=\"canvas_items\"\n",
            "[gui]\ntheme/custom=\"res://ui/t.tres\"\ntheme/custom_font.windows=\"res://f.ttf\"\n",
            "[autoload]\nA=\"*res://a.gd\"\n",
        );
        let (lines, named) = taken(settings);
        assert_eq!(
            lines,
            concat!(
                "\n[display]\nwindow/size/viewport_width=640\n",
                "window/stretch/mode=\"canvas_items\"\n",
                "\n[gui]\ntheme/custom=\"res://ui/t.tres\"\n",
                "theme/custom_font.windows=\"res://f.ttf\"\n",
            )
        );
        assert_eq!(named, ["res://ui/t.tres", "res://f.ttf"]);
    }
}
