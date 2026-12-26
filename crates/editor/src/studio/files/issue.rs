//! The draft of a report of an issue: a local file that its author reads and
//! sends wherever they choose. It names no user, no home folder and no address.

use crate::studio::Studio;
use crate::studio::authoring::told::without_folder;

/// Stands for an address that was in the text.
const ADDRESS: &str = "<address>";
const USER: &str = "$USER";

/// `text` with every address replaced, with whatever it carried.
fn without_addresses(text: &str) -> String {
    let ends = |held: char| held.is_whitespace() || "`'\"()<>".contains(held);
    let mut out = String::with_capacity(text.len());
    for part in text.split_inclusive(ends) {
        let word = part.trim_end_matches(ends);
        if word.contains("://") {
            out.push_str(ADDRESS);
            out.extend(part.get(word.len()..));
        } else {
            out.push_str(part);
        }
    }
    out
}

/// `text` without the name of the user where it stands as a word of its own,
/// in any letter case.
fn without_name(text: &str, name: &str) -> String {
    let (seen, wanted) = (text.to_ascii_lowercase(), name.to_ascii_lowercase());
    let alone = |held: Option<char>| held.is_none_or(|held| !held.is_alphanumeric());
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for (at, found) in seen.match_indices(&wanted) {
        let end = at + found.len();
        let before = text.get(..at).and_then(|held| held.chars().next_back());
        let after = text.get(end..).and_then(|held| held.chars().next());
        if alone(before) && alone(after) {
            out.extend(text.get(from..at));
            out.push_str(USER);
            from = end;
        }
    }
    out.extend(text.get(from..));
    out
}

/// What may leave this computer of `text`.
fn private(text: &str) -> String {
    let set = |name: &str| std::env::var(name).ok().filter(|held| !held.is_empty());
    let mut out = without_addresses(text);
    if let Some(home) = set("HOME") {
        out = without_folder(&out, &home);
    }
    // Both name the user, and a session may set them apart.
    for variable in ["USER", "LOGNAME"] {
        if let Some(name) = set(variable) {
            out = without_name(&out, &name);
        }
    }
    out
}

impl Studio {
    pub(super) fn issue_report(&self) -> String {
        let mut text = String::from(
            "# Frameworks issue report\n\n## What happened\n\n\n## Steps to reproduce\n\n\n\
             ## Environment\n\n",
        );
        let mut line = |parts: &[&str]| {
            text.push_str("- ");
            text.extend(parts.iter().copied());
            text.push('\n');
        };
        line(&["Frameworks ", env!("CARGO_PKG_VERSION")]);
        line(&[
            "System: ",
            std::env::consts::OS,
            " ",
            std::env::consts::ARCH,
        ]);
        line(&[self.build.profile_text()]);
        match crate::studio::run::project::engine(self.prefs.engine.as_deref()) {
            Ok(engine) => {
                let name = engine.file_name().map(|name| name.to_string_lossy());
                // A path with no file name is said as it is.
                let name = name.as_deref().map_or("not a file", |name| name);
                line(&["Godot: ", name]);
            }
            Err(why) => line(&["Godot: ", why]),
        }
        for (name, held) in builder::tools_in_use().into_iter().flatten() {
            line(&[name, ": ", &held]);
        }
        text.push_str("\n## Diagnostics\n\n");
        for finding in self.declarations.findings() {
            text.extend([
                "- ",
                finding.code.id(),
                " ",
                finding.code.severity().label(),
                ": ",
                finding.code.message(),
                "\n",
            ]);
        }
        text.push_str("\n## Output\n\n```text\n");
        for held in &self.build.lines {
            text.extend([held.text.as_str(), "\n"]);
        }
        text.extend(["```\n\n## Status\n\n", self.status, "\n"]);
        private(&text)
    }
}

#[cfg(test)]
mod tests {
    use super::{without_addresses, without_name};

    #[test]
    fn a_name_is_removed_only_as_a_word_and_an_address_whole() {
        assert_eq!(
            without_name("Ed edited /x/ED/y", "ed"),
            "$USER edited /x/$USER/y"
        );
        assert_eq!(
            without_addresses("see 'https://a:b@host/x' now"),
            "see '<address>' now"
        );
    }
}
