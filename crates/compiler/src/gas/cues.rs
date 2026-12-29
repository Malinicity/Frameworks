//! The cue scenes of a game: each row of the `Cue` table says which scene plays
//! a tag. The compiler holds a row to the table of tags and to the form of a
//! scene path. It reads documents and not the files of the project, so the game
//! says whether the scene is there, when it loads it.

use crate::emit::quoted;
use crate::relations;
use crate::rows::{has, table, text};
use visual::semantic::Symbols;

const WRONG: &str = "A field of a cue has the wrong kind of value.";

fn is_scene(path: &str) -> bool {
    let file = path.starts_with("res://") && (path.ends_with(".tscn") || path.ends_with(".scn"));
    let by_identity = path.strip_prefix("uid://").is_some_and(|id| !id.is_empty());
    file || by_identity
}

/// The statement that hands the rows to the game, or nothing when there are none.
pub(super) fn cue_scenes(symbols: &Symbols) -> Result<String, &'static str> {
    let Some((structure, held)) = table(symbols, "Cue", "A document holds one table of cues.")?
    else {
        return Ok(String::new());
    };
    // A structure of the game's own that happens to be called so has neither column.
    if !has(structure, "Tag") && !has(structure, "Scene") {
        return Ok(String::new());
    }
    relations::admit(symbols, structure, &held.rows, |_| true)?;
    let mut named = Vec::new();
    let mut out = String::new();
    for row in &held.rows {
        let tag = text(structure, &row.value, "Tag", WRONG)?;
        if named.contains(&tag) {
            return Err("Two rows of the table of cues name the same tag.");
        }
        named.push(tag);
        let scene = text(structure, &row.value, "Scene", WRONG)?;
        if !is_scene(scene) {
            return Err(
                "Scene of a cue is the res:// path of a .tscn or .scn file, or its uid:// identity.",
            );
        }
        out.push_str(&["        (", &quoted(tag), ", ", &quoted(scene), "),\n"].concat());
    }
    Ok(if out.is_empty() {
        out
    } else {
        ["    gas_godot::declare_cues(&[\n", &out, "    ]);\n"].concat()
    })
}
