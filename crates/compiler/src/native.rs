//! What a program uses of the engine.
//!
//! Two documents that use one class of the engine each have a record of it.
//! The program has one: every engine class and enumeration is named by its
//! place in the program, under a document of its own that no author can have.

use crate::ir::{Qual, Signal, Ty};
use visual::graph::Pin;
use visual::semantic::{Holding, Index, NativeSort, Passing, Receiver};

/// The document every declaration of the engine belongs to.
pub const ENGINE: u128 = u128::MAX;

/// A class, singleton, value type or script the program names.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativeClass {
    pub id: Qual,
    /// What the engine calls it.
    pub name: String,
    /// Whether only the Godot editor has it.
    pub editor: bool,
    pub sort: NativeSort,
    pub holding: Holding,
    /// The engine classes it inherits from, nearest first.
    pub lineage: Vec<String>,
    pub signals: Vec<Signal>,
}

/// A value that crosses to or from the engine.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Slot {
    pub name: String,
    pub ty: Ty,
    pub passing: Passing,
    /// Whether the engine has a value of its own for it.
    pub optional: bool,
    /// The pin of the node that gives it.
    pub pin: Pin,
}

/// How a member is used.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Act {
    Call {
        receiver: Receiver,
        /// Called by name with checked arguments.
        dynamic: bool,
    },
    /// By its name, whatever the binding knows: of an instance, or of the
    /// script itself when the function needs none.
    Invoke { receiver: Receiver },
    /// Through `getter`, or by name when it has none to call.
    Read {
        getter: String,
        index: Option<Index>,
    },
    /// Through `setter`; its only argument is the value.
    Write {
        setter: String,
        index: Option<Index>,
    },
}

/// One use of a member of the engine.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Native {
    /// The class that declares the member.
    pub owner: Qual,
    pub name: String,
    pub act: Act,
    pub args: Vec<Slot>,
    pub result: Option<Slot>,
    /// It only looks: nothing it does can run other code or free an object.
    pub reads: bool,
}

/// The name the binding gives the method or parameter `name`.
pub fn method(name: &str) -> String {
    if name == "new" {
        return String::from("instantiate");
    }
    let mut out = String::from(name);
    if RESERVED.contains(&name) {
        out.push('_');
    }
    out
}

/// The name the binding gives the method `name` of `owner`.
pub fn method_of(owner: &NativeClass, name: &str) -> String {
    let node = owner.name == "Node" || owner.lineage.iter().any(|held| held == "Node");
    // The plain one ends the game for a node that is in no tree. Other
    // classes have a method of this name that is not that one.
    if node && name == "get_tree" {
        return String::from("get_tree_or_null");
    }
    method(name)
}

/// Words the binding writes with an underscore after them.
const RESERVED: [&str; 51] = [
    "as", "break", "const", "continue", "crate", "else", "enum", "extern", "false", "fn", "for",
    "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return",
    "self", "Self", "static", "struct", "super", "trait", "true", "type", "unsafe", "use", "where",
    "while", "async", "await", "dyn", "abstract", "become", "box", "do", "final", "macro",
    "override", "priv", "typeof", "unsized", "virtual", "yield", "try",
];

/// The name the binding gives the engine class `name`: every run of capitals
/// is one word, except a few that keep the engine's spelling.
pub fn class(name: &str) -> String {
    match name {
        "JSONRPC" => return String::from("JsonRpc"),
        "OpenXRAPIExtension" => return String::from("OpenXrApiExtension"),
        "OpenXRIPBinding" => return String::from("OpenXrIpBinding"),
        _ => {}
    }
    const KEPT: [(&str, &str); 5] = [
        ("GdExtension", "GDExtension"),
        ("GdNative", "GDNative"),
        ("GdScript", "GDScript"),
        ("Vsync", "VSync"),
        ("Sdfgiy", "SdfgiY"),
    ];
    let spelled = pascal(name);
    let keep = |text: String, (from, to): &(&str, &str)| text.replace(from, to);
    KEPT.iter().fold(spelled, keep)
}

/// `name` with each of its words starting in a capital and the rest of it in
/// small letters. A word ends before a capital that follows a small letter,
/// and before the last capital of a run that a small letter follows.
/// The path of the binding's enumeration `name`, which its class precedes.
pub fn enumeration(name: &str) -> Option<String> {
    let (owner, name) = name.split_once('.')?;
    let path = [
        "godot::classes::",
        &snake(&class(owner)),
        "::",
        &pascal(name),
    ];
    Some(path.concat())
}

/// `name` in small letters, its words apart.
fn snake(name: &str) -> String {
    let characters: Vec<char> = name.chars().collect();
    let mut out = String::new();
    for (at, character) in characters.iter().enumerate() {
        let before = at.checked_sub(1).and_then(|at| characters.get(at));
        let after = characters.get(at + 1);
        let after_small = before.is_some_and(char::is_ascii_lowercase);
        let ends = before.is_some_and(char::is_ascii_uppercase)
            && after.is_some_and(char::is_ascii_lowercase);
        let large = character.is_ascii_uppercase() && (after_small || ends);
        if large || (character.is_ascii_digit() && after_small) {
            out.push('_');
        }
        out.push(character.to_ascii_lowercase());
    }
    out
}

fn pascal(name: &str) -> String {
    let characters: Vec<char> = name.chars().collect();
    let mut out = String::new();
    let mut starts = true;
    // The case of the last letter of the word so far.
    let mut small = None;
    for (at, character) in characters.iter().copied().enumerate() {
        if !character.is_ascii_alphanumeric() {
            (starts, small) = (true, None);
            continue;
        }
        let next_small = characters.get(at + 1).is_some_and(char::is_ascii_lowercase);
        let ends = small == Some(true) || (small == Some(false) && next_small);
        if character.is_ascii_uppercase() && ends {
            starts = true;
        }
        out.push(if starts {
            character.to_ascii_uppercase()
        } else {
            character.to_ascii_lowercase()
        });
        starts = false;
        if character.is_ascii_alphabetic() {
            small = Some(character.is_ascii_lowercase());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::class;

    #[test]
    fn classes_are_spelled_as_the_binding_spells_them() {
        let spelled = [
            ("CharacterBody2D", "CharacterBody2D"),
            ("AABB", "Aabb"),
            ("CPUParticles3D", "CpuParticles3D"),
            ("HTTPRequest", "HttpRequest"),
            ("GDScript", "GDScript"),
            ("GDExtensionManager", "GDExtensionManager"),
            ("OpenXRInterface", "OpenXrInterface"),
            ("JSONRPC", "JsonRpc"),
            ("X509Certificate", "X509Certificate"),
            ("TLSOptions", "TlsOptions"),
            ("AudioEffectEQ10", "AudioEffectEq10"),
            ("ENetConnection", "ENetConnection"),
            ("AESContext", "AesContext"),
            ("OS", "Os"),
        ];
        for (engine, binding) in spelled {
            assert_eq!(class(engine), binding);
        }
    }
}
