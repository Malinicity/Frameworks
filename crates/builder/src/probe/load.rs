//! Loading a library in a real engine before it is trusted: a scratch project
//! of this program's own, a fixed checking script and the contract as data.
//! Nothing here is generated from the graph and none of it is distributed.

use crate::environment::Engine;
use crate::install::{EXT, OWNED, RESOURCE, extension_text};
use crate::paths;
use crate::run::capture;
use crate::store::StoreError;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// How long the engine may take to load and answer.
const PATIENCE: Duration = Duration::from_secs(120);

const PROJECT: &str = "config_version=5\n\n[application]\nconfig/name=\"Frameworks load check\"\n";

const SCRIPT: &str = r#"extends SceneTree

func check_method(row: PackedStringArray) -> bool:
	var cls := StringName(row[1])
	var items := ClassDB.class_get_method_list(cls, true)
	if row[0] == "S":
		items = ClassDB.class_get_signal_list(cls, true)
	for item in items:
		if str(item["name"]) != row[2]:
			continue
		var types := PackedStringArray()
		for arg in item["args"]:
			types.append(str(arg["type"]))
		if ",".join(types) != row[3]:
			return false
		if row[0] == "S":
			return true
		var is_static := (int(item["flags"]) & METHOD_FLAG_STATIC) != 0
		var result: Dictionary = item["return"]
		if row[4] == "0" and (int(result["usage"]) & PROPERTY_USAGE_NIL_IS_VARIANT) != 0:
			return false
		return str(result["type"]) == row[4] and is_static == (row[5] == "1")
	return false

func check_property(row: PackedStringArray) -> bool:
	var cls := StringName(row[1])
	for item in ClassDB.class_get_property_list(cls, true):
		if str(item["name"]) != row[2]:
			continue
		var told := "%d:%s" % [item["hint"], item["hint_string"]]
		if str(item["type"]) != row[3] or (row[4] != "" and told != row[4]):
			return false
		if (int(item["usage"]) & PROPERTY_USAGE_STORAGE) == 0:
			return false
		return row[5] == "" or ClassDB.class_get_property_default_value(cls, row[2]) == str_to_var(row[5])
	return false

func _initialize() -> void:
	var data := FileAccess.open("res://expected.tsv", FileAccess.READ)
	if data == null:
		quit(2)
		return
	var seen := 0
	while data.get_position() < data.get_length():
		var row := data.get_line().split("\t", true)
		if row.size() != 6:
			quit(3)
			return
		var cls := StringName(row[1])
		var ok := ClassDB.class_exists(cls) and ClassDB.class_get_api_type(cls) == ClassDB.API_EXTENSION
		if ok and row[0] == "C":
			ok = str(ClassDB.get_parent_class(cls)) == row[2]
		elif ok and (row[0] == "M" or row[0] == "S"):
			ok = check_method(row)
		elif ok and row[0] == "P":
			ok = check_property(row)
		else:
			ok = false
		if not ok:
			printerr("contract row refused: ", " ".join(row))
			quit(4)
			return
		seen += 1
	var receipt := FileAccess.open("res://receipt.txt", FileAccess.WRITE)
	if receipt == null:
		quit(6)
		return
	receipt.store_line(str(seen))
	receipt.close()
	quit(0)
"#;

/// The last lines of what the engine said, enough to explain a refusal.
fn tail(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let from = lines.len().saturating_sub(20);
    lines
        .get(from..)
        .map_or_else(String::new, |held| held.join("\n"))
}

fn lay_out(scratch: &Path, name: &str, library: &[u8], rows: &str) -> std::io::Result<()> {
    let owned = paths::descend(scratch, OWNED)?;
    let version = paths::descend(&owned, "probe")?;
    let engine = paths::descend(scratch, ".godot")?;
    paths::new_file(&scratch.join("project.godot"), PROJECT.as_bytes())?;
    paths::new_file(
        &engine.join("extension_list.cfg"),
        [RESOURCE, "\n"].concat().as_bytes(),
    )?;
    paths::new_file(&owned.join(EXT), extension_text("probe", name).as_bytes())?;
    paths::new_file(&version.join(name), library)?;
    paths::new_file(&scratch.join("probe.gd"), SCRIPT.as_bytes())?;
    paths::new_file(&scratch.join("expected.tsv"), rows.as_bytes())
}

fn run(scratch: &Path, engine: &Engine, rows: &str, cancel: &AtomicBool) -> Result<(), StoreError> {
    let mut command = Command::new(&engine.path);
    command
        .arg("--headless")
        .arg("--path")
        .arg(scratch)
        .args(["--script", "res://probe.gd"]);
    let answer = capture(command, cancel, PATIENCE)?;
    let said = [answer.stdout.as_str(), "\n", &answer.stderr].concat();
    let receipt = paths::read(&scratch.join("receipt.txt"), 64)?;
    let counted = [&rows.lines().count().to_string(), "\n"].concat();
    let proven = receipt
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .is_some_and(|text| text.replace("\r\n", "\n") == counted);
    let failed = said.lines().any(|line| {
        let line = line.trim_start();
        line.starts_with("ERROR:") || line.starts_with("SCRIPT ERROR")
    });
    if !answer.success || !proven || failed {
        return Err(StoreError::Rejected(tail(&said)));
    }
    Ok(())
}

/// Load a copy of `library` in `engine` and check that it registers `rows`.
/// The game of a project that only has tools registers nothing: then it only has
/// to load.
/// The scratch project is made under `root`, which this program owns, and
/// removed afterwards.
pub(crate) fn verify(
    root: &Path,
    library: &Path,
    sum: (u64, u64),
    engine: &Engine,
    rows: &str,
    cancel: &AtomicBool,
) -> Result<(), StoreError> {
    let name = library
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or(StoreError::Refused("a library without a name"))?;
    let bytes = fs::read(library)?;
    let mut hash = compiler::Fnv::new();
    hash.feed(&bytes);
    if (bytes.len() as u64, hash.finish()) != sum {
        return Err(StoreError::Refused(
            "the library changed while it was checked",
        ));
    }
    let scratch = paths::sibling(&root.join("probe"))?;
    fs::create_dir(&scratch)?;
    let outcome = lay_out(&scratch, name, &bytes, rows)
        .map_err(StoreError::Io)
        .and_then(|()| run(&scratch, engine, rows, cancel));
    let removed = fs::remove_dir_all(&scratch);
    outcome?;
    Ok(removed?)
}

#[cfg(test)]
mod tests;
