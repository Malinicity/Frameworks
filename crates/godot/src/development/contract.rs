//! Does the engine see the classes a library was meant to register? The rows are data in the
//! private directory of the run; each is checked against what the engine itself reports.
//!
//! Row: kind, class, name, types, result, flag. `C` is a class (name is its parent), `M` a
//! method (types of the arguments in order, type of the result, `1` when static), `S` a signal,
//! `P` a property (type, hint and hint string as `hint:string`, initial value as text).

use godot::classes::file_access::ModeFlags;
use godot::classes::{ClassDb, FileAccess, ProjectSettings};
use godot::global::str_to_var;

use super::dict::{list, number, table, text};
use godot::prelude::*;

const STATIC: i64 = 32;
const NIL_IS_VARIANT: i64 = 131_072;
const STORAGE: i64 = 2;
/// A row as written: six columns, the empty ones kept.
const COLUMNS: usize = 6;

/// Whether reading `text` would make an object or load a resource: one of those words outside
/// every quoted string of it.
fn builds(text: &str) -> bool {
    let (mut quoted, mut escaped) = (false, false);
    for (at, held) in text.char_indices() {
        match held {
            _ if escaped => escaped = false,
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            _ if !quoted => {
                let rest = text.get(at..);
                let made = ["Object(", "Resource("];
                if rest.is_some_and(|rest| made.iter().any(|word| rest.starts_with(word))) {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

#[cfg(test)]
mod tests;

fn method_ok(row: &[&str]) -> bool {
    let (Some(kind), Some(class), Some(name), Some(types), Some(result), Some(fixed)) = (
        row.first(),
        row.get(1),
        row.get(2),
        row.get(3),
        row.get(4),
        row.get(5),
    ) else {
        return false;
    };
    let class = StringName::from(*class);
    let db = ClassDb::singleton();
    let items = if *kind == "S" {
        db.class_get_signal_list_ex(&class)
            .no_inheritance(true)
            .done()
    } else {
        db.class_get_method_list_ex(&class)
            .no_inheritance(true)
            .done()
    };
    for item in items.iter_shared() {
        if text(&item, "name") != *name {
            continue;
        }
        let arguments: Vec<String> = list(&item, "args")
            .iter_shared()
            .map(|argument| number(&argument, "type").to_string())
            .collect();
        if arguments.join(",") != *types {
            return false;
        }
        if *kind == "S" {
            return true;
        }
        let returned = table(&item, "return");
        if *result == "0" && number(&returned, "usage") & NIL_IS_VARIANT != 0 {
            return false;
        }
        let is_static = number(&item, "flags") & STATIC != 0;
        return number(&returned, "type").to_string() == *result && is_static == (*fixed == "1");
    }
    false
}

fn property_ok(row: &[&str]) -> bool {
    let (Some(class), Some(name), Some(kind), Some(hint), Some(initial)) =
        (row.get(1), row.get(2), row.get(3), row.get(4), row.get(5))
    else {
        return false;
    };
    let class = StringName::from(*class);
    let db = ClassDb::singleton();
    let items = db
        .class_get_property_list_ex(&class)
        .no_inheritance(true)
        .done();
    for item in items.iter_shared() {
        if text(&item, "name") != *name {
            continue;
        }
        let told = [
            number(&item, "hint").to_string(),
            ":".to_owned(),
            text(&item, "hint_string"),
        ]
        .concat();
        if number(&item, "type").to_string() != *kind || (!hint.is_empty() && told != *hint) {
            return false;
        }
        if number(&item, "usage") & STORAGE == 0 {
            return false;
        }
        if initial.is_empty() {
            return true;
        }
        let name = StringName::from(*name);
        return db.class_get_property_default_value(&class, &name) == str_to_var(*initial);
    }
    false
}

fn row_ok(row: &[&str]) -> bool {
    let (Some(kind), Some(class), Some(parent)) = (row.first(), row.get(1), row.get(2)) else {
        return false;
    };
    let name = StringName::from(*class);
    let db = ClassDb::singleton();
    let ours = db.class_exists(&name)
        && db.class_get_api_type(&name) == godot::classes::class_db::ApiType::EXTENSION;
    if !ours {
        return false;
    }
    match *kind {
        "C" => db.get_parent_class(&name) == *parent,
        "M" | "S" => method_ok(row),
        "P" => property_ok(row),
        _ => false,
    }
}

/// Reads `res://expected.tsv`, checks every row, and writes how many were accepted to
/// `res://receipt.txt`. Any row that is wrong, short or unknown fails the whole run.
pub(super) fn run() -> Result<String, String> {
    let Some(mut data) = FileAccess::open("res://expected.tsv", ModeFlags::READ) else {
        return Err(String::from("contract: no expected.tsv"));
    };
    let mut seen = 0_u64;
    while data.get_position() < data.get_length() {
        let line = data.get_line().to_string();
        let row: Vec<&str> = line.split('\t').collect();
        if row.len() != COLUMNS {
            return Err(String::from("contract: a row is not of six columns"));
        }
        // A default is read as data: the text that would build an object is not parsed.
        if row.last().is_some_and(|held| builds(held)) {
            return Err([
                "contract: a default may not make an object: ",
                &row.join(" "),
            ]
            .concat());
        }
        if !row_ok(&row) {
            return Err(["contract row refused: ", &row.join(" ")].concat());
        }
        seen += 1;
    }
    let Some(mut receipt) = FileAccess::open("res://receipt.txt", ModeFlags::WRITE) else {
        return Err(String::from("contract: the receipt cannot be written"));
    };
    receipt.store_line(&seen.to_string());
    let _ = ProjectSettings::singleton();
    Ok(String::from("FRAMEWORKS_CONTRACT_PASS"))
}
