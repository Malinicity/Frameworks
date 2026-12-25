//! What a file of each kind names by a path.

use crate::json::{self, Json};
use crate::project::Text;

/// The paths a scene or a resource of text names, or nothing when it is not one.
pub(in super::super) fn external(source: &str) -> Option<Vec<String>> {
    let text = Text::read(source.to_owned()).ok()?;
    let held = text.sections.iter();
    let held = held.filter(|section| text.tag(section) == "ext_resource");
    Some(
        held.filter_map(|section| text.named(section, "path"))
            .collect(),
    )
}

/// The texture a line of a material names, after the options before it. A name keeps its spaces.
fn textures(line: &str) -> Vec<String> {
    let Some((keyword, after)) = line.trim().split_once(char::is_whitespace) else {
        return Vec::new();
    };
    let keyword = keyword.to_ascii_lowercase();
    let textured = keyword.starts_with("map_")
        || matches!(
            keyword.as_str(),
            "bump" | "disp" | "decal" | "refl" | "norm"
        );
    if !textured {
        return Vec::new();
    }
    let mut rest = after.trim();
    while let Some((option, after)) = rest.split_once(char::is_whitespace)
        && option.starts_with('-')
    {
        let most = match option {
            "-o" | "-s" | "-t" => 3,
            "-mm" => 2,
            "-blendu" | "-blendv" | "-bm" | "-boost" | "-cc" | "-clamp" | "-imfchan"
            | "-texres" | "-type" => 1,
            // What it takes is not known: the whole and its last word are both looked for.
            _ => {
                let last = rest.split_whitespace().last();
                return [Some(rest), last]
                    .into_iter()
                    .flatten()
                    .map(str::to_owned)
                    .collect();
            }
        };
        rest = after.trim_start();
        for _ in 0..most {
            let Some((value, after)) = rest.split_once(char::is_whitespace) else {
                break;
            };
            if most == 3 && value.parse::<f64>().is_err() {
                break;
            }
            rest = after.trim_start();
        }
    }
    vec![rest.to_owned()]
}

fn uri_decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(byte) = bytes.get(at) {
        let code = bytes
            .get(at + 1..at + 3)
            .and_then(|pair| std::str::from_utf8(pair).ok())
            .and_then(|pair| u8::from_str_radix(pair, 16).ok());
        match (*byte, code) {
            (b'%', Some(code)) => {
                out.push(code);
                at += 3;
            }
            (byte, _) => {
                out.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// What a file of each kind names by a path, or nothing when it cannot be read as its kind.
pub(super) fn written(extension: &str, text: &str) -> Option<Vec<String>> {
    let mut found = Vec::new();
    match extension {
        "tscn" | "tres" => found = external(text)?,
        "gltf" => {
            let held = json::parse(text)?;
            for list in ["buffers", "images"] {
                let rows = held.get(list).map_or(&[][..], Json::list);
                let uris = rows.iter().filter_map(|row| row.get("uri"));
                found.extend(uris.filter_map(Json::text).map(uri_decoded));
            }
        }
        "gdshader" | "gdshaderinc" => {
            let lines = text.lines().map(str::trim_start);
            let included = lines.filter(|line| line.starts_with("#include"));
            found.extend(included.filter_map(|line| line.split('"').nth(1).map(str::to_owned)));
        }
        // One name with spaces, or several names: both are looked for.
        "obj" => {
            for line in text.lines() {
                if let Some(rest) = line.trim().strip_prefix("mtllib") {
                    found.push(rest.trim().to_owned());
                    found.extend(rest.split_whitespace().map(str::to_owned));
                }
            }
        }
        "mtl" => found.extend(text.lines().flat_map(textures)),
        _ => {}
    }
    found.retain(|path| !path.is_empty());
    Some(found)
}
