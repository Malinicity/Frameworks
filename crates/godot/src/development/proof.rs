//! Calls one static function of the generated game's `Functions` class and says what it gave.
//! The name is data of the run (`res://proof.txt`); a name that is not a plain identifier is
//! refused before anything is called.

use godot::classes::file_access::ModeFlags;
use godot::classes::{ClassDb, FileAccess};
use godot::prelude::*;
use godot::register::info::MethodFlags;

const CLASS: &str = "Functions";

pub(super) fn run() -> Result<String, String> {
    let Some(file) = FileAccess::open("res://proof.txt", ModeFlags::READ) else {
        return Err(String::from("proof: no proof.txt"));
    };
    let named = file.get_as_text().to_string();
    let named = named.trim();
    if named.is_empty()
        || !named
            .chars()
            .all(|held| held.is_ascii_alphanumeric() || held == '_')
    {
        return Err(String::from("proof: a method name that cannot be called"));
    }
    let class = StringName::from(CLASS);
    if !ClassDb::singleton().class_exists(&class) {
        return Err(String::from("proof: the game registers no Functions"));
    }
    // A call the engine cannot make would stop this node before it could quit.
    let callable = ClassDb::singleton()
        .class_get_method_list_ex(&class)
        .no_inheritance(true)
        .done()
        .iter_shared()
        .any(|method| {
            super::dict::text(&method, "name") == named
                && super::dict::number(&method, "flags") & MethodFlags::STATIC.ord() as i64 != 0
                && super::dict::list(&method, "args").is_empty()
        });
    if !callable {
        return Err(["proof: no static method of no parameter called ", named].concat());
    }
    let method = StringName::from(named);
    let given = ClassDb::singleton().class_call_static(&class, &method, &[]);
    Ok(["PROOF ", &given.stringify().to_string()].concat())
}
