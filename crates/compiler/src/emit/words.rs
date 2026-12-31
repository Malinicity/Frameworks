//! What an author called a declaration, as the words of a Rust name.

use super::names::KEYWORDS;

/// Words of a path, which Rust takes as no name, not even written `r#name`.
pub(super) const PATHS: [&str; 4] = ["Self", "crate", "self", "super"];

/// Names the text of `crate::data` itself reads, which a type or a table module
/// of the same name would hide.
pub(super) const HIDDEN: [&str; 17] = [
    "Self", "crate", "self", "super", "Option", "String", "Vec", "bool", "char", "core", "f32",
    "f64", "godot", "i64", "std", "str", "u64",
];

/// The constant of the row enum of `crate::data` that lists its variants, which
/// no variant is called.
pub(super) const ROWS: &str = "ALL";

/// The variant of the row enum of a table that the row `name` is: the words of
/// its name, which depend on no other row, so that a row added or moved renames
/// none.
pub(super) fn variant(name: &str) -> String {
    apart(apart(camel(name), &PATHS), &[ROWS])
}

/// `name` with an underscore after it where it is one of `words`: what an author
/// called something is never a reason not to build.
pub(super) fn apart(mut name: String, words: &[&str]) -> String {
    if words.contains(&name.as_str()) {
        name.push('_');
    }
    name
}

/// `name` as Rust reads it where it is also a word of the language.
pub(super) fn raw(name: String) -> String {
    if KEYWORDS.contains(&name.as_str()) {
        ["r#", &name].concat()
    } else {
        name
    }
}

/// The words of `name`: its runs of letters and digits.
fn words(name: &str) -> impl Iterator<Item = &str> {
    name.split(|character: char| !character.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
}

/// `name` as the words of an UpperCamelCase type or variant name. One that
/// would not start with a letter gets an `N` first.
pub(super) fn camel(name: &str) -> String {
    let mut out = String::new();
    for word in words(name) {
        let mut characters = word.chars();
        if let Some(first) = characters.next() {
            out.push(first.to_ascii_uppercase());
            out.push_str(characters.as_str());
        }
    }
    if !out.starts_with(|first: char| first.is_ascii_alphabetic()) {
        out.insert(0, 'N');
    }
    out
}

/// `name` as snake_case words, split where a lower case letter or a digit is
/// followed by an upper case one. One that would not start with a letter
/// gets an `n` first.
pub(super) fn snake(name: &str) -> String {
    let mut out = String::new();
    for word in words(name) {
        if !out.is_empty() {
            out.push('_');
        }
        let mut before = ' ';
        for character in word.chars() {
            if character.is_ascii_uppercase()
                && (before.is_ascii_lowercase() || before.is_ascii_digit())
            {
                out.push('_');
            }
            out.push(character.to_ascii_lowercase());
            before = character;
        }
    }
    if !out.starts_with(|first: char| first.is_ascii_alphabetic()) {
        out.insert(0, 'n');
    }
    out
}
